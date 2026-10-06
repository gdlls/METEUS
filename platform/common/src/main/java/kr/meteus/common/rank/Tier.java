package kr.meteus.common.rank;

/**
 * Skill tiers by ELO (PvP server values): LT5 below 1000, then a step every 200 up to HT1 at 2600.
 * Shown in name tags and the tab list when the player's "show tier" setting is on.
 */
public enum Tier {
    LT5("<gray>", 0),
    HT5("<white>", 1000),
    LT4("<green>", 1200),
    HT4("<dark_green>", 1400),
    LT3("<aqua>", 1600),
    HT3("<dark_aqua>", 1800),
    LT2("<yellow>", 2000),
    HT2("<gold>", 2200),
    LT1("<red>", 2400),
    HT1("<dark_red>", 2600);

    private final String color;
    private final int minElo;

    Tier(String color, int minElo) {
        this.color = color;
        this.minElo = minElo;
    }

    /** MiniMessage open tag of the tier colour. */
    public String color() { return color; }

    public int minElo() { return minElo; }

    /** Bold coloured tier label, e.g. {@code <aqua><bold>LT3</bold>}. */
    public String label() { return color + "<bold>" + name() + "</bold>"; }

    public static Tier of(int elo) {
        Tier result = LT5;
        for (Tier tier : values()) {
            if (elo >= tier.minElo) result = tier;
            else break;
        }
        return result;
    }
}
