package kr.meteus.pvp;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.function.Function;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.profile.Profile;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/** The PvP sidebar, per situation (hub, FFA waiting, FFA fight, duel), with the PvP server's lines. */
final class PvpBoard implements Function<Player, Sidebars.Board> {
    private final MeteusPvp pvp;

    PvpBoard(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    @Override
    public Sidebars.Board apply(Player player) {
        Profile profile = pvp.core().profiles().find(player.getUniqueId()).orElse(null);
        PvpPlayers.Data data = pvp.players().find(player.getUniqueId()).orElse(null);
        if (profile == null || data == null) return null;
        List<Component> lines = new ArrayList<>();
        lines.add(pvp.msg("board.header", Messages.arg("server", kr.meteus.core.display.TabList.serverName())));
        lines.add(Component.empty());
        Duels.Duel duel = pvp.duels().duel(player);
        Ffa.Fight fight = pvp.ffa().fight(player);
        if (duel != null) {
            Player opponent = duel.opponent(player);
            lines.add(pvp.msg("board.kit", Messages.arg("kit", duel.kit.display())));
            lines.add(Component.empty());
            lines.add(pvp.msg("board.fighter", Messages.arg("name", duel.a.getName()), Messages.arg("ping", duel.a.getPing())));
            lines.add(pvp.msg("board.fighter", Messages.arg("name", duel.b.getName()), Messages.arg("ping", duel.b.getPing())));
            if (duel.rounds > 1) {
                lines.add(Component.empty());
                lines.add(pvp.msg("board.score", Messages.arg("a", duel.scoreA), Messages.arg("b", duel.scoreB)));
                lines.add(pvp.msg("board.target", Messages.arg("rounds", duel.rounds)));
            }
            lines.add(Component.empty());
            lines.add(pvp.msg("board.opponent-health", Messages.arg("health", String.format(Locale.ROOT, "%.1f", opponent.getHealth()))));
        } else if (pvp.partyFights().fight(player) != null) {
            PartyFights.Fight party = pvp.partyFights().fight(player);
            lines.add(pvp.msg("board.party.mode", Messages.arg("mode", party.mode.display)));
            lines.add(pvp.msg("board.kit", Messages.arg("kit", party.kit.display())));
            lines.add(Component.empty());
            if (party.mode == PartyFights.Mode.SPLIT || party.mode == PartyFights.Mode.VERSUS) {
                for (int i = 0; i < party.teams.size(); i++) {
                    long alive = party.teams.get(i).stream().filter(p -> party.alive.contains(p.getUniqueId())).count();
                    lines.add(pvp.msg("board.party.team", Messages.arg("team", pvp.msg("party.team." + i)), Messages.arg("alive", alive),
                        Messages.arg("size", party.teams.get(i).size())));
                }
            } else {
                lines.add(pvp.msg("board.party.alive", Messages.arg("alive", party.alive.size()), Messages.arg("size", party.players().size())));
            }
        } else if (fight != null) {
            Player opponent = fight.opponent(player);
            String distance = opponent.getWorld().equals(player.getWorld())
                ? String.format(Locale.ROOT, "%.1f", opponent.getLocation().distance(player.getLocation())) : "-";
            lines.add(pvp.msg("board.opponent", Messages.arg("name", opponent.getName())));
            lines.add(pvp.msg("board.distance", Messages.arg("distance", distance)));
            lines.add(Component.empty());
            addKd(lines, data);
        } else if (data.state == PvpPlayers.State.FFA) {
            lines.add(pvp.msg("board.kit", Messages.arg("kit", data.ffaKit == null ? "선택 없음" : data.ffaKit.display())));
            lines.add(Component.empty());
            addKd(lines, data);
            lines.add(Component.empty());
            lines.add(pvp.msg("board.streak", Messages.arg("streak", data.streak)));
            lines.add(pvp.msg("board.best", Messages.arg("best", data.count("best_streak"))));
        } else {
            Rank rank = profile.rank();
            lines.add(pvp.msg("board.rank", Messages.styled("rank", rank == Rank.DEFAULT ? "<gray>DEFAULT</gray>" : rank.prefix())));
            lines.add(pvp.msg("board.kd", Messages.arg("kd", kd(data))));
            lines.add(pvp.msg("board.coins", Messages.arg("coins", String.format("%,d", profile.coins()))));
            pvp.duels().queueOf(player).ifPresent(kit -> {
                lines.add(Component.empty());
                lines.add(pvp.msg("board.queue", Messages.arg("kit", kit.display())));
            });
        }
        lines.add(Component.empty());
        lines.add(pvp.msg("board.footer"));
        return new Sidebars.Board(pvp.core().text().get("sidebar.title"), lines);
    }

    private void addKd(List<Component> lines, PvpPlayers.Data data) {
        lines.add(pvp.msg("board.kills", Messages.arg("kills", data.count("kills"))));
        lines.add(pvp.msg("board.deaths", Messages.arg("deaths", data.count("deaths"))));
        lines.add(pvp.msg("board.kd", Messages.arg("kd", kd(data))));
    }

    private static String kd(PvpPlayers.Data data) {
        long k = data.count("kills"), d = data.count("deaths");
        return d == 0 ? String.valueOf(k) : String.format(Locale.ROOT, "%.2f", (double) k / d);
    }
}
