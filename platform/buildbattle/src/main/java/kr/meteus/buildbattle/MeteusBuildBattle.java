package kr.meteus.buildbattle;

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
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ThreadLocalRandom;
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
import org.bukkit.entity.Player;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * METEUS Build Battle (role arcade): BuildBattle 4.5.2's game on this network — the "nice" game lobby
 * (solo, Guess The Build and duo NPCs, top-10 wins), fifteen arenas on fresh clones, ratings by place
 * and leaderboards. It shares the arcade server: it handles players arriving for "buildbattle" and
 * players in its lobby or matches.
 */
public final class MeteusBuildBattle extends JavaPlugin {
    static final List<String> TYPES = List.of("solo", "team", "gtb");

    record LobbyNpc(String id, double x, double y, double z, float yaw, String title, String subtitle, Map<String, String> action, Npcs.Skin skin) {}

    record LobbyBoard(String id, String board, double x, double y, double z, String title) {}

    private record LobbyJson(String world, List<LobbyNpc> npcs, List<LobbyBoard> boards) {}

    final class Games {
        private final List<Game> games = new CopyOnWriteArrayList<>();
        private final Map<UUID, Game> byPlayer = new ConcurrentHashMap<>();
        private final Map<World, Game> byWorld = new ConcurrentHashMap<>();
        private final AtomicInteger counter = new AtomicInteger();

        Optional<Game> of(Player p) {
            return Optional.ofNullable(byPlayer.get(p.getUniqueId()));
        }

        Game game(World w) {
            return byWorld.get(w);
        }

        void track(Player p, Game g) {
            byPlayer.put(p.getUniqueId(), g);
        }

        void untrack(UUID u) {
            byPlayer.remove(u);
        }

        void closed(Game g) {
            games.remove(g);
            byWorld.remove(g.world);
            byPlayer.values().removeIf(x -> x == g);
        }

        int players(String type) {
            return games.stream().filter(g -> g.arena.type().equals(type)).mapToInt(Game::players).sum();
        }

        boolean joinType(Player p, String type) {
            Game game = games.stream().filter(g -> g.arena.type().equals(type) && g.joinable()).max(Comparator.comparingInt(Game::players)).orElse(null);
            if (game == null) {
                List<Content.Arena> arenas = content.arenas(type);
                if (arenas.isEmpty()) {
                    p.sendMessage(msg("join.no-arena"));
                    return false;
                }
                return joinArena(p, arenas.get(ThreadLocalRandom.current().nextInt(arenas.size())).id());
            }
            return join(p, game);
        }

        boolean joinArena(Player p, String id) {
            if (of(p).isPresent()) {
                p.sendMessage(msg("join.already"));
                Sounds.deny(p);
                return false;
            }
            Content.Arena arena = content.arenas.get(id);
            if (arena == null) {
                p.sendMessage(msg("join.no-arena"));
                return false;
            }
            Game game = games.stream().filter(g -> g.arena == arena && g.joinable()).findFirst().orElse(null);
            if (game == null) {
                World world;
                try {
                    world = MeteusCore.get().worlds().lease(arena.world(), "bb_" + arena.id() + "_" + counter.incrementAndGet());
                } catch (RuntimeException e) {
                    getLogger().warning("Build Battle map " + arena.world() + " could not be loaded: " + e);
                    p.sendMessage(msg("join.failed"));
                    return false;
                }
                game = new Game(MeteusBuildBattle.this, arena, world);
                games.add(game);
                byWorld.put(world, game);
            }
            return join(p, game);
        }

        private boolean join(Player p, Game game) {
            if (of(p).isPresent()) {
                p.sendMessage(msg("join.already"));
                return false;
            }
            MeteusCore.get().leaveActiveGames(p);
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
            lobby.send(p);
        }

        void openTypes(Player p) {
            var dialog = MeteusCore.get().menus().dialog(msg("menu.types.title")).text(msg("menu.types.body")).columns(1);
            for (String type : TYPES) {
                dialog.button(msg("menu.types." + type, Messages.arg("count", players(type))), msg("menu.types." + type + ".tip"), 250,
                    (pl, r) -> openArenas(pl, type));
            }
            dialog.exit(msg("menu.close")).open(p);
        }

