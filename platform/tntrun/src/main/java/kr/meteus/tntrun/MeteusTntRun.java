package kr.meteus.tntrun;

import com.google.gson.Gson;
import com.mojang.brigadier.Command;
import com.mojang.brigadier.arguments.StringArgumentType;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.atomic.AtomicInteger;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.chat.ChatService;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.stats.Leaderboards;
import kr.meteus.core.world.Npcs;
import kr.meteus.core.world.Worlds;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.entity.Player;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * METEUS TNT Run (role arcade): ajTNTRun 1.3.3's game on this network — the tntlobby1 game lobby
 * (arena NPC, back NPC, infinite parkour NPC, top-10 wins), three arenas on fresh clones (no rollback:
 * the clone is thrown away), a rating by place and leaderboards. It shares the arcade server: it
 * handles players arriving for "tntrun" and players in its lobby or matches.
 */
public final class MeteusTntRun extends JavaPlugin {
    record LobbyNpc(String id, double x, double y, double z, float yaw, String title, String subtitle, Map<String, String> action, Npcs.Skin skin) {}

    record LobbyBoard(String id, String board, double x, double y, double z, String title) {}

    private record LobbyJson(String world, List<LobbyNpc> npcs, List<LobbyBoard> boards) {}

    /** The running matches and the lobby. */
    final class Games {
        private final List<Game> games = new CopyOnWriteArrayList<>();
        private final Map<UUID, Game> byPlayer = new ConcurrentHashMap<>();
        private final AtomicInteger counter = new AtomicInteger();

        Optional<Game> of(Player p) {
            return Optional.ofNullable(byPlayer.get(p.getUniqueId()));
        }

        void track(Player p, Game g) {
            byPlayer.put(p.getUniqueId(), g);
        }

        void untrack(UUID u) {
            byPlayer.remove(u);
        }

        void closed(Game g) {
            games.remove(g);
            byPlayer.values().removeIf(x -> x == g);
        }

        int players() {
            return games.stream().mapToInt(Game::players).sum();
        }

        /** An arena (a waiting match of it, or a new clone); null = the fullest waiting match or a random arena. */
        boolean join(Player p, String arenaId) {
            MeteusCore.get().leaveActiveGames(p);
            if (of(p).isPresent()) {
                p.sendMessage(msg("join.already"));
                Sounds.deny(p);
                return false;
            }
            Game game = games.stream().filter(g -> (arenaId == null || g.arena.id().equals(arenaId)) && g.joinable())
                .max(java.util.Comparator.comparingInt(Game::players)).orElse(null);
            if (game == null) {
                List<Content.Arena> arenas = new ArrayList<>(content.arenas.values());
                Content.Arena arena = arenaId == null ? arenas.get(java.util.concurrent.ThreadLocalRandom.current().nextInt(arenas.size()))
                    : content.arenas.get(arenaId);
                if (arena == null) {
                    p.sendMessage(msg("join.no-arena"));
                    return false;
                }
                World world;
                try {
                    world = MeteusCore.get().worlds().lease(arena.world(), "tr_" + arena.id().toLowerCase() + "_" + counter.incrementAndGet());
                } catch (RuntimeException e) {
                    getLogger().warning("TNT Run map " + arena.world() + " could not be loaded: " + e);
                    p.sendMessage(msg("join.failed"));
                    return false;
                }
                game = new Game(MeteusTntRun.this, arena, world);
                games.add(game);
            }
            if (!game.join(p)) {
                p.sendMessage(msg("join.full"));
                return false;
            }
            var party = MeteusCore.get().parties().of(p.getUniqueId()).orElse(null);
            if (party != null && party.isLeader(p.getUniqueId())) {
                for (UUID member : party.members()) {
                    Player m = Bukkit.getPlayer(member);
                    if (m != null && !m.equals(p) && of(m).isEmpty() && inLobby(m)) {
                        MeteusCore.get().leaveActiveGames(m);
                        if (!game.join(m)) m.sendMessage(msg("join.party-full"));
                    }
                }
            }
            return true;
        }

        void leave(Player p) {
            Game g = byPlayer.get(p.getUniqueId());
            if (g == null) {
                p.sendMessage(msg("leave.none"));
                return;
            }
            g.leave(p);
            p.sendMessage(msg("leave.left"));
            lobby.send(p);
        }

