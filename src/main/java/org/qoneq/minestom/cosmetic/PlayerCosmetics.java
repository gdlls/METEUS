package org.qoneq.minestom.cosmetic;

import java.util.Collections;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

public class PlayerCosmetics {
    private final Set<Cosmetic> ownedCosmetics = ConcurrentHashMap.newKeySet();
    private final Map<CosmeticType, Cosmetic> equippedCosmetics = new ConcurrentHashMap<>();

    public boolean owns(Cosmetic cosmetic) {
        return ownedCosmetics.contains(cosmetic);
    }

    public void addCosmetic(Cosmetic cosmetic) {
        ownedCosmetics.add(cosmetic);
    }

    public void equip(Cosmetic cosmetic) {
        if (!ownedCosmetics.contains(cosmetic)) {
            return;
        }
        equippedCosmetics.put(cosmetic.getType(), cosmetic);
    }

    public void unequip(CosmeticType type) {
        equippedCosmetics.remove(type);
    }

    public Cosmetic getEquipped(CosmeticType type) {
        // getEquipped는 CosmeticListener.spawnParticle에서 hot path.
        // Lock-free concurrent hash map for max performance.
        return equippedCosmetics.get(type);
    }

    public boolean hasEquipped(CosmeticType type) {
        return equippedCosmetics.containsKey(type);
    }

    private final Set<Cosmetic> unmodifiableOwnedCosmetics = Collections.unmodifiableSet(ownedCosmetics);
    private final Map<CosmeticType, Cosmetic> unmodifiableEquippedCosmetics = Collections.unmodifiableMap(equippedCosmetics);

    public Set<Cosmetic> getOwnedCosmetics() {
        return unmodifiableOwnedCosmetics;
    }

    public Map<CosmeticType, Cosmetic> getEquippedCosmetics() {
        return unmodifiableEquippedCosmetics;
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
