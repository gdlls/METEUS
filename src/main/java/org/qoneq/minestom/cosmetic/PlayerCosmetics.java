package org.qoneq.minestom.cosmetic;

import java.util.EnumMap;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

public class PlayerCosmetics {
    private final Set<Cosmetic> ownedCosmetics = new HashSet<>();
    private final Map<CosmeticType, Cosmetic> equippedCosmetics = new EnumMap<>(CosmeticType.class);

    public boolean owns(Cosmetic cosmetic) {
        return ownedCosmetics.contains(cosmetic);
    }

    public void addCosmetic(Cosmetic cosmetic) {
        ownedCosmetics.add(cosmetic);
    }

    public void equip(Cosmetic cosmetic) {
        if (!owns(cosmetic)) {
            return;
        }
        equippedCosmetics.put(cosmetic.getType(), cosmetic);
    }

    public void unequip(CosmeticType type) {
        equippedCosmetics.remove(type);
    }

    public Cosmetic getEquipped(CosmeticType type) {
        return equippedCosmetics.get(type);
    }

    public boolean hasEquipped(CosmeticType type) {
        return equippedCosmetics.containsKey(type);
    }

    public Set<Cosmetic> getOwnedCosmetics() {
        return new HashSet<>(ownedCosmetics);
    }

    public Map<CosmeticType, Cosmetic> getEquippedCosmetics() {
        return new HashMap<>(equippedCosmetics);
    }

    public Set<String> getOwnedCosmeticsAsStrings() {
        Set<String> result = new HashSet<>();
        for (Cosmetic cosmetic : ownedCosmetics) {
            result.add(cosmetic.name());
        }
        return result;
    }

    public void setOwnedCosmeticsFromStrings(Set<String> cosmeticNames) {
        ownedCosmetics.clear();
        for (String name : cosmeticNames) {
            try {
                ownedCosmetics.add(Cosmetic.valueOf(name));
            } catch (IllegalArgumentException e) {
            }
        }
    }

    public Map<String, String> getEquippedCosmeticsAsStrings() {
        Map<String, String> result = new HashMap<>();
        for (Map.Entry<CosmeticType, Cosmetic> entry : equippedCosmetics.entrySet()) {
            result.put(entry.getKey().name(), entry.getValue().name());
        }
        return result;
    }

    public void setEquippedCosmeticsFromStrings(Map<String, String> equipped) {
        equippedCosmetics.clear();
        for (Map.Entry<String, String> entry : equipped.entrySet()) {
            try {
                CosmeticType type = CosmeticType.valueOf(entry.getKey());
                Cosmetic cosmetic = Cosmetic.valueOf(entry.getValue());
                equippedCosmetics.put(type, cosmetic);
            } catch (IllegalArgumentException e) {
            }
        }
    }
}
