package kr.meteus.common.rank;

import java.util.Locale;
import java.util.Optional;

/**
 * Network ranks, from the PvP server (MeteusFolia). Purchasable ranks have a coin cost; staff and
 * creator ranks are granted from the server console. A player can hold several ranks at once (with
 * expiry); the one with the highest precedence is in effect.
 *
 * <p>Perk numbers are the PvP values. {@link #coinMultiplier()} carries the SkyWarsReloaded VIP
 * multipliers (x2/x3/x4/x5/x10), which map onto VIP..MASTER.</p>
 */
// Staff and creator tags follow the PvP server (the network's chat style).
public enum Rank {
    //            prefix MiniMessage                                   cost  guild friends disc nick gcol rcol fly party prec mult
    DEFAULT("", "<gray>", 0, 25, 40, 0, false, false, false, false, 30, 0, 1),
    VIP("<gradient:#00C853:#81C784><bold>VIP</bold></gradient>", "<green>", 4900, 35, 60, 5, true, false, false, true, 40, 10, 2),
    MVP("<gradient:#0277BD:#29B6F6><bold>MVP</bold></gradient>", "<aqua>", 9900, 50, 80, 10, true, false, false, true, 50, 20, 3),
    DIAMOND("<gradient:#00ACC1:#B2EBF2><bold>DIAMOND</bold></gradient>", "<dark_aqua>", 16900, 70, 120, 15, true, true, false, true, 60, 30, 4),
    ELITE("<gradient:#F57F17:#FFD54F><bold>ELITE</bold></gradient>", "<yellow>", 24900, 100, 150, 20, true, true, false, true, 80, 40, 5),
    MASTER("<gradient:#6A1B9A:#BA68C8><bold>MASTER</bold></gradient>", "<dark_purple>", 34900, 150, 300, 25, true, true, true, true, 100, 50, 10),
    YOUTUBER("<gradient:#FF1A1A:#FF7070><bold>YOUTUBER</bold></gradient>", "<red>", -1, 300, 1000, 50, true, true, true, true, 300, 60, 10),
    MODERATOR("<gradient:#33FF55:#B8FFC4><bold>MODERATOR</bold></gradient>", "<dark_green>", -1, 200, 1000, 100, true, true, true, true, 100, 70, 10),
    ADMIN("<gradient:#3DB8FF:#D6F1FF><bold>ADMIN</bold></gradient>", "<dark_red>", -1, 200, 1000, 100, true, true, true, true, 100, 80, 10),
    OWNER("<gradient:#FFEB84:#FFB908><bold>OWNER</bold></gradient>", "<dark_red>", -1, 200, 1000, 100, true, true, true, true, 100, 90, 10);

    private final String prefix;
    private final String nameColor;
    private final int cost;
    private final int maxGuildMembers;
    private final int maxFriends;
    private final int shopDiscount;
    private final boolean canNickname;
    private final boolean canGuildColor;
    private final boolean canRankColor;
    private final boolean canFly;
    private final int maxPartyMembers;
    private final int precedence;
    private final int coinMultiplier;

    Rank(String prefix, String nameColor, int cost, int maxGuildMembers, int maxFriends, int shopDiscount,
         boolean canNickname, boolean canGuildColor, boolean canRankColor, boolean canFly, int maxPartyMembers,
         int precedence, int coinMultiplier) {
        this.prefix = prefix;
        this.nameColor = nameColor;
        this.cost = cost;
        this.maxGuildMembers = maxGuildMembers;
        this.maxFriends = maxFriends;
        this.shopDiscount = shopDiscount;
        this.canNickname = canNickname;
        this.canGuildColor = canGuildColor;
        this.canRankColor = canRankColor;
        this.canFly = canFly;
        this.maxPartyMembers = maxPartyMembers;
        this.precedence = precedence;
        this.coinMultiplier = coinMultiplier;
    }

    /** MiniMessage prefix shown before the name (empty for DEFAULT). */
    public String prefix() { return prefix; }

    /** MiniMessage open tag for the player's name colour. */
    public String nameColor() { return nameColor; }

    /** Coin price in the rank shop, or -1 when the rank cannot be bought. */
    public int cost() { return cost; }

    public boolean purchasable() { return cost > 0; }

    public int maxGuildMembers() { return maxGuildMembers; }

    public int maxFriends() { return maxFriends; }

    public int shopDiscount() { return shopDiscount; }

    public boolean canNickname() { return canNickname; }

    public boolean canGuildColor() { return canGuildColor; }

    public boolean canRankColor() { return canRankColor; }

    public boolean canFly() { return canFly; }

    public int maxPartyMembers() { return maxPartyMembers; }

    public int precedence() { return precedence; }

    public int coinMultiplier() { return coinMultiplier; }

    public boolean isAtLeast(Rank other) { return precedence >= other.precedence; }

    public boolean isStaff() { return isAtLeast(MODERATOR); }

    /** Lower-case id used in the database and in permission nodes ({@code meteus.rank.vip}). */
    public String id() { return name().toLowerCase(Locale.ROOT); }

    public static Optional<Rank> byId(String id) {
        if (id == null) return Optional.empty();
        try {
            return Optional.of(valueOf(id.trim().toUpperCase(Locale.ROOT)));
        } catch (IllegalArgumentException e) {
            return Optional.empty();
        }
    }

    public static Rank highest(Iterable<Rank> ranks) {
        Rank best = DEFAULT;
        for (Rank rank : ranks) {
            if (rank != null && rank.precedence > best.precedence) best = rank;
        }
        return best;
    }
}
