package kr.meteus.common.rank;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.List;
import org.junit.jupiter.api.Test;

class RankTest {
    @Test
    void highestRankWins() {
        assertEquals(Rank.ADMIN, Rank.highest(List.of(Rank.VIP, Rank.ADMIN, Rank.MASTER)));
        assertEquals(Rank.DEFAULT, Rank.highest(List.of()));
    }

    @Test
    void idsRoundTrip() {
        for (Rank rank : Rank.values()) assertEquals(rank, Rank.byId(rank.id()).orElseThrow());
        assertTrue(Rank.byId("nope").isEmpty());
    }

    @Test
    void onlyShopRanksAreBuyable() {
        assertTrue(Rank.VIP.purchasable());
        assertFalse(Rank.YOUTUBER.purchasable());
        assertFalse(Rank.DEFAULT.purchasable());
    }

    @Test
    void staffStartsAtModerator() {
        assertFalse(Rank.YOUTUBER.isStaff());
        assertTrue(Rank.MODERATOR.isStaff());
        assertTrue(Rank.OWNER.isStaff());
    }

    @Test
    void tiersFollowElo() {
        assertEquals(Tier.LT5, Tier.of(999));
        assertEquals(Tier.HT5, Tier.of(1000));
        assertEquals(Tier.LT3, Tier.of(1650));
        assertEquals(Tier.HT1, Tier.of(5000));
    }
}
