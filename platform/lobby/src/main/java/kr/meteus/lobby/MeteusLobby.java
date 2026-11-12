package kr.meteus.lobby;

import com.mojang.brigadier.Command;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.world.Npcs;
import kr.meteus.core.world.Worlds;
import kr.meteus.engine.MeteusEngineBukkit;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * The main lobby: the original pack's lobby2 as a read-only world, DeluxeHub behaviour (hotbar,
 * launch pads, double jump, player hider, protection, join effects) and the game NPCs, holograms and
 * menus. Everything it shows comes from content/lobby/lobby.json.
 */
public final class MeteusLobby extends JavaPlugin {
    private MeteusCore core;
    private Messages text;
    private LobbyConfig config;
    private World world;
    private Location spawn;
    private LobbyMenus menus;

    @Override
    public void onEnable() {
        core = MeteusCore.get();
        try {
            text = core.moduleText(this, "lobby");
            config = LobbyConfig.load(Path.of(System.getProperty("meteus.content", "content")));
        } catch (Exception e) {
            getLogger().severe("MeteusLobby cannot start: " + e);
            Bukkit.shutdown();
            return;
        }
        world = core.worlds().loadStatic(config.world(), Worlds.Use.LOBBY);
        LobbyConfig.Point s = config.spawn();
        spawn = new Location(world, s.x(), s.y(), s.z(), s.yaw(), s.pitch());
        world.setSpawnLocation(spawn);
        // Falling below the void floor is now checked inside the move packet (same tick, same
        // destination the PlayerMoveEvent exposed), so the lobby has no PlayerMoveEvent listener.
        // Parkour runs keep their own fall handling, so they are still excluded here.
        MeteusEngineBukkit.registerMovementRules(world, config.voidY(),
            player -> {
                if (!core.parkours().active(player)) player.teleport(spawn);
            });

        menus = new LobbyMenus(this);
        LobbyListener listener = new LobbyListener(this);
        getServer().getPluginManager().registerEvents(listener, this);
        // Leaving the lobby parkour gives the hotbar and double jump back.
        core.parkours().afterLeave(p -> {
            listener.giveHotbar(p);
            core.profiles().find(p.getUniqueId()).ifPresent(profile -> listener.applyFlight(p, profile));
        });
        core.parkours().decorate(world);
        spawnNpcs();
        spawnHolograms();
        Bukkit.getScheduler().runTaskTimer(this, this::refreshNpcTitles, 40L, 40L);

        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event -> {
            Commands commands = event.registrar();
            commands.register(Commands.literal("spawn").requires(src -> src.getExecutor() instanceof Player).executes(ctx -> {
                ((Player) ctx.getSource().getExecutor()).teleport(spawn);
                return Command.SINGLE_SUCCESS;
            }).build(), "로비 스폰으로 이동", List.of("스폰"));
            commands.register(Commands.literal("menu").requires(src -> src.getExecutor() instanceof Player).executes(ctx -> {
                menus.main((Player) ctx.getSource().getExecutor());
                return Command.SINGLE_SUCCESS;
            }).build(), "메뉴", List.of("메뉴"));
            commands.register(Commands.literal("games").requires(src -> src.getExecutor() instanceof Player).executes(ctx -> {
                menus.games((Player) ctx.getSource().getExecutor());
                return Command.SINGLE_SUCCESS;
            }).build(), "게임 선택", List.of("게임", "selector"));
            commands.register(Commands.literal("help").requires(src -> src.getExecutor() instanceof Player).executes(ctx -> {
                menus.help((Player) ctx.getSource().getExecutor());
                return Command.SINGLE_SUCCESS;
            }).build(), "명령어 안내", List.of("도움말", "명령어"));
        });
    }

    @Override
    public void onDisable() {
        if (world != null) MeteusEngineBukkit.unregisterMovementRules(world);
        if (core != null && config != null) {
            config.npcs().forEach(n -> core.npcs().remove("lobby:" + n.id()));
            config.holograms().forEach(h -> core.holograms().remove("lobby:" + h.id()));
        }
    }

    private void spawnNpcs() {
        for (LobbyConfig.Npc npc : config.npcs()) {
            Location at = new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), npc.pitch());
            Npcs.Skin skin = npc.skin() == null ? null : new Npcs.Skin(npc.skin().value(), npc.skin().signature());
            core.npcs().spawn("lobby:" + npc.id(), at, text.parse(npc.title()), text.parse(npc.subtitle()), skin,
                player -> act(player, npc.action()));
        }
    }

    private void spawnHolograms() {
        for (LobbyConfig.Hologram h : config.holograms()) {
            Location top = new Location(world, h.x(), h.y(), h.z());
            if (h.perPlayer()) {
                core.holograms().spawnPerPlayer("lobby:" + h.id(), top, h.lines().size(), player ->
                    h.lines().stream().map(line -> text.parse(line, Messages.arg("player", player.getName()))).toList());
            } else {
                core.holograms().spawn("lobby:" + h.id(), top, h.lines().stream().map(text::parse).toList());
            }
        }
    }

    /** Game NPCs show their live player count under the name ("배드워즈 · 12명"). */
    private void refreshNpcTitles() {
        for (LobbyConfig.Npc npc : config.npcs()) {
            Map<String, String> action = npc.action();
            if (!"game".equals(action.get("type")) || action.containsKey("mode")) continue;
            Game.byId(action.get("game")).filter(g -> g.ownsRole(core.network())).ifPresent(game ->
                core.npcs().title("lobby:" + npc.id(), text.parse(npc.title()).append(
                    text.get("npc.count", Messages.arg("count", game.playerCount(core.network()))))));
        }
    }

    /** What an NPC click does (content action). */
    void act(Player player, Map<String, String> action) {
        switch (action.getOrDefault("type", "")) {
            case "game" -> Game.byId(action.get("game")).ifPresentOrElse(
                game -> menus.join(player, game, action.get("mode")),
                () -> player.sendMessage(text.get("game.unknown")));
            case "menu" -> {
                switch (action.getOrDefault("menu", "")) {
                    case "help" -> menus.help(player);
                    case "cosmetics" -> menus.cosmetics(player);
                    default -> menus.main(player);
                }
            }
            default -> player.sendMessage(text.get("game.unknown"));
        }
    }

    MeteusCore core() { return core; }

    Messages text() { return text; }

    LobbyConfig config() { return config; }

    World world() { return world; }

    Location spawn() { return spawn; }

    LobbyMenus menus() { return menus; }

    Component msg(String key, net.kyori.adventure.text.minimessage.tag.resolver.TagResolver... args) {
        return text.get(key, args);
    }
}
