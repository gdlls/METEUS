package kr.meteus.core.display;

import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.EnumMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import kr.meteus.common.Meteus;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.Profile;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/**
 * The PvP-style board every server shows until a game module provides its own.
 *
 * <p>The board is asked for every player four times a second. Its lines are the same for everyone
 * (date, server, players online) or depend on one value (rank, coins), so each line is parsed once per
 * value and shared: the same component instances also make the sidebar's per-line comparison an
 * identity check. What players see and when it changes are unchanged.
 */
final class DefaultBoard implements Function<Player, Sidebars.Board> {
    private static final DateTimeFormatter DATE = DateTimeFormatter.ofPattern("yyyy.MM.dd");
    private static final ZoneId SEOUL = ZoneId.of("Asia/Seoul");
    private static final int COIN_LINES = 1024;

    private final MeteusCore core;
    private final Map<Rank, Component> rankLines = new EnumMap<>(Rank.class);
    private final Map<Long, Component> coinLines = new LinkedHashMap<>(256, 0.75f, true) {
        @Override
        protected boolean removeEldestEntry(Map.Entry<Long, Component> eldest) {
            return size() > COIN_LINES;
        }
    };
    private String headerDate;
    private Component header;
    private int onlineCount = -1;
    private Component online;

    DefaultBoard(MeteusCore core) {
        this.core = core;
    }

    @Override
    public Sidebars.Board apply(Player player) {
        Profile profile = core.profiles().find(player.getUniqueId()).orElse(null);
        if (profile == null) return null;
        var text = core.text();
        String date = LocalDate.now(SEOUL).format(DATE);
        if (!date.equals(headerDate)) {
            headerDate = date;
            header = text.get("sidebar.header", Messages.arg("date", date), Messages.arg("server", Meteus.instance()));
        }
        int total = core.network().total();
        if (total != onlineCount) {
            onlineCount = total;
            online = text.get("sidebar.online", Messages.arg("online", total));
        }
        Rank rank = profile.rank();
        Component rankLine = rankLines.computeIfAbsent(rank, r ->
            text.get("sidebar.rank", Messages.styled("rank", r == Rank.DEFAULT ? "<gray>DEFAULT</gray>" : r.prefix())));
        Component coinLine = coinLines.computeIfAbsent(profile.coins(), coins ->
            text.get("sidebar.coins", Messages.arg("coins", String.format("%,d", coins))));
        return new Sidebars.Board(text.get("sidebar.title"), List.of(
            header,
            Component.empty(),
            rankLine,
            coinLine,
            Component.empty(),
            online,
            Component.empty(),
            text.get("sidebar.footer")));
    }
}
