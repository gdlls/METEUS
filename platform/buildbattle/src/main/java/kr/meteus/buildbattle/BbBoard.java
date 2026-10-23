package kr.meteus.buildbattle;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.function.Function;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/**
 * The Build Battle sidebar: waiting players and mode; the theme and the time while building; the
 * voting; Guess The Build: the round, the builder and the top five points.
 */
final class BbBoard implements Function<Player, Sidebars.Board> {
    private final MeteusBuildBattle plugin;

    BbBoard(MeteusBuildBattle plugin) {
        this.plugin = plugin;
    }

    @Override
    public Sidebars.Board apply(Player p) {
        List<Component> lines = new ArrayList<>();
        lines.add(plugin.msg("board.header", Messages.arg("server", TabList.serverName())));
        lines.add(Component.empty());
        Game g = plugin.games().of(p).orElse(null);
        if (g == null) {
            lines.add(plugin.msg("board.lobby"));
            long coins = MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.coins()).orElse(0L);
            lines.add(plugin.msg("board.coins", Messages.arg("coins", String.format("%,d", coins))));
        } else {
            lines.add(plugin.msg("board.mode", Messages.arg("mode", plugin.msg("mode." + g.arena.type()))));
            switch (g.state) {
                case WAITING, STARTING -> {
                    lines.add(plugin.msg("board.players", Messages.arg("count", g.players()), Messages.arg("max", g.arena.maxPlayers())));
                    lines.add(plugin.msg("board.min-players", Messages.arg("n", g.arena.minPlayers())));
                    if (g.state == Game.State.STARTING) lines.add(plugin.msg("board.starting", Messages.arg("seconds", g.timer)));
                }
                case THEME_VOTE -> lines.add(plugin.msg("board.theme-vote", Messages.arg("seconds", g.timer)));
                case BUILD -> {
                    lines.add(plugin.msg("board.theme", Messages.arg("theme", g.theme.ko())));
                    lines.add(plugin.msg("board.time", Messages.arg("time", Game.clock(g.timer))));
                    lines.add(plugin.msg("board.players", Messages.arg("count", g.players()), Messages.arg("max", g.arena.maxPlayers())));
                }
                case PLOT_VOTE -> {
                    lines.add(plugin.msg("board.theme", Messages.arg("theme", g.theme.ko())));
                    lines.add(plugin.msg("board.voting", Messages.arg("seconds", g.timer)));
                }
                case GTB_SELECT, GTB_BUILD, GTB_DELAY -> gtb(p, g, lines);
                case ENDING -> lines.add(plugin.msg("board.ended"));
            }
        }
        lines.add(Component.empty());
        lines.add(plugin.msg("board.footer"));
        return new Sidebars.Board(plugin.msg("board.title"), lines);
    }

    private void gtb(Player p, Game g, List<Component> lines) {
        Player b = g.builder == null ? null : Bukkit.getPlayer(g.builder);
        lines.add(plugin.msg("board.round", Messages.arg("round", g.round), Messages.arg("rounds", g.builders.size())));
        lines.add(plugin.msg("board.builder", Messages.arg("name", b == null ? "-" : b.getName())));
        if (g.state == Game.State.GTB_BUILD) lines.add(plugin.msg("board.time", Messages.arg("time", Game.clock(g.timer))));
        lines.add(Component.empty());
        int shown = 0;
        for (Map.Entry<UUID, Integer> e : g.gtbRanking()) {
            if (shown++ >= 5) break;
            Player pl = Bukkit.getPlayer(e.getKey());
            lines.add(plugin.msg(e.getKey().equals(p.getUniqueId()) ? "board.points-me" : "board.points", Messages.arg("name", pl == null ? "?" : pl.getName()),
                Messages.arg("n", e.getValue())));
        }
    }
}
