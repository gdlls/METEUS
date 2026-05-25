package org.qoneq.minestom.cosmetic;

public enum CosmeticType {
    TRAIL("이동 파티클", "<aqua>"),
    KILL_EFFECT("처치 효과", "<red>"),
    DEATH_EFFECT("사망 효과", "<gray>"),
    ITEM_SKIN("아이템 스킨", "<yellow>");

    private final String displayName;
    private final String color;

    CosmeticType(String displayName, String color) {
        this.displayName = displayName;
        this.color = color;
    }

    public String getDisplayName() {
        return displayName;
    }

    public String getColor() {
        return color;
    }

    public String getFormattedName() {
        return color + displayName;
    }
}
