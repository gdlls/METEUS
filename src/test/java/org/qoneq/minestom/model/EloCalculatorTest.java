package org.qoneq.minestom.model;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

/**
 * 5-8: EloCalculator boundary / edge case tests.
 * 기존 docstring에 "see EloCalculatorTest" 언급만 있었고 실제 테스트는 부재.
 */
class EloCalculatorTest {

    @Test
    void lessThanMinSamples_returnsZero() {
        // samples = 0..9 → MIN_ELO (uncalibrated)
        for (int samples = 0; samples < EloCalculator.MIN_SAMPLES; samples++) {
            int elo = EloCalculator.initialEloFromStats(samples, 0, 0, 0, 0, 0);
            assertEquals(EloCalculator.MIN_ELO, elo, "samples=" + samples + " should be uncalibrated");
        }
    }

    @Test
    void perfectWinRate_withSamples_returnsMax() {
        // kills=100, deaths=0, duel=0 → performance=1.0, score = (1-0.5)*3200=1600
        // 5-8: MAX_ELO cap이 5000. sample+streak bonus 포함 시 1600+sample+streak ≤ 2200.
        int elo = EloCalculator.initialEloFromStats(100, 0, 0, 0, 50, 10);
        assertTrue(elo > 1000, "100% winrate with samples should be > 1000, got " + elo);
        assertTrue(elo <= EloCalculator.MAX_ELO, "should be <= MAX_ELO");
    }

    @Test
    void negativeInputs_areClamped() {
        // 음수 입력도 안전하게 처리
        int elo = EloCalculator.initialEloFromStats(-1, -1, -1, -1, -5, -10);
        assertEquals(EloCalculator.MIN_ELO, elo);
    }

    @Test
    void duelWeighted_moreThanCombatOnly() {
        // 같은 combat이지만 duel에서 강한 player는 더 높은 ELO.
        int combatOnly = EloCalculator.initialEloFromStats(50, 50, 0, 0, 0, 0);
        int duelHeavy = EloCalculator.initialEloFromStats(50, 50, 50, 0, 0, 0);
        assertTrue(duelHeavy > combatOnly, "duel 100% should be > combat 50%, got "
                + duelHeavy + " vs " + combatOnly);
    }

    @Test
    void sampleCount_logarithmicSaturation() {
        // sample bonus: log1p(samples) * 45, capped at 300.
        // samples=10 → ~104, samples=100 → ~208, samples=1000 → ~311 → cap 300
        int elo10 = EloCalculator.initialEloFromStats(10, 0, 0, 0, 0, 0);
        int elo100 = EloCalculator.initialEloFromStats(100, 0, 0, 0, 0, 0);
        int elo1000 = EloCalculator.initialEloFromStats(1000, 0, 0, 0, 0, 0);
        // performance = 1.0 (100% winrate) → +1600 base
        // log saturation: 10→104, 100→207, 1000→311
        // elo10 ≈ 1600+104=1704, elo100 ≈ 1600+207=1807, elo1000 ≈ 1600+300=1900
        assertTrue(elo10 < elo100, "samples 10 should be < samples 100");
        assertTrue(elo100 < elo1000, "samples 100 should be < samples 1000");
    }

    @Test
    void streak_cappedAt300() {
        // streakScore = min(300, max(0, bestStreak) * 18)
        // streak=10 → 180, streak=20 → 360 → cap 300
        int elo10 = EloCalculator.initialEloFromStats(20, 0, 0, 0, 10, 0);
        int elo20 = EloCalculator.initialEloFromStats(20, 0, 0, 0, 20, 0);
        int elo50 = EloCalculator.initialEloFromStats(20, 0, 0, 0, 50, 0);
        assertTrue(elo10 < elo20, "streak 10 should be < streak 20");
        assertEquals(elo20, elo50, "streak 20 and 50 should both be capped at 300");
    }

    @Test
    void fiftyFifty_returnsBaseOnly() {
        // 50% winrate → performance 0.5 → performanceScore = 0
        int elo = EloCalculator.initialEloFromStats(50, 50, 0, 0, 0, 0);
        // base 0 + sample bonus (log1p(100)*45 ≈ 207) + 0 = 207
        assertTrue(elo > 150 && elo < 300, "50% winrate should give sample bonus only, got " + elo);
    }

    @Test
    void zeroPercent_returnsNegative_clampedToZero() {
        // performance 0 → score = -1600, sample bonus positive but smaller
        int elo = EloCalculator.initialEloFromStats(0, 100, 0, 0, 0, 0);
        // 100 deaths, 0 kills → 0% → -1600 + 207 (sample) = -1393 → clamp to 0
        assertEquals(EloCalculator.MIN_ELO, elo);
    }
}
