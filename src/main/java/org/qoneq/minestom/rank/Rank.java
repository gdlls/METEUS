package org.qoneq.minestom.rank;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.minimessage.MiniMessage;

public enum Rank {
    DEFAULT("", 0, NamedTextColor.GRAY, 0, 25, 40, 0, false, false, false, false, false, 30),
    VIP("VIP", 10000, NamedTextColor.GREEN, 4900, 35, 60, 5, true, false, false, false, true, 40),
    MVP("MVP", 25000, NamedTextColor.AQUA, 9900, 50, 80, 10, true, true, false, false, true, 50),
    DIAMOND("DIAMOND", 50000, NamedTextColor.DARK_AQUA, 16900, 70, 120, 15, true, true, true, false, true, 60),
    ELITE("ELITE", 100000, NamedTextColor.YELLOW, 24900, 100, 150, 20, true, true, true, false, true, 80),
    MASTER("MASTER", 200000, NamedTextColor.DARK_PURPLE, 34900, 150, 300, 25, true, true, true, true, true, 100),
    YOUTUBER("YOUTUBER", -1, NamedTextColor.RED, -1, 300, 1000, 50, true, true, true, true, true, 300),
    MODERATOR("MODERATOR", -1, NamedTextColor.DARK_GREEN, -1, 200, 1000, 100, true, true, true, true, true, 100),
    ADMIN("ADMIN", -1, NamedTextColor.DARK_RED, -1, 200, 1000, 100, true, true, true, true, true, 100),
    OWNER("OWNER", -1, NamedTextColor.DARK_RED, -1, 200, 1000, 100, true, true, true, true, true, 100);

    private final String prefix;
    private final int cost;
    private final NamedTextColor color;
    private final int tokenPrice;
    private final int maxGuildMembers;
    private final int maxFriends;
    private final int shopDiscount;
    private final boolean canNickname;
    private final boolean nicknameColorable;
    private final boolean canGuildColor;
    private final boolean rankColorable;
    private final boolean canFly;
    private final int maxPartyMembers;

    Rank(String prefix, int cost, NamedTextColor color, int tokenPrice, int maxGuildMembers, int maxFriends,
            int shopDiscount, boolean canNickname, boolean nicknameColorable, boolean canGuildColor, boolean rankColorable, boolean canFly, int maxPartyMembers) {
        this.prefix = prefix;
        this.cost = cost;
        this.color = color;
        this.tokenPrice = tokenPrice;
        this.maxGuildMembers = maxGuildMembers;
        this.maxFriends = maxFriends;
        this.shopDiscount = shopDiscount;
        this.canNickname = canNickname;
        this.nicknameColorable = nicknameColorable;
        this.canGuildColor = canGuildColor;
        this.rankColorable = rankColorable;
        this.canFly = canFly;
        this.maxPartyMembers = maxPartyMembers;
    }

    public Component getPrefixComponent() {
        if (this == DEFAULT)
            return Component.empty();

        MiniMessage mm = MiniMessage.miniMessage();
        return switch (this) {
            case VIP -> mm.deserialize("<gradient:#00E676:#B9F6CA><bold>VIP");
            case MVP -> mm.deserialize("<gradient:#0277BD:#81D4FA><bold>MVP");
            case DIAMOND -> mm.deserialize("<gradient:#4DD0E1:#FFFFFF><bold>DIAMOND");
            case ELITE -> mm.deserialize("<gradient:#F57F17:#FFF59D><bold>ELITE");
            case MASTER -> mm.deserialize("<gradient:#6A1B9A:#CE93D8><bold>MASTER");
            case YOUTUBER -> mm.deserialize("<gradient:#C62828:#FFCDD2><bold>YOUTUBER");
            case MODERATOR -> mm.deserialize("<gradient:#1B5E20:#A5D6A7><bold>MODERATOR");
            case ADMIN -> mm.deserialize("<gradient:#B71C1C:#FF8A80><bold>ADMIN");
            case OWNER -> mm.deserialize("<gradient:#FF5555:#FF8888><bold>OWNER");
            default -> Component.text(prefix, color);
        };
    }

    public int getCost() {
        return cost;
    }

    public NamedTextColor getColor() {
        return color;
    }

    public int getPrecedence() {
        return this.ordinal();
    }

    public boolean isAtLeast(Rank other) {
        return this.ordinal() >= other.ordinal();
    }

    public String getDisplayName() {
        return this.name();
    }

    public int getTokenPrice() {
        return tokenPrice;
    }

    public int getMaxGuildMembers() {
        return maxGuildMembers;
    }

    public int getMaxFriends() {
        return maxFriends;
    }

    public int getShopDiscount() {
        return shopDiscount;
    }

    public boolean canNickname() {
        return canNickname;
    }

    public boolean isNicknameColorable() {
        return nicknameColorable;
    }

    public boolean canGuildColor() {
        return canGuildColor;
    }

    public boolean canRankColor() {
        return rankColorable;
    }

    public boolean canFly() {
        return canFly;
    }

    public int getMaxPartyMembers() {
        return maxPartyMembers;
    }

    public boolean isStaff() {
        return isAtLeastModerator();
    }

    public boolean isOwner() {
        return this == OWNER;
    }

    public boolean isAtLeastAdmin() {
        return this == ADMIN || this == OWNER;
    }

    public boolean isAtLeastModerator() {
        return this == MODERATOR || this == ADMIN || this == OWNER;
    }

    public static String[] names() {
        Rank[] values = values();
        String[] names = new String[values.length];
        for (int i = 0; i < values.length; i++) {
            names[i] = values[i].name();
        }
        return names;
    }
}
