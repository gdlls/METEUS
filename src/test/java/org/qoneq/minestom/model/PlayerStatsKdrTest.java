package org.qoneq.minestom.model;

import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

import static org.junit.jupiter.api.Assertions.*;

class PlayerStatsKdrTest {

    @Test
    @DisplayName("0 kills / 0 deaths returns 0.0")
    void testZeroDeathsZeroKills_returnsZero() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(0);
        stats.setDeaths(0);
        assertEquals(0.0, stats.getKDRatio(), 1e-9);
        assertFalse(Double.isNaN(stats.getKDRatio()));
        assertFalse(Double.isInfinite(stats.getKDRatio()));
    }

    @Test
    @DisplayName("50 kills / 0 deaths returns 50.0")
    void testFiftyKillsZeroDeaths_returnsFifty() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(50);
        stats.setDeaths(0);
        assertEquals(50.0, stats.getKDRatio(), 1e-9);
        assertFalse(Double.isNaN(stats.getKDRatio()));
        assertFalse(Double.isInfinite(stats.getKDRatio()));
    }

    @Test
    @DisplayName("0 kills / 10 deaths returns 0.0")
    void testZeroKillsTenDeaths_returnsZero() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(0);
        stats.setDeaths(10);
        assertEquals(0.0, stats.getKDRatio(), 1e-9);
        assertFalse(Double.isNaN(stats.getKDRatio()));
        assertFalse(Double.isInfinite(stats.getKDRatio()));
    }

    @Test
    @DisplayName("Normal kills and deaths returns correct ratio (10/4 = 2.5)")
    void testNormalKillsAndDeaths_returnsRatio() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(10);
        stats.setDeaths(4);
        assertEquals(2.5, stats.getKDRatio(), 1e-9);
    }

    @Test
    @DisplayName("Verify KDR is not inverted (kills / deaths, not deaths / kills)")
    void testKdrNotInverted() {
        PlayerStats statsHighKdr = new PlayerStats();
        statsHighKdr.setKills(100);
        statsHighKdr.setDeaths(10);
        assertEquals(10.0, statsHighKdr.getKDRatio(), 1e-9);

        PlayerStats statsLowKdr = new PlayerStats();
        statsLowKdr.setKills(10);
        statsLowKdr.setDeaths(100);
        assertEquals(0.1, statsLowKdr.getKDRatio(), 1e-9);

        assertTrue(statsHighKdr.getKDRatio() > statsLowKdr.getKDRatio(),
                "Higher kill count with lower death count must produce higher KDR");
    }

    @Test
    @DisplayName("Extreme integer values: Integer.MAX_VALUE kills / 1 death")
    void testExtremeIntegerValues_maxKillsOneDeath() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(Integer.MAX_VALUE);
        stats.setDeaths(1);
        assertEquals((double) Integer.MAX_VALUE, stats.getKDRatio(), 1e-9);
        assertFalse(Double.isNaN(stats.getKDRatio()));
        assertFalse(Double.isInfinite(stats.getKDRatio()));
    }

    @Test
    @DisplayName("Extreme integer values: Integer.MAX_VALUE kills / Integer.MAX_VALUE deaths")
    void testExtremeIntegerValues_maxKillsMaxDeaths() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(Integer.MAX_VALUE);
        stats.setDeaths(Integer.MAX_VALUE);
        assertEquals(1.0, stats.getKDRatio(), 1e-9);
    }

    @Test
    @DisplayName("Extreme integer values: 1 kill / Integer.MAX_VALUE deaths")
    void testExtremeIntegerValues_oneKillMaxDeaths() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(1);
        stats.setDeaths(Integer.MAX_VALUE);
        double expected = 1.0 / (double) Integer.MAX_VALUE;
        assertEquals(expected, stats.getKDRatio(), 1e-15);
        assertTrue(stats.getKDRatio() > 0.0);
    }

    @Test
    @DisplayName("Extreme integer values: Integer.MAX_VALUE kills / 0 deaths")
    void testExtremeIntegerValues_maxKillsZeroDeaths() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(Integer.MAX_VALUE);
        stats.setDeaths(0);
        assertEquals((double) Integer.MAX_VALUE, stats.getKDRatio(), 1e-9);
        assertFalse(Double.isNaN(stats.getKDRatio()));
        assertFalse(Double.isInfinite(stats.getKDRatio()));
    }

    @Test
    @DisplayName("Negative kills and deaths are clamped to 0 and do not return negative KDR")
    void testNegativeKillsAndDeathsClampedToZero() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(-50);
        stats.setDeaths(-20);
        assertEquals(0, stats.getKills());
        assertEquals(0, stats.getDeaths());
        assertEquals(0.0, stats.getKDRatio(), 1e-9);
    }

    @Test
    @DisplayName("addKill and addDeath at Integer.MAX_VALUE boundary do not overflow")
    void testAddKillAddDeathOverflowProtection() {
        PlayerStats stats = new PlayerStats();
        stats.setKills(Integer.MAX_VALUE);
        stats.setDeaths(Integer.MAX_VALUE);

        stats.addKill();
        stats.addDeath();

        assertEquals(Integer.MAX_VALUE, stats.getKills());
        assertEquals(Integer.MAX_VALUE, stats.getDeaths());
        assertEquals(1.0, stats.getKDRatio(), 1e-9);
        assertTrue(stats.getKDRatio() >= 0.0);
    }

    @Test
    @DisplayName("Concurrent modifications do not cause crash or invalid state")
    void testConcurrentAccess_noCrashOrCorruptedState() throws InterruptedException {
        PlayerStats stats = new PlayerStats();
        int threads = 8;
        int opsPerThread = 5000;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        CountDownLatch latch = new CountDownLatch(1);
        AtomicBoolean errorEncountered = new AtomicBoolean(false);

        for (int i = 0; i < threads; i++) {
            final int threadId = i;
            executor.submit(() -> {
                try {
                    latch.await();
                    for (int j = 0; j < opsPerThread; j++) {
                        if (threadId % 2 == 0) {
                            stats.addKill();
                        } else {
                            stats.addDeath();
                        }
                        double kdr = stats.getKDRatio();
                        if (Double.isNaN(kdr) || Double.isInfinite(kdr) || kdr < 0.0) {
                            errorEncountered.set(true);
                        }
                    }
                } catch (Exception e) {
                    errorEncountered.set(true);
                }
            });
        }

        latch.countDown();
        executor.shutdown();
        boolean finished = executor.awaitTermination(10, TimeUnit.SECONDS);

        assertTrue(finished, "Executor completed within timeout");
        assertFalse(errorEncountered.get(), "No NaN, infinite, or negative KDR encountered during concurrent ops");
        assertTrue(stats.getKDRatio() >= 0.0);
    }
}

