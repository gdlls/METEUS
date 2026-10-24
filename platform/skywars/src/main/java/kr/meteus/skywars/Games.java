package kr.meteus.skywars;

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
import kr.meteus.core.display.Sounds;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.entity.Player;

/**
 * The running SkyWars matches: a match is made on a fresh clone when someone joins a map (or a mode)
 * with no open match. Joining a mode picks the open match with the most players, otherwise a random
 * map of the mode. A party leader brings the party members who are in the SkyWars lobby.
 */
final class Games {
    private final MeteusSkyWars plugin;
    private final List<Game> games = new CopyOnWriteArrayList<>();
    private final Map<UUID, Game> byPlayer = new ConcurrentHashMap<>();
    private final AtomicInteger counter = new AtomicInteger();

    Games(MeteusSkyWars plugin) {
        this.plugin = plugin;
    }

    List<Game> all() {
        return games;
    }

    Optional<Game> of(Player player) {
        return Optional.ofNullable(byPlayer.get(player.getUniqueId()));
    }

    Game byWorld(World world) {
        for (Game g : games) if (g.world.equals(world)) return g;
        return null;
    }

    void track(Player player, Game game) {
        byPlayer.put(player.getUniqueId(), game);
    }

    void untrack(UUID uuid) {
        byPlayer.remove(uuid);
    }

    void closed(Game game) {
        games.remove(game);
        byPlayer.values().removeIf(g -> g == game);
    }

    int players(String mode) {
        return games.stream().filter(g -> g.map.mode().equals(mode)).mapToInt(Game::players).sum();
    }

    private static boolean open(Game g) {
        return (g.state == Game.State.WAITING || g.state == Game.State.STARTING) && !g.full();
    }

    /** Joins a match of the mode ("solo" or "team"). */
    boolean joinMode(Player player, String mode) {
        if (refuseBusy(player)) return false;
        Game game = games.stream().filter(g -> g.map.mode().equals(mode) && open(g))
            .max(Comparator.comparingInt(Game::players)).orElse(null);
        if (game == null) {
            List<Content.MapDef> maps = plugin.content().maps(mode);
            if (maps.isEmpty()) {
                player.sendMessage(plugin.msg("join.no-map"));
                return false;
            }
            game = create(maps.get(ThreadLocalRandom.current().nextInt(maps.size())));
            if (game == null) {
                player.sendMessage(plugin.msg("join.failed"));
                return false;
            }
        }
        return join(player, game);
    }

    /** Joins a match of one map (a new one when none is open). */
    boolean joinMap(Player player, String mapId) {
        if (refuseBusy(player)) return false;
        Content.MapDef map = plugin.content().maps.get(mapId);
        if (map == null) {
            player.sendMessage(plugin.msg("join.no-map"));
            return false;
        }
        Game game = games.stream().filter(g -> g.map == map && open(g)).findFirst().orElse(null);
        if (game == null) game = create(map);
        if (game == null) {
            player.sendMessage(plugin.msg("join.failed"));
            return false;
        }
        return join(player, game);
    }

    private boolean refuseBusy(Player player) {
        if (of(player).isEmpty()) return false;
        player.sendMessage(plugin.msg("join.already"));
        Sounds.deny(player);
        return true;
    }

    private Game create(Content.MapDef map) {
        World world;
        try {
            world = MeteusCore.get().worlds().lease(map.id(), "sw_" + map.id().toLowerCase() + "_" + counter.incrementAndGet());
        } catch (RuntimeException e) {
            plugin.getLogger().warning("SkyWars map " + map.id() + " could not be loaded: " + e);
            return null;
        }
        Game game = new Game(plugin, map, world);
        games.add(game);
        return game;
    }

    private boolean join(Player player, Game game) {
        MeteusCore.get().leaveActiveGames(player);
        if (!game.join(player)) {
            player.sendMessage(plugin.msg("join.full"));
            return false;
        }
        // The party leader brings the members waiting in the SkyWars lobby.
        var party = MeteusCore.get().parties().of(player.getUniqueId()).orElse(null);
        if (party != null && party.isLeader(player.getUniqueId())) {
            for (UUID member : party.members()) {
                Player p = Bukkit.getPlayer(member);
                if (p == null || p.equals(player) || of(p).isPresent()) continue;
                MeteusCore.get().leaveActiveGames(p);
                if (!game.join(p)) p.sendMessage(plugin.msg("join.party-full"));
            }
        }
        return true;
    }

    /** Out of the match (or spectating) and back to the SkyWars lobby. */
    void leave(Player player) {
        Game game = byPlayer.get(player.getUniqueId());
        if (game == null) {
            player.sendMessage(plugin.msg("leave.none"));
            return;
        }
        game.leave(player);
        game.everyone.remove(player.getUniqueId());
        plugin.lobby().send(player);
    }

    /** Mode choice in the lobby: solo / team with players, then that mode's maps. */
    void openModes(Player player) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.modes.title")).text(plugin.msg("menu.modes.body")).columns(2);
        for (String mode : List.of("solo", "team")) {
            dialog.button(plugin.msg("menu.modes." + mode, Messages.arg("count", players(mode))), plugin.msg("menu.modes." + mode + ".tip"), 150,
                (p, r) -> openMaps(p, mode));
        }
        dialog.exit(plugin.msg("menu.close")).open(player);
    }

    void openMaps(Player player, String mode) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.maps.title", Messages.arg("mode", plugin.msg("mode." + mode))))
            .text(plugin.msg("menu.maps.body")).columns(2);
        dialog.button(plugin.msg("menu.maps.quick"), plugin.msg("menu.maps.quick.tip"), 150, (p, r) -> joinMode(p, mode));
        List<Content.MapDef> maps = new ArrayList<>(plugin.content().maps(mode));
        maps.sort(Comparator.comparing(Content.MapDef::displayName));
        for (Content.MapDef map : maps) {
            int waiting = games.stream().filter(g -> g.map == map && open(g)).mapToInt(Game::players).max().orElse(0);
            dialog.button(plugin.msg("menu.maps.entry", Messages.arg("map", map.displayName()), Messages.arg("count", waiting),
                Messages.arg("max", map.slots())), plugin.msg("menu.maps.entry.tip", Messages.arg("creator", map.creator())), 150,
                (p, r) -> joinMap(p, map.id()));
        }
        dialog.exit(plugin.msg("menu.back"), (p, r) -> openModes(p)).open(player);
    }

    void closeAll() {
        for (Game g : new ArrayList<>(games)) g.close();
    }
}