        void openArenas(Player p, String type) {
            var dialog = MeteusCore.get().menus().dialog(msg("menu.arenas.title", Messages.arg("mode", msg("mode." + type)))).columns(2);
            dialog.button(msg("menu.arenas.quick"), msg("menu.arenas.quick.tip"), 150, (pl, r) -> joinType(pl, type));
            for (Content.Arena a : content.arenas(type)) {
                int waiting = games.stream().filter(g -> g.arena == a && g.joinable()).mapToInt(Game::players).max().orElse(0);
                dialog.button(msg("menu.arenas.entry", Messages.arg("map", a.name()), Messages.arg("count", waiting), Messages.arg("max", a.maxPlayers())),
                    null, 150, (pl, r) -> joinArena(pl, a.id()));
            }
            dialog.exit(msg("menu.back"), (pl, r) -> openTypes(pl)).open(p);
        }

        void closeAll() {
            for (Game g : new ArrayList<>(games)) g.close();
        }
    }

    final class Lobby {
        final World world;
        private LobbyJson json;

        Lobby(World world) {
            this.world = world;
        }

        void start() {
            Path file = Path.of(System.getProperty("meteus.content", "content"), "buildbattle", "lobby.json");
            try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
                json = new Gson().fromJson(reader, LobbyJson.class);
            } catch (Exception e) {
                getLogger().warning("No Build Battle lobby content: " + e);
                return;
            }
            MeteusCore core = MeteusCore.get();
            for (LobbyNpc npc : json.npcs()) {
                core.npcs().spawn("bbl:" + npc.id(), new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), 0f), core.text().parse(npc.title()),
                    core.text().parse(npc.subtitle()), npc.skin(), p -> act(p, npc.action()));
            }
            Bukkit.getScheduler().runTaskTimer(MeteusBuildBattle.this, this::refresh, 20L, 20L * 60);
            Bukkit.getScheduler().runTaskTimer(MeteusBuildBattle.this, this::counts, 40L, 40L);
        }

        private void act(Player p, Map<String, String> action) {
            switch (action.get("type")) {
                case "mode" -> games.openArenas(p, action.get("mode"));
                case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
                default -> { }
            }
        }

        private void counts() {
            MeteusCore core = MeteusCore.get();
            for (LobbyNpc npc : json.npcs()) {
                if ("mode".equals(npc.action().get("type"))) {
                    core.npcs().title("bbl:" + npc.id(), core.text().parse(npc.title())
                        .append(msg("lobby.npc-count", Messages.arg("count", games.players(npc.action().get("mode"))))));
                }
            }
        }

        private void refresh() {
            MeteusCore core = MeteusCore.get();
            for (LobbyBoard board : json.boards()) {
                Leaderboards.Board def = core.leaderboards().boards("buildbattle").stream().filter(b -> b.id().equals(board.board())).findFirst().orElse(null);
                if (def == null) continue;
                core.leaderboards().top(def).thenAccept(top -> Bukkit.getScheduler().runTask(MeteusBuildBattle.this, () -> {
                    List<Component> lines = new ArrayList<>();
                    lines.add(core.text().parse(board.title()));
                    lines.add(Component.empty());
                    for (int i = 0; i < 10; i++) {
                        lines.add(i < top.size()
                            ? msg("lobby.board-line", Messages.arg("place", i + 1), Messages.arg("name", top.get(i).name()),
                                Messages.arg("n", String.format("%,d", top.get(i).value())))
                            : msg("lobby.board-empty", Messages.arg("place", i + 1)));
                    }
                    core.holograms().spawn("bbl:" + board.id(), new Location(world, board.x(), board.y(), board.z()), lines);
                }));
            }
        }

        Location spawn() {
            Content.Spawn s = content.settings.lobbySpawn();
            return new Location(world, s.x() + 0.5, s.y(), s.z() + 0.5, s.yaw(), s.pitch());
        }

        void send(Player p) {
            Game.reset(p);
            p.setGameMode(GameMode.ADVENTURE);
            p.teleport(spawn());
            p.getInventory().setItem(0, Items.named(Material.COMPASS, msg("item.play"), "play"));
            p.getInventory().setItem(4, Items.named(Material.CHEST, msg("item.cosmetics"), "cosmetics"));
            p.getInventory().setItem(8, Items.named(Material.RED_BED, msg("item.lobby"), "lobby"));
            p.getInventory().setHeldItemSlot(0);
        }
    }

    private Content content;
    private Messages text;
    private Games games;
    private Lobby lobby;
    private Menus menus;

    @Override
    public void onEnable() {
        MeteusCore core = MeteusCore.get();
        try {
            content = new Content();
            text = core.moduleText(this, "buildbattle");
        } catch (java.io.IOException e) {
            throw new IllegalStateException("Build Battle content could not be read", e);
        }
        World lobbyWorld = core.worlds().loadStatic(content.settings.lobbyWorld(), Worlds.Use.LOBBY);
        games = new Games();
        lobby = new Lobby(lobbyWorld);
        menus = new Menus(this);
        lobby.start();
        core.parkours().afterLeave(p -> {
            if (inLobby(p) && games.of(p).isEmpty()) {
                p.getInventory().setItem(0, Items.named(Material.COMPASS, msg("item.play"), "play"));
                p.getInventory().setItem(4, Items.named(Material.CHEST, msg("item.cosmetics"), "cosmetics"));
                p.getInventory().setItem(8, Items.named(Material.RED_BED, msg("item.lobby"), "lobby"));
            }
        });
        getServer().getPluginManager().registerEvents(new BbListener(this), this);
        core.registerGameLeaveHook(games::leave);
        core.sidebars().provider(this::owns, new BbBoard(this));
        core.chat().scope(this::owns, new ChatService.Scope() {
            @Override
            public boolean hears(Player sender, Player viewer) {
                Game g = games.of(sender).orElse(null);
                if (g == null) return inLobby(viewer) && games.of(viewer).isEmpty();
                return games.of(viewer).orElse(null) == g && g.hears(sender, viewer);
            }

            @Override
            public Component prefix(Player sender) {
                Game g = games.of(sender).orElse(null);
                return g != null && g.state == Game.State.GTB_BUILD && g.guessed.contains(sender.getUniqueId()) ? msg("chat.guessed") : Component.empty();
            }
        });
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event ->
            event.registrar().register(command(), "빌드 배틀", List.of("bb", "빌드배틀")));
        getLogger().info("Build Battle: " + content.arenas.size() + " arenas, " + content.classicThemes("solo").size() + " classic themes");
    }

    @Override
    public void onDisable() {
        if (games != null) games.closeAll();
    }

    private com.mojang.brigadier.tree.LiteralCommandNode<CommandSourceStack> command() {
        return Commands.literal("buildbattle")
            .executes(ctx -> {
                if (ctx.getSource().getExecutor() instanceof Player p) games.openTypes(p);
                return Command.SINGLE_SUCCESS;
            })
            .then(Commands.literal("join").requires(s -> s.getExecutor() instanceof Player)
                .then(Commands.argument("what", StringArgumentType.word())
                .suggests((ctx, b) -> {
                    TYPES.forEach(b::suggest);
                    content.arenas.keySet().forEach(b::suggest);
                    return b.buildFuture();
                })
                .executes(ctx -> {
                    Player p = self(ctx);
                    String what = StringArgumentType.getString(ctx, "what").toLowerCase(java.util.Locale.ROOT);
                    if (!owns(p)) lobby.send(p);
                    if (TYPES.contains(what)) games.joinType(p, what);
                    else games.joinArena(p, what);
                    return Command.SINGLE_SUCCESS;
                })))
            .then(Commands.literal("leave").requires(s -> s.getExecutor() instanceof Player).executes(ctx -> {
                games.leave(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("options").requires(s -> s.getExecutor() instanceof Player).executes(ctx -> {
                Player p = self(ctx);
                menus.options(p, games.of(p).orElse(null));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("timer").requires(s -> !(s.getExecutor() instanceof Player p)
                    || MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false))
                .then(Commands.argument("target", StringArgumentType.word())
                    .then(Commands.argument("seconds", com.mojang.brigadier.arguments.IntegerArgumentType.integer(0))
                        .executes(ctx -> {
                            Player target = Bukkit.getPlayerExact(StringArgumentType.getString(ctx, "target"));
                            int secs = com.mojang.brigadier.arguments.IntegerArgumentType.getInteger(ctx, "seconds");
                            if (target != null) {
                                games.of(target).ifPresent(g -> {
                                    if (g.state == Game.State.WAITING && g.players() >= g.arena.minPlayers()) {
                                        g.state = Game.State.STARTING;
                                    }
                                    g.timer = secs;
                                });
                            }
                            return Command.SINGLE_SUCCESS;
                        }))))
            .build();
    }

    private static Player self(com.mojang.brigadier.context.CommandContext<CommandSourceStack> ctx) {
        return (Player) ctx.getSource().getExecutor();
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

    Menus menus() {
        return menus;
    }

    Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }
}
