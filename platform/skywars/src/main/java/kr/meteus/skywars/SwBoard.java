package kr.meteus.skywars;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.cosmetic.Cosmetics;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/**
 * The SkyWars sidebar in the network's style. Lobby: level, experience and totals. Waiting: map,
 * players, the countdown, mode. In a match: players left, time, the next event, kills, map.
 */
final class SwBoard implements Function<Player, Sidebars.Board> {
    private final MeteusSkyWars plugin;

    SwBoard(MeteusSkyWars plugin) {
        this.plugin = plugin;
    }

    @Override
    public Sidebars.Board apply(Player player) {
        List<Component> lines = new ArrayList<>();
        lines.add(plugin.msg("board.header", Messages.arg("server", TabList.serverName())));
        lines.add(Component.empty());
        Game game = plugin.games().of(player).orElse(null);
        if (game == null) lobby(player, lines);
        else if (game.state == Game.State.WAITING || game.state == Game.State.STARTING) waiting(game, lines);
        else playing(player, game, lines);
        lines.add(Component.empty());
        lines.add(plugin.msg("board.footer"));
        return new Sidebars.Board(MeteusCore.get().text().get("sidebar.title"), lines);
    }

    private void lobby(Player player, List<Component> lines) {
        Map<String, Long> s = plugin.stats.getOrDefault(player.getUniqueId(), Map.of());
        long xp = s.getOrDefault("xp", 0L);
        lines.add(plugin.msg("board.level", Messages.arg("n", Cosmetics.skyWarsLevel(xp))));
        lines.add(plugin.msg("board.xp", Messages.arg("n", String.format("%,d", xp))));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.wins", Messages.arg("n", s.getOrDefault("wins", 0L))));
        lines.add(plugin.msg("board.kills", Messages.arg("n", s.getOrDefault("kills", 0L))));
        long games = s.getOrDefault("games", 0L);
        lines.add(plugin.msg("board.games", Messages.arg("n", games)));
        long coins = MeteusCore.get().profiles().find(player.getUniqueId()).map(p -> p.coins()).orElse(0L);
        lines.add(plugin.msg("board.coins", Messages.arg("coins", String.format("%,d", coins))));
    }

    private void waiting(Game game, List<Component> lines) {
        lines.add(plugin.msg("board.map", Messages.arg("map", game.map.displayName())));
        lines.add(plugin.msg("board.players", Messages.arg("count", game.players()), Messages.arg("max", game.map.slots())));
        lines.add(Component.empty());
        if (game.state == Game.State.STARTING) lines.add(plugin.msg("board.starting", Messages.arg("seconds", game.timer)));
        else lines.add(plugin.msg("board.waiting"));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.mode", Messages.arg("mode", plugin.msg("mode." + game.map.mode()))));
    }

    private void playing(Player player, Game game, List<Component> lines) {
        lines.add(plugin.msg("board.alive", Messages.arg("n", game.alive.size())));
        lines.add(plugin.msg("board.time", Messages.arg("time", clock(game.timer))));
        Game.Upcoming next = game.nextEvent();
        if (next != null) lines.add(plugin.msg("board.event", Messages.arg("event", plugin.msg("event." + next.key() + ".name")),
            Messages.arg("time", clock(next.seconds()))));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.match-kills", Messages.arg("n", game.kills.getOrDefault(player.getUniqueId(), 0))));
        if (game.map.teamSize() > 1) {
            int team = game.teamOf(player.getUniqueId());
            if (team >= 0) lines.add(plugin.msg("board.team", Messages.arg("team", Teams.name(team))));
        }
        lines.add(plugin.msg("board.map", Messages.arg("map", game.map.displayName())));
    }

    private static String clock(int seconds) {
        return String.format("%d:%02d", seconds / 60, seconds % 60);
    }
}
