package kr.meteus.skywars;

import com.mojang.brigadier.Command;
import com.mojang.brigadier.arguments.StringArgumentType;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Predicate;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.cosmetic.Cosmetics;
import kr.meteus.core.world.Worlds;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.plugin.java.JavaPlugin;
import org.bukkit.scoreboard.Criteria;
import org.bukkit.scoreboard.DisplaySlot;
import org.bukkit.scoreboard.Objective;
import org.bukkit.scoreboard.RenderType;

/**
 * METEUS SkyWars (role skywars): SkyWarsReloaded 5.6.29's game on this network. The swlobby7 lobby,
 * matches on fresh clones of the 8 maps, votes, kits, chests, events, rewards and ratings; the
 * network's sidebar, chat, cosmetics (glass, sounds, trails, taunts by level) and leaderboards.
 */
public final class MeteusSkyWars extends JavaPlugin {
    private Content content;
    private Messages text;
    private Games games;
    private Votes votes;
    private SwLobby lobby;
    /** SkyWars totals per online player (sidebar, level). */
    final Map<UUID, Map<String, Long>> stats = new ConcurrentHashMap<>();

    @Override
    public void onEnable() {
        MeteusCore core = MeteusCore.get();
        try {
            content = new Content();
            text = core.moduleText(this, "skywars");
        } catch (java.io.IOException e) {
            throw new IllegalStateException("SkyWars content could not be read", e);
        }
        World lobbyWorld = core.worlds().loadStatic(content.settings.lobbyWorld(), Worlds.Use.LOBBY);
        games = new Games(this);
        votes = new Votes(this);
        lobby = new SwLobby(this, lobbyWorld);
        lobby.start();
        getServer().getPluginManager().registerEvents(new SwListener(this), this);
        core.sidebars().provider(new SwBoard(this));
        core.chat().scope(new SwChat(this));
        core.leaderboards().home("skywars");
        Predicate<Player> inMatch = p -> games.of(p).map(g -> g.isAlive(p)).orElse(false);
        core.cosmetics().taunts(inMatch, content.settings.tauntCooldown());
        core.registerGameLeaveHook(games::leave);
        if (content.settings.showHealth()) showHealth();
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event -> {
            var registrar = event.registrar();
            registrar.register(command("sw"), "스카이워즈", List.of("skywars", "스카이워즈"));
        });
        getLogger().info("SkyWars: " + content.maps.size() + " maps, " + content.loot.size() + " loot tables, " + content.kits.size() + " kits");
    }

    @Override
    public void onDisable() {
        if (games != null) games.closeAll();
    }

    /** SkyWarsReloaded's health under the name (hearts) for everyone on this server. */
    private void showHealth() {
        var board = Bukkit.getScoreboardManager().getMainScoreboard();
        Objective objective = board.getObjective("sw_health");
        if (objective == null) objective = board.registerNewObjective("sw_health", Criteria.HEALTH, Component.text("❤", NamedTextColor.RED), RenderType.HEARTS);
        objective.setDisplaySlot(DisplaySlot.BELOW_NAME);
    }

    private com.mojang.brigadier.tree.LiteralCommandNode<CommandSourceStack> command(String name) {
        Predicate<CommandSourceStack> isPlayer = s -> s.getExecutor() instanceof Player;
        return Commands.literal(name).requires(isPlayer)
            .executes(ctx -> {
                games.openModes(self(ctx));
                return Command.SINGLE_SUCCESS;
            })
            .then(Commands.literal("join")
                .executes(ctx -> {
                    games.openModes(self(ctx));
                    return Command.SINGLE_SUCCESS;
                })
                .then(Commands.argument("mode", StringArgumentType.word())
                    .suggests((ctx, b) -> {
                        b.suggest("solo");
                        b.suggest("team");
                        content.maps.keySet().forEach(b::suggest);
                        return b.buildFuture();
                    })
                    .executes(ctx -> {
                        String arg = StringArgumentType.getString(ctx, "mode");
                        Player p = self(ctx);
                        if (arg.equalsIgnoreCase("solo") || arg.equalsIgnoreCase("team")) games.joinMode(p, arg.toLowerCase());
                        else {
                            String id = content.maps.keySet().stream().filter(k -> k.equalsIgnoreCase(arg)).findFirst().orElse(arg);
                            games.joinMap(p, id);
                        }
                        return Command.SINGLE_SUCCESS;
                    })))
            .then(Commands.literal("leave").executes(ctx -> {
                games.leave(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("quit").executes(ctx -> {
                games.leave(self(ctx));
                return Command.SINGLE_SUCCESS;
            }))
            .then(Commands.literal("vote").executes(ctx -> {
                Player p = self(ctx);
                games.of(p).ifPresentOrElse(g -> votes.open(p, g), () -> p.sendMessage(msg("leave.none")));
                return Command.SINGLE_SUCCESS;
            }))
            .build();
    }

    private static Player self(com.mojang.brigadier.context.CommandContext<CommandSourceStack> ctx) {
        return (Player) ctx.getSource().getExecutor();
    }

    /** Loads the player's SkyWars totals and gives the cosmetics their level. */
    void refreshStats(Player player) {
        UUID uuid = player.getUniqueId();
        MeteusCore.get().stats().counters(uuid, "skywars").thenAccept(counters -> Bukkit.getScheduler().runTask(this, () -> {
            if (!player.isOnline()) return;
            stats.put(uuid, counters);
            MeteusCore.get().cosmetics().level(player, "skywars", Cosmetics.skyWarsLevel(counters.getOrDefault("xp", 0L)));
        }));
    }

    void cosmeticLevel(Player player) {
        refreshStats(player);
    }

    Content content() {
        return content;
    }

    Games games() {
        return games;
    }

    Votes votes() {
        return votes;
    }

    SwLobby lobby() {
        return lobby;
    }

    Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }
}
