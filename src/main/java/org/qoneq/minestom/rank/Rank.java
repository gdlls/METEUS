package org.qoneq.minestom.rank;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.minimessage.MiniMessage;

public enum Rank {
    // 토큰/코인 통합: 단일 화폐(코인)만 사용. 가격은 기존 토큰 가격 그대로 코인 단위로 전환.
    DEFAULT("", 0, NamedTextColor.GRAY, 25, 40, 0, false, false, false, false, 30, 0),
    VIP("VIP", 4900, NamedTextColor.GREEN, 35, 60, 5, true, false, false, true, 40, 10),
    MVP("MVP", 9900, NamedTextColor.AQUA, 50, 80, 10, true, false, false, true, 50, 20),
    DIAMOND("DIAMOND", 16900, NamedTextColor.DARK_AQUA, 70, 120, 15, true, true, false, true, 60, 30),
    ELITE("ELITE", 24900, NamedTextColor.YELLOW, 100, 150, 20, true, true, false, true, 80, 40),
    MASTER("MASTER", 34900, NamedTextColor.DARK_PURPLE, 150, 300, 25, true, true, true, true, 100, 50),
    YOUTUBER("YOUTUBER", -1, NamedTextColor.RED, 300, 1000, 50, true, true, true, true, 300, 60),
    MODERATOR("MODERATOR", -1, NamedTextColor.DARK_GREEN, 200, 1000, 100, true, true, true, true, 100, 70),
    ADMIN("ADMIN", -1, NamedTextColor.DARK_RED, 200, 1000, 100, true, true, true, true, 100, 80),
    OWNER("OWNER", -1, NamedTextColor.DARK_RED, 200, 1000, 100, true, true, true, true, 100, 90);

    private final String prefix;
    private final int cost;
    private final NamedTextColor color;
    private final int maxGuildMembers;
    private final int maxFriends;
    private final int shopDiscount;
    private final boolean canNickname;
    private final boolean canGuildColor;
    private final boolean rankColorable;
    private final boolean canFly;
    private final int maxPartyMembers;
    private final int precedence;

    Rank(String prefix, int cost, NamedTextColor color, int maxGuildMembers, int maxFriends,
            int shopDiscount, boolean canNickname, boolean canGuildColor, boolean rankColorable, boolean canFly, int maxPartyMembers, int precedence) {
        this.prefix = prefix;
        this.cost = cost;
        this.color = color;
        this.maxGuildMembers = maxGuildMembers;
        this.maxFriends = maxFriends;
        this.shopDiscount = shopDiscount;
        this.canNickname = canNickname;
        this.canGuildColor = canGuildColor;
        this.rankColorable = rankColorable;
        this.canFly = canFly;
        this.maxPartyMembers = maxPartyMembers;
        this.precedence = precedence;
    }

    public Component getPrefixComponent() {
        if (this == DEFAULT)
            return Component.empty();

        MiniMessage mm = MiniMessage.miniMessage();
        return switch (this) {
            // 끝 색을 약간 진하게 조정해 검은 배경에서 가독성 확보.
            case VIP -> mm.deserialize("<gradient:#00C853:#81C784><bold>VIP");
            case MVP -> mm.deserialize("<gradient:#0277BD:#29B6F6><bold>MVP");
            case DIAMOND -> mm.deserialize("<gradient:#00ACC1:#B2EBF2><bold>DIAMOND");
            case ELITE -> mm.deserialize("<gradient:#F57F17:#FFD54F><bold>ELITE");
            case MASTER -> mm.deserialize("<gradient:#6A1B9A:#BA68C8><bold>MASTER");
            case YOUTUBER -> mm.deserialize("<gradient:#C62828:#EF9A9A><bold>YOUTUBER");
            case MODERATOR -> mm.deserialize("<gradient:#1B5E20:#81C784><bold>MODERATOR");
            case ADMIN -> mm.deserialize("<gradient:#B71C1C:#E57373><bold>ADMIN");
            case OWNER -> mm.deserialize("<gradient:#FF4444:#FF7777><bold>OWNER");
            default -> Component.text(prefix, color);
        };
    }

    public int getCost() {
        return cost;
    }

    public NamedTextColor getColor() {
        return color;
    }

    /**
     * 명시적 랭크 가중치. 높을수록 상위 랭크.
     * 선언 순서와 무관하게 동작하므로 중간에 랭크를 추가해도 비교가 깨지지 않는다.
     * (DEFAULT 0 < VIP 10 < MVP 20 < DIAMOND 30 < ELITE 40 < MASTER 50 < YOUTUBER 60 < MODERATOR 70 < ADMIN 80 < OWNER 90)
     */
    public int getPrecedence() {
        return precedence;
    }

    public boolean isAtLeast(Rank other) {
        return this.precedence >= other.precedence;
    }

    public String getDisplayName() {
        return this.name();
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

    /**
     * 클라이언트 명령어 제안용 permission level (단일 진실의 원천).
     * MODERATOR=2, ADMIN=3, OWNER=4, 그 외 0.
     * (OP 는 ops.json 멤버십과 별개로 항상 4.)
     */
    public int getPermissionLevel() {
        if (isOwner()) return 4;
        if (isAtLeastAdmin()) return 3;
        if (isAtLeastModerator()) return 2;
        return 0;
    }

    public boolean isOwner() {
        return this == OWNER;
    }

    public boolean isAtLeastAdmin() {
        return this.precedence >= ADMIN.precedence;
    }

    public boolean isAtLeastModerator() {
        return this.precedence >= MODERATOR.precedence;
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
