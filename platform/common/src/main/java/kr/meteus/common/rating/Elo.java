package kr.meteus.common.rating;

/**
 * ELO rules. One-on-one changes are the PvP server's (K 32/24/16/10 by the player's own rating, at
 * least one point moved per game). Games with more than two sides use the placement of every side:
 * each pair is scored as a one-on-one result and the changes are averaged over the opponents.
 */
public final class Elo {
    public static final int MIN = 0;
    public static final int MAX = 5000;
    /** Rating of a player who has not played the mode yet. */
    public static final int START = 1000;
    /**
     * Games before a tier is shown (the PvP server calibrated after 10 samples); until then the
     * player is "배치 중" and no tier appears in name tags or rankings.
     */
    public static final int PLACEMENT_GAMES = 10;

    private Elo() {
    }

    public static double expectedScore(int rating, int opponent) {
        int a = Math.clamp(rating, MIN, MAX);
        int b = Math.clamp(opponent, MIN, MAX);
        return 1.0D / (1.0D + Math.pow(10.0D, (b - a) / 400.0D));
    }

    public static int kFactor(int rating) {
        if (rating < 1600) return 32;
        if (rating < 2000) return 24;
        if (rating < 2400) return 16;
        return 10;
    }

    /** Change for a one-on-one result; a win always gains and a loss always costs at least one point. */
    public static int change(int rating, int opponent, boolean won) {
        double expected = expectedScore(rating, opponent);
        int change = (int) Math.round(kFactor(rating) * ((won ? 1.0D : 0.0D) - expected));
        return won ? Math.max(1, change) : Math.min(-1, change);
    }

    public static int apply(int rating, int change) {
        return Math.clamp((long) rating + change, MIN, MAX);
    }

    /**
     * Changes for a game with several sides.
     *
     * @param ratings    rating of each side (a team uses the average of its players)
     * @param placements finishing place of each side, 1 = winner; equal places are a draw between them
     * @return the change for each side, in the same order
     */
    public static int[] placementChanges(int[] ratings, int[] placements) {
        if (ratings.length != placements.length) throw new IllegalArgumentException("ratings and placements differ in length");
        int n = ratings.length;
        int[] changes = new int[n];
        if (n < 2) return changes;
        for (int i = 0; i < n; i++) {
            double total = 0;
            for (int j = 0; j < n; j++) {
                if (i == j) continue;
                double actual = placements[i] < placements[j] ? 1.0D : placements[i] == placements[j] ? 0.5D : 0.0D;
                total += kFactor(ratings[i]) * (actual - expectedScore(ratings[i], ratings[j]));
            }
            int change = (int) Math.round(total / (n - 1));
            boolean best = true, worst = true;
            for (int j = 0; j < n; j++) {
                if (i == j) continue;
                if (placements[j] < placements[i]) best = false;
                if (placements[j] > placements[i]) worst = false;
            }
            // The sole winner always gains and the sole last place always loses, as in one-on-one.
            if (best && !worst) change = Math.max(1, change);
            if (worst && !best) change = Math.min(-1, change);
            changes[i] = change;
        }
        return changes;
    }
}
