package org.qoneq.minestom.rank;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;

public enum Tier {
    LT5("§7§lLT5", "§7", 0),
    HT5("§f§lHT5", "§f", 250),
    LT4("§a§lLT4", "§a", 500),
    HT4("§2§lHT4", "§2", 850),
    LT3("§b§lLT3", "§b", 1300),
    HT3("§3§lHT3", "§3", 1750),
    LT2("§e§lLT2", "§e", 2300),
    HT2("§6§lHT2", "§6", 3000),
    LT1("§c§lLT1", "§c", 3900),
    HT1("§4§lHT1", "§4", 5000);

    private final String displayName;
    private final String prefix;
    private final int minElo;

    Tier(String displayName, String prefix, int minElo) {
        this.displayName = displayName;
        this.prefix = prefix;
        this.minElo = minElo;
    }

    public String getDisplayName() {
        return displayName;
    }

    public String getPrefix() {
        return prefix;
    }

    public int getMinElo() {
        return minElo;
    }

    public Component getPrefixComponent() {
        return LegacyComponentSerializer.legacySection().deserialize(prefix + "§l" + name());
    }

    public static Tier getTierByElo(int elo) {
        Tier result = LT5;
        for (Tier tier : values()) {
            if (elo >= tier.getMinElo()) {
                result = tier;
            } else {
                break;
            }
        }
        return result;
    }

}
