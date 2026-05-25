package org.qoneq.minestom.rank;

import org.junit.Test;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.model.PlayerStats;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

public class TierTest {
    @Test
    public void tierComesFromEloOnly() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(79);
        stats.setDeaths(87);
        stats.setBestKillstreak(7);
        stats.setElo(1300);

        assertEquals(Tier.LT3, stats.getTier());
    }

    @Test
    public void lowTierPlayersGainMoreThanTheyLoseAgainstEqualElo() {
        PlayerStats winner = statsWithElo(250);
        PlayerStats loser = statsWithElo(250);

        PlayerStats.applyEloChange(winner, loser);

        assertEquals(264, winner.getElo());
        assertEquals(244, loser.getElo());
    }

    @Test
    public void higherTierEqualMatchLosesMoreThanItGains() {
        PlayerStats winner = statsWithElo(1300);
        PlayerStats loser = statsWithElo(1300);

        PlayerStats.applyEloChange(winner, loser);

        int gained = winner.getElo() - 1300;
        int lost = 1300 - loser.getElo();

        assertEquals(9, gained);
        assertEquals(10, lost);
        assertTrue(lost > gained);
    }

    @Test
    public void topTierEqualMatchIsStronglyDeflationary() {
        PlayerStats winner = statsWithElo(5000);
        PlayerStats loser = statsWithElo(5000);

        PlayerStats.applyEloChange(winner, loser);

        int gained = winner.getElo() - 5000;
        int lost = 5000 - loser.getElo();

        assertEquals(4, gained);
        assertEquals(21, lost);
    }

    @Test
    public void kitEloChangesOnlyThatKitAndDisplayEloUsesAverage() {
        PlayerStats winner = statsWithElo(1300);
        PlayerStats loser = statsWithElo(1300);

        PlayerStats.applyEloChange(winner, loser, PVPKit.MACE);

        assertEquals(1309, winner.getKitElo(PVPKit.MACE));
        assertEquals(1300, winner.getKitElo(PVPKit.SWORD));
        assertEquals(1301, winner.getElo());
        assertEquals(Tier.LT3, winner.getKitTier(PVPKit.MACE));
        assertEquals(Tier.LT3, winner.getTier());
    }

    @Test
    public void kitElosRoundTripThroughSerializedForm() {
        PlayerStats stats = statsWithElo(500);
        stats.setKitElo(PVPKit.SWORD, 900);
        stats.setKitElo(PVPKit.MACE, 1200);

        PlayerStats loaded = statsWithElo(500);
        loaded.deserializeKitElos(stats.serializeKitElos());

        assertEquals(900, loaded.getKitElo(PVPKit.SWORD));
        assertEquals(1200, loaded.getKitElo(PVPKit.MACE));
        assertEquals(stats.getElo(), loaded.getElo());
    }

    @Test
    public void badExistingStatsRecalibrateBelowHt4() {
        int calibrated = PlayerStats.calculateInitialEloFromStats(61, 93, 0, 0, 8, 0);

        assertEquals(Tier.LT5, Tier.getTierByElo(calibrated));
    }

    @Test
    public void losingExistingStatsDoNotRecalibrateToLt3() {
        int calibrated = PlayerStats.calculateInitialEloFromStats(79, 87, 0, 0, 7, 0);

        assertEquals(Tier.HT5, Tier.getTierByElo(calibrated));
    }

    private PlayerStats statsWithElo(int elo) {
        PlayerStats stats = new PlayerStats();
        stats.setElo(elo);
        return stats;
    }
}
