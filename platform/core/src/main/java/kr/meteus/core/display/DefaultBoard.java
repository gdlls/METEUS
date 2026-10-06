package kr.meteus.core.display;

import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.List;
import java.util.function.Function;
import kr.meteus.common.Meteus;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.Profile;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/** The PvP-style board every server shows until a game module provides its own. */
final class DefaultBoard implements Function<Player, Sidebars.Board> {
    private static final DateTimeFormatter DATE = DateTimeFormatter.ofPattern("yyyy.MM.dd");
    private static final ZoneId SEOUL = ZoneId.of("Asia/Seoul");

    private final MeteusCore core;

    DefaultBoard(MeteusCore core) {
        this.core = core;
    }

    @Override
    public Sidebars.Board apply(Player player) {
        Profile profile = core.profiles().find(player.getUniqueId()).orElse(null);
        if (profile == null) return null;
        Rank rank = profile.rank();
        var text = core.text();
        return new Sidebars.Board(text.get("sidebar.title"), List.of(
            text.get("sidebar.header", Messages.arg("date", LocalDate.now(SEOUL).format(DATE)), Messages.arg("server", Meteus.instance())),
            Component.empty(),
            text.get("sidebar.rank", Messages.styled("rank", rank == Rank.DEFAULT ? "<gray>DEFAULT</gray>" : rank.prefix())),
            text.get("sidebar.coins", Messages.arg("coins", String.format("%,d", profile.coins()))),
            Component.empty(),
            text.get("sidebar.online", Messages.arg("online", core.network().total())),
            Component.empty(),
            text.get("sidebar.footer")));
    }
}
