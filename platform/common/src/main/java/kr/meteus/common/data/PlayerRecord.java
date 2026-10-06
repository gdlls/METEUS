package kr.meteus.common.data;

import java.time.Instant;
import java.util.List;
import java.util.UUID;
import kr.meteus.common.rank.Rank;

/** What every server needs about a player at join: identity, ranks, settings, coins. */
public record PlayerRecord(
    UUID uuid,
    String name,
    String nick,
    String skinValue,
    String skinSignature,
    PlayerSettings settings,
    List<RankGrant> ranks,
    long coins,
    Instant firstSeen,
    Instant rulesAgreedAt
) {
    public record RankGrant(Rank rank, String source, Instant expiresAt) {
        public boolean activeAt(Instant now) {
            return expiresAt == null || expiresAt.isAfter(now);
        }
    }

    /** The rank in effect now: the highest grant that has not expired. */
    public Rank rank(Instant now) {
        return Rank.highest(ranks.stream().filter(g -> g.activeAt(now)).map(RankGrant::rank).toList());
    }

    /** Name shown to others (the nickname when one is set). */
    public String displayName() {
        return nick != null && !nick.isBlank() ? nick : name;
    }
}
