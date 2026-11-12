package kr.meteus.bridge;

import com.mojang.brigadier.Command;
import com.mojang.brigadier.arguments.StringArgumentType;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.chat.ChatService;
import kr.meteus.core.world.Worlds;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * METEUS The Bridge (role arcade): TheBridge 1.1.4-dev6's game on this network — the tblobby game lobby,
 * 12 arenas (1v1, 2v2, 4v4) on fresh clones, kits with Bridge levels, team ratings and leaderboards.
 * It shares the arcade server with other games: it handles only players arriving for "bridge" (or with
 * no game when it is the server's default game) and players in its lobby or matches.
 */
public final class MeteusBridge extends JavaPlugin {
    private Content content;
    private Messages text;
    private Games games;
    private BridgeLobby lobby;
    private BridgeListener listener;
    private final Map<UUID, Map<String, Long>> stats = new ConcurrentHashMap<>();

    @Override
    public void onEnable() {
        MeteusCore core = MeteusCore.get();
        try {
            content = new Content();
            text = core.moduleText(this, "bridge");
        } catch (java.io.IOException e) {
            throw new IllegalStateException("Bridge content could not be read", e);
        }
        World lobbyWorld = core.worlds().loadStatic(content.settings.lobbyWorld(), Worlds.Use.LOBBY);
        games = new Games(this);
        lobby = new BridgeLobby(this, lobbyWorld);
        lobby.start();
        listener = new BridgeListener(this);
        getServer().getPluginManager().registerEvents(listener, this);
        core.registerGameLeaveHook(games::leave);
        core.sidebars().provider(this::owns, new BridgeBoard(this));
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
            event.registrar().register(command(), "더 브릿지", List.of("tb", "브릿지")));
        getLogger().info("Bridge: " + content.arenas.size() + " arenas, " + content.kits.size() + " kits");
    }

    @Override
    public void onDisable() {
        if (games != null) games.closeAll();
    }

    /** This game's players: in its lobby or in one of its matches. */
    boolean owns(Player p) {
        return games.of(p).isPresent() || inLobby(p);
    }

    boolean inLobby(Player p) {
        return p.getWorld().equals(lobby.world);
    }

    /** The arcade game players land in when they arrive without one (-Dmeteus.arcade.default, bridge by default). */
    boolean isDefaultGame() {
        return kr.meteus.common.Meteus.role().equals("bridge") || System.getProperty("meteus.arcade.default", "bridge").equals("bridge");
    }

    private com.mojang.brigadier.tree.LiteralCommandNode<CommandSourceStack> command() {
        return Commands.literal("bridge").requires(s -> s.getExecutor() instanceof Player)
            .executes(ctx -> {
                games.openGroups(self(ctx));
                return Command.SINGLE_SUCCESS;
            })
            .then(Commands.literal("join").then(Commands.argument("what", StringArgumentType.word())
                .suggests((ctx, b) -> {
                    Games.GROUPS.forEach(b::suggest);
                    content.arenas.keySet().forEach(b::suggest);
                    return b.buildFuture();
                })
                .executes(ctx -> {
                    String what = StringArgumentType.getString(ctx, "what");
                    Player p = self(ctx);
                    if (!owns(p)) send(p);
                    if (Games.GROUPS.contains(what)) games.joinGroup(p, what);
                    else games.joinArena(p, content.arenas.keySet().stream().filter(k -> k.equalsIgnoreCase(what)).findFirst().orElse(what));
                    return Command.SINGLE_SUCCESS;
                })))
            .then(Commands.literal("leave").executes(ctx -> {
                games.leave(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("kit").executes(ctx -> {
                Player p = self(ctx);
                games.of(p).ifPresentOrElse(g -> games.openKits(p, g), () -> p.sendMessage(msg("leave.none")));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("lobby").executes(ctx -> {
                Player p = self(ctx);
                if (games.of(p).isEmpty()) send(p);
                return Command.SINGLE_SUCCESS;
            }))
            .build();
    }

    private static Player self(com.mojang.brigadier.context.CommandContext<CommandSourceStack> ctx) {
        return (Player) ctx.getSource().getExecutor();
    }

    void send(Player p) {
        lobby.send(p);
        refreshStats(p, false);
    }

    // ---- totals and the Bridge level ----------------------------------------------------------------

    /** TheBridge's level: one more each time the experience passes (50 x level)^1.5. */
    static int level(long xp) {
        if (xp <= 0) return 0;
        return (int) Math.ceil(Math.pow(xp, 2.0 / 3.0) / 50.0 - 1e-9);
    }

    int level(Player p) {
        return level(stats(p).getOrDefault("xp", 0L));
    }

    Map<String, Long> stats(Player p) {
        return stats.getOrDefault(p.getUniqueId(), Map.of());
    }

    void refreshStats(Player p, boolean announce) {
        int before = level(p);
        MeteusCore.get().stats().counters(p.getUniqueId(), "bridge").thenAccept(c -> Bukkit.getScheduler().runTask(this, () -> {
            if (!p.isOnline()) return;
            stats.put(p.getUniqueId(), c);
            int after = level(p);
            if (announce && after > before) p.sendMessage(msg("game.level-up", Messages.arg("level", after)));
        }));
    }

    void forget(Player p) {
        stats.remove(p.getUniqueId());
    }

    Content content() {
        return content;
    }

    Games games() {
        return games;
    }

    BridgeLobby lobby() {
        return lobby;
    }

    BridgeListener listener() {
        return listener;
    }

    Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }
}