        void openArenas(Player p) {
            var dialog = MeteusCore.get().menus().dialog(msg("menu.title")).text(msg("menu.body")).columns(2);
            dialog.button(msg("menu.quick"), msg("menu.quick.tip"), 150, (pl, r) -> join(pl, null));
            for (Content.Arena a : content.arenas.values()) {
                int waiting = games.stream().filter(g -> g.arena == a && g.joinable()).mapToInt(Game::players).max().orElse(0);
                dialog.button(msg("menu.entry", Messages.arg("map", a.name()), Messages.arg("count", waiting), Messages.arg("max", a.maxPlayers())),
                    null, 150, (pl, r) -> join(pl, a.id()));
            }
            dialog.exit(msg("menu.close")).open(p);
        }

        void closeAll() {
            for (Game g : new ArrayList<>(games)) g.close();
        }
    }

    /** The tntlobby1 game lobby. */
    final class Lobby {
        final World world;
        private LobbyJson json;

        Lobby(World world) {
            this.world = world;
        }

        void start() {
            Path file = Path.of(System.getProperty("meteus.content", "content"), "tntrun", "lobby.json");
            try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
                json = new Gson().fromJson(reader, LobbyJson.class);
            } catch (Exception e) {
                getLogger().warning("No TNT Run lobby content: " + e);
                return;
            }
            MeteusCore core = MeteusCore.get();
            for (LobbyNpc npc : json.npcs()) {
                core.npcs().spawn("tr:" + npc.id(), new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), 0f), core.text().parse(npc.title()),
                    core.text().parse(npc.subtitle()), npc.skin(), p -> act(p, npc.action()));
            }
            Bukkit.getScheduler().runTaskTimer(MeteusTntRun.this, this::refresh, 20L, 20L * 60);
            Bukkit.getScheduler().runTaskTimer(MeteusTntRun.this, this::counts, 40L, 40L);
        }

        private void act(Player p, Map<String, String> action) {
            switch (action.get("type")) {
                case "play" -> games.openArenas(p);
                case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
                case "parkour" -> MeteusCore.get().parkours().startEndless(p, action.get("area"));
                default -> { }
            }
        }

        private void counts() {
            MeteusCore core = MeteusCore.get();
            for (LobbyNpc npc : json.npcs()) {
                if ("play".equals(npc.action().get("type"))) {
                    core.npcs().title("tr:" + npc.id(), core.text().parse(npc.title()).append(msg("lobby.npc-count", Messages.arg("count", games.players()))));
                }
            }
        }

        private void refresh() {
            MeteusCore core = MeteusCore.get();
            for (LobbyBoard board : json.boards()) {
                Leaderboards.Board def = core.leaderboards().boards("tntrun").stream().filter(b -> b.id().equals(board.board())).findFirst().orElse(null);
                if (def == null) continue;
                core.leaderboards().top(def).thenAccept(top -> Bukkit.getScheduler().runTask(MeteusTntRun.this, () -> {
                    List<Component> lines = new ArrayList<>();
                    lines.add(core.text().parse(board.title()));
                    lines.add(Component.empty());
                    for (int i = 0; i < 10; i++) {
                        lines.add(i < top.size()
                            ? msg("lobby.board-line", Messages.arg("place", i + 1), Messages.arg("name", top.get(i).name()),
                                Messages.arg("n", String.format("%,d", top.get(i).value())))
                            : msg("lobby.board-empty", Messages.arg("place", i + 1)));
                    }
                    core.holograms().spawn("tr:" + board.id(), new Location(world, board.x(), board.y(), board.z()), lines);
                }));
            }
        }

        Location spawn() {
            return content.settings.lobbySpawn().at(world);
        }

        void send(Player p) {
            p.setGameMode(GameMode.ADVENTURE);
            p.getInventory().clear();
            p.getEquipment().clear();
            p.clearActivePotionEffects();
            var max = p.getAttribute(Attribute.MAX_HEALTH);
            if (max != null) max.setBaseValue(20.0);
            p.setHealth(20.0);
            p.setFoodLevel(20);
            p.setFireTicks(0);
            p.setFallDistance(0);
            p.setAllowFlight(false);
            p.setFlying(false);
            p.teleport(spawn());
            p.getInventory().setItem(0, Items.named(Material.COMPASS, msg("item.play"), "play"));
            p.getInventory().setItem(1, Items.named(Material.BOOK, msg("item.stats"), "stats"));
            p.getInventory().setItem(4, Items.named(Material.CHEST, msg("item.cosmetics"), "cosmetics"));
            p.getInventory().setItem(8, Items.named(Material.RED_BED, msg("item.lobby"), "lobby"));
            p.getInventory().setHeldItemSlot(0);
        }
    }

    private Content content;
    private Messages text;
    private Games games;
    private Lobby lobby;

    @Override
    public void onEnable() {
        MeteusCore core = MeteusCore.get();
        try {
            content = new Content();
            text = core.moduleText(this, "tntrun");
        } catch (java.io.IOException e) {
            throw new IllegalStateException("TNT Run content could not be read", e);
        }
        World lobbyWorld = core.worlds().loadStatic(content.settings.lobbyWorld(), Worlds.Use.LOBBY);
        games = new Games();
        lobby = new Lobby(lobbyWorld);
        lobby.start();
        getServer().getPluginManager().registerEvents(new TntListener(this), this);
        core.registerGameLeaveHook(games::leave);
        core.sidebars().provider(this::owns, new TntBoard(this));
        core.chat().scope(this::owns, new ChatService.Scope() {
            @Override
            public boolean hears(Player sender, Player viewer) {
                Game g = games.of(sender).orElse(null);
                return g != null ? games.of(viewer).orElse(null) == g : inLobby(viewer) && games.of(viewer).isEmpty();
            }

            @Override
            public Component prefix(Player sender) {
                return Component.empty();
            }
        });
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event ->
            event.registrar().register(command(), "TNT 런", List.of("tr", "티엔티런")));
        getLogger().info("TNT Run: " + content.arenas.size() + " arenas");
    }

    @Override
    public void onDisable() {
        if (games != null) games.closeAll();
    }

    private com.mojang.brigadier.tree.LiteralCommandNode<CommandSourceStack> command() {
        return Commands.literal("tntrun").requires(s -> s.getExecutor() instanceof Player)
            .executes(ctx -> {
                games.openArenas(self(ctx));
                return Command.SINGLE_SUCCESS;
            })
            .then(Commands.literal("join")
                .executes(ctx -> {
                    Player p = self(ctx);
                    if (!owns(p)) lobby.send(p);
                    games.join(p, null);
                    return Command.SINGLE_SUCCESS;
                })
                .then(Commands.argument("arena", StringArgumentType.word())
                    .suggests((ctx, b) -> {
                        content.arenas.keySet().forEach(b::suggest);
                        return b.buildFuture();
                    })
                    .executes(ctx -> {
                        Player p = self(ctx);
                        if (!owns(p)) lobby.send(p);
                        games.join(p, StringArgumentType.getString(ctx, "arena"));
                        return Command.SINGLE_SUCCESS;
                    })))
            .then(Commands.literal("leave").executes(ctx -> {
                games.leave(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("stats").executes(ctx -> {
                stats(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .build();
    }

    private static Player self(com.mojang.brigadier.context.CommandContext<CommandSourceStack> ctx) {
        return (Player) ctx.getSource().getExecutor();
    }

    /** ajTNTRun's stats: games played, wins, losses. */
    void stats(Player p) {
        MeteusCore.get().stats().counters(p.getUniqueId(), "tntrun").thenAccept(c -> p.sendMessage(msg("stats", Messages.arg("games", c.getOrDefault("games", 0L)),
            Messages.arg("wins", c.getOrDefault("wins", 0L)), Messages.arg("losses", c.getOrDefault("losses", 0L)))));
    }

    boolean owns(Player p) {
        return games.of(p).isPresent() || inLobby(p);
    }

    boolean inLobby(Player p) {
        return p.getWorld().equals(lobby.world);
    }

    Content content() {
        return content;
    }

    Games games() {
        return games;
    }

    Lobby lobby() {
        return lobby;
    }

    Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }
}
