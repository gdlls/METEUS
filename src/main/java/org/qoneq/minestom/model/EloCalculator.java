package org.qoneq.minestom.model;

/**
 * Pure scoring logic for seeding a player's initial ELO from their historical
 * stats. Extracted from {@link PlayerStats} so the formula has a single, tested
 * home instead of living inside the data entity.
 *
 * <p>Deterministic and side-effect free — see {@code EloCalculatorTest}.
 */
public final class EloCalculator {
    /** Players with fewer than this many samples are left uncalibrated (ELO 0). */
    public static final int MIN_SAMPLES = 10;

    /** Hard bounds on the seeded ELO. */
    public static final int MIN_ELO = 0;
    public static final int MAX_ELO = 5000;

    private EloCalculator() {
    }

    /**
     * Seeds an initial ELO from combat and duel history. Blends kill share and
     * duel win share into a performance score, then adds bounded bonuses for
     * sample volume and best streak. Returns {@link #MIN_ELO} until at least
     * {@link #MIN_SAMPLES} samples exist.
     */
    public static int initialEloFromStats(int kills, int deaths, int duelWins, int duelLosses,
                                          int bestKillstreak, int bestDuelWinStreak) {
        int combatSamples = Math.max(0, kills) + Math.max(0, deaths);
        int duelGames = Math.max(0, duelWins) + Math.max(0, duelLosses);
        int samples = Math.max(combatSamples, duelGames);
        if (samples < MIN_SAMPLES) return MIN_ELO;

        double killShare = combatSamples > 0 ? (double) Math.max(0, kills) / combatSamples : 0.5D;
        double duelShare = duelGames > 0 ? (double) Math.max(0, duelWins) / duelGames : killShare;
        double performance = duelGames > 0 ? killShare * 0.45D + duelShare * 0.55D : killShare;
        int bestStreak = Math.max(bestKillstreak, bestDuelWinStreak);

        double performanceScore = (performance - 0.5D) * 3200.0D;
        double sampleScore = Math.min(300.0D, Math.log1p(samples) * 45.0D);
        double streakScore = Math.min(300.0D, Math.max(0, bestStreak) * 18.0D);

        return Math.clamp((int) Math.round(performanceScore + sampleScore + streakScore), MIN_ELO, MAX_ELO);
    }
}
