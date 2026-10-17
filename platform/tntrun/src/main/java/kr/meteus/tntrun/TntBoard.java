package kr.meteus.tntrun;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/** The TNT Run sidebar: lobby coins; waiting players and countdown; runners left and the time. */
final class TntBoard implements Function<Player, Sidebars.Board> {
    private final MeteusTntRun plugin;

    TntBoard(MeteusTntRun plugin) {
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
            lines.add(plugin.msg("board.map", Messages.arg("map", g.arena.name())));
            switch (g.state) {
                case WAITING -> {
                    lines.add(plugin.msg("board.players", Messages.arg("count", g.players()), Messages.arg("max", g.arena.maxPlayers())));
                    lines.add(plugin.msg("board.waiting"));
                }
                case STARTING -> {
                    lines.add(plugin.msg("board.players", Messages.arg("count", g.players()), Messages.arg("max", g.arena.maxPlayers())));
                    lines.add(plugin.msg("board.starting", Messages.arg("seconds", g.timer)));
                }
                case PREGAME -> lines.add(plugin.msg("board.plates", Messages.arg("seconds", g.timer)));
                case PLAYING, ENDING -> {
                    lines.add(plugin.msg("board.alive", Messages.arg("n", g.alive.size())));
                    lines.add(plugin.msg("board.time", Messages.arg("time", String.format("%d:%02d", g.seconds / 60, g.seconds % 60))));
                    if (!g.isAlive(p)) lines.add(plugin.msg("board.spectating"));
                }
            }
        }
        lines.add(Component.empty());
        lines.add(plugin.msg("board.footer"));
        return new Sidebars.Board(plugin.msg("board.title"), lines);
    }
}
