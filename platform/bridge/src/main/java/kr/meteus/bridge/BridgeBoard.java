package kr.meteus.bridge;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/**
 * TheBridge's scoreboard in the network style. Lobby: level and totals. Waiting/starting: players,
 * minimum, map. Playing: time left, every base (players, you, points as dots), kills, deaths,
 * scored, the goal and the rounds to the block reset.
 */
final class BridgeBoard implements Function<Player, Sidebars.Board> {
    private final MeteusBridge plugin;

    BridgeBoard(MeteusBridge plugin) {
        this.plugin = plugin;
    }

    @Override
    public Sidebars.Board apply(Player player) {
        List<Component> lines = new ArrayList<>();
        lines.add(plugin.msg("board.header", Messages.arg("server", TabList.serverName())));
        lines.add(Component.empty());
        Game g = plugin.games().of(player).orElse(null);
        if (g == null) lobby(player, lines);
        else if (g.state == Game.State.PLAYING || g.state == Game.State.ENDING) playing(player, g, lines);
        else waiting(g, lines);
        lines.add(Component.empty());
        lines.add(plugin.msg("board.footer"));
        return new Sidebars.Board(plugin.msg("board.title"), lines);
    }

    private void lobby(Player p, List<Component> lines) {
        Map<String, Long> s = plugin.stats(p);
        lines.add(plugin.msg("board.level", Messages.arg("n", MeteusBridge.level(s.getOrDefault("xp", 0L)))));
        lines.add(plugin.msg("board.xp", Messages.arg("n", String.format("%,d", s.getOrDefault("xp", 0L)))));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.wins", Messages.arg("n", s.getOrDefault("wins", 0L))));
        lines.add(plugin.msg("board.kills", Messages.arg("n", s.getOrDefault("kills", 0L))));
        lines.add(plugin.msg("board.scored", Messages.arg("n", s.getOrDefault("scored", 0L))));
        long coins = MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.coins()).orElse(0L);
        lines.add(plugin.msg("board.coins", Messages.arg("coins", String.format("%,d", coins))));
    }

    private void waiting(Game g, List<Component> lines) {
        if (g.state == Game.State.STARTING) {
            lines.add(plugin.msg("board.starting", Messages.arg("seconds", g.timer)));
            lines.add(Component.empty());
        }
        lines.add(plugin.msg("board.players", Messages.arg("count", g.players()), Messages.arg("max", g.arena.slots())));
        lines.add(plugin.msg("board.min-players", Messages.arg("n", g.arena.minPlayers())));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.map", Messages.arg("map", g.arena.name())));
        lines.add(plugin.msg("board.mode", Messages.arg("group", g.arena.group()), Messages.arg("goal", g.arena.goal())));
    }

    private void playing(Player p, Game g, List<Component> lines) {
        lines.add(plugin.msg("board.time", Messages.arg("time", String.format("%d:%02d", g.timer / 60, g.timer % 60))));
        lines.add(plugin.msg("board.teams"));
        int mine = g.baseOf(p.getUniqueId());
        for (int i = 0; i < g.arena.bases().size(); i++) {
            StringBuilder dots = new StringBuilder();
            for (int n = 0; n < g.arena.goal(); n++) dots.append(n < g.points[i] ? "<green>●" : "<gray>●");
            lines.add(plugin.msg("board.base", Messages.arg("base", Colors.name(g.base(i).color())), Messages.arg("count", g.bases.get(i).size()),
                Messages.arg("you", i == mine ? plugin.msg("board.you") : Component.empty()), Messages.styled("dots", dots.toString())));
        }
        lines.add(Component.empty());
        lines.add(plugin.msg("board.match-kills", Messages.arg("n", g.kills.getOrDefault(p.getUniqueId(), 0))));
        lines.add(plugin.msg("board.match-deaths", Messages.arg("n", g.deaths.getOrDefault(p.getUniqueId(), 0))));
        lines.add(plugin.msg("board.match-scored", Messages.arg("n", g.scored.getOrDefault(p.getUniqueId(), 0))));
        lines.add(Component.empty());
        lines.add(plugin.msg("board.mode", Messages.arg("group", g.arena.group()), Messages.arg("goal", g.arena.goal())));
        if (g.arena.resetBlocks() > 0) lines.add(plugin.msg("board.block-reset", Messages.arg("n", g.arena.resetBlocks() - g.round)));
    }
}
