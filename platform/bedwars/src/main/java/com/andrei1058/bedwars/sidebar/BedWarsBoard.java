package com.andrei1058.bedwars.sidebar;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.arena.Arena;
import com.andrei1058.bedwars.meteus.Meteus;
import com.andrei1058.bedwars.stats.PlayerStats;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import org.bukkit.ChatColor;
import org.bukkit.entity.Player;

/**
 * METEUS: the BedWars sidebar in the network's PvP style. In the BedWars lobby: level, progress and
 * totals. Waiting for a match: map, players and the countdown. In a match: the next event with its
 * timer, every team (bed ✔, players left, or ✘) and the player's kills, final kills and beds.
 */
final class BedWarsBoard implements Function<Player, Sidebars.Board> {
    private static final LegacyComponentSerializer LEGACY = LegacyComponentSerializer.legacySection();

    @Override
    public Sidebars.Board apply(Player player) {
        MeteusCore core = MeteusCore.get();
        List<Component> lines = new ArrayList<>();
        lines.add(Meteus.msg("board.header", Messages.arg("server", TabList.serverName())));
        lines.add(Component.empty());
        IArena arena = Arena.getArenaByPlayer(player);
        if (arena == null) {
            lobby(player, lines);
        } else if (arena.getStatus() == GameState.waiting || arena.getStatus() == GameState.starting) {
            waiting(arena, lines);
        } else {
            playing(player, arena, lines);
        }
        lines.add(Component.empty());
        lines.add(Meteus.msg("board.footer"));
        return new Sidebars.Board(core.text().get("sidebar.title"), lines);
    }

    private static void lobby(Player player, List<Component> lines) {
        var level = BedWars.getLevelSupport();
        lines.add(Meteus.msg("board.level", Messages.arg("level", LEGACY.deserialize(level.getLevel(player)))));
        lines.add(Meteus.msg("board.progress", Messages.arg("bar", LEGACY.deserialize(level.getProgressBar(player)))));
        lines.add(Component.empty());
        PlayerStats stats = BedWars.getStatsManager().getUnsafe(player.getUniqueId());
        lines.add(Meteus.msg("board.wins", Messages.arg("n", stats == null ? 0 : stats.getWins())));
        lines.add(Meteus.msg("board.final-kills", Messages.arg("n", stats == null ? 0 : stats.getFinalKills())));
        lines.add(Meteus.msg("board.beds", Messages.arg("n", stats == null ? 0 : stats.getBedsDestroyed())));
        long coins = MeteusCore.get().profiles().find(player.getUniqueId()).map(p -> p.coins()).orElse(0L);
        lines.add(Meteus.msg("board.coins", Messages.arg("coins", String.format("%,d", coins))));
    }

    private static void waiting(IArena arena, List<Component> lines) {
        lines.add(Meteus.msg("board.map", Messages.arg("map", arena.getDisplayName())));
        lines.add(Meteus.msg("board.players", Messages.arg("count", arena.getPlayers().size()), Messages.arg("max", arena.getMaxPlayers())));
        lines.add(Component.empty());
        if (arena.getStatus() == GameState.starting && arena.getStartingTask() != null) {
            lines.add(Meteus.msg("board.starting", Messages.arg("seconds", arena.getStartingTask().getCountdown())));
        } else {
            lines.add(Meteus.msg("board.waiting"));
        }
        lines.add(Component.empty());
        lines.add(Meteus.msg("board.mode", Messages.arg("mode", Meteus.modeName(arena))));
    }

    private static void playing(Player player, IArena arena, List<Component> lines) {
        lines.add(Meteus.msg("board.next-event", Messages.arg("event", Meteus.msg("event." + arena.getNextEvent().name().toLowerCase())),
            Messages.arg("time", clock(nextEventSeconds(arena)))));
        lines.add(Component.empty());
        Language language = Language.getPlayerLanguage(player);
        ITeam mine = arena.getTeam(player);
        for (ITeam team : arena.getTeams()) {
            int alive = team.getMembers().size(); // members still in the game (respawning ones included)
            Component state = !team.isBedDestroyed() ? Meteus.msg("board.team.bed")
                : alive > 0 ? Meteus.msg("board.team.alive", Messages.arg("count", alive)) : Meteus.msg("board.team.out");
            ChatColor color = team.getColor().chat();
            String name = ChatColor.stripColor(team.getDisplayName(language));
            Component line = LEGACY.deserialize(color + name.substring(0, 1).toUpperCase() + " " + ChatColor.WHITE + name + " ").append(state);
            if (team == mine) line = line.append(Meteus.msg("board.team.you"));
            lines.add(line);
            if (lines.size() >= 12) break;
        }
        if (mine != null) {
            lines.add(Component.empty());
            lines.add(Meteus.msg("board.match", Messages.arg("kills", arena.getPlayerKills(player, false)),
                Messages.arg("final", arena.getPlayerKills(player, true)), Messages.arg("beds", arena.getPlayerBedsDestroyed(player))));
        }
    }

    private static int nextEventSeconds(IArena arena) {
        var task = arena.getPlayingTask();
        return switch (arena.getNextEvent()) {
            case DIAMOND_GENERATOR_TIER_II, DIAMOND_GENERATOR_TIER_III -> arena.getUpgradeDiamondsCount();
            case EMERALD_GENERATOR_TIER_II, EMERALD_GENERATOR_TIER_III -> arena.getUpgradeEmeraldsCount();
            case BEDS_DESTROY -> task == null ? 0 : task.getBedsDestroyCountdown();
            case ENDER_DRAGON -> task == null ? 0 : task.getDragonSpawnCountdown();
            case GAME_END -> task == null ? 0 : task.getGameEndCountdown();
        };
    }

    private static String clock(int seconds) {
        seconds = Math.max(0, seconds);
        return String.format("%d:%02d", seconds / 60, seconds % 60);
    }
}
