package com.andrei1058.bedwars.meteus;

import java.util.Locale;
import java.util.Map;
import org.bukkit.NamespacedKey;
import org.bukkit.Registry;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.potion.PotionEffectType;

/**
 * METEUS: BedWars resolves enchantments and potion effects by name; its defaults and older configs use
 * the 1.8 (Bukkit enum) names, which 1.21.11 no longer knows. This maps them to registry keys and
 * also accepts the modern names.
 */
public final class Legacy {
    private static final Map<String, String> ENCHANTMENTS = Map.ofEntries(
        Map.entry("DAMAGE_ALL", "sharpness"), Map.entry("DAMAGE_UNDEAD", "smite"), Map.entry("DAMAGE_ARTHROPODS", "bane_of_arthropods"),
        Map.entry("ARROW_DAMAGE", "power"), Map.entry("ARROW_KNOCKBACK", "punch"), Map.entry("ARROW_INFINITE", "infinity"),
        Map.entry("ARROW_FIRE", "flame"), Map.entry("DIG_SPEED", "efficiency"), Map.entry("DURABILITY", "unbreaking"),
        Map.entry("PROTECTION_ENVIRONMENTAL", "protection"), Map.entry("PROTECTION_FALL", "feather_falling"),
        Map.entry("PROTECTION_FIRE", "fire_protection"), Map.entry("PROTECTION_EXPLOSIONS", "blast_protection"),
        Map.entry("PROTECTION_PROJECTILE", "projectile_protection"), Map.entry("LOOT_BONUS_MOBS", "looting"),
        Map.entry("LOOT_BONUS_BLOCKS", "fortune"), Map.entry("WATER_WORKER", "aqua_affinity"), Map.entry("OXYGEN", "respiration"),
        Map.entry("LUCK", "luck_of_the_sea"), Map.entry("SWEEPING_EDGE", "sweeping_edge"));
    private static final Map<String, String> EFFECTS = Map.ofEntries(
        Map.entry("FAST_DIGGING", "haste"), Map.entry("SLOW", "slowness"), Map.entry("SLOW_DIGGING", "mining_fatigue"),
        Map.entry("INCREASE_DAMAGE", "strength"), Map.entry("DAMAGE_RESISTANCE", "resistance"), Map.entry("JUMP", "jump_boost"),
        Map.entry("HEAL", "instant_health"), Map.entry("HARM", "instant_damage"), Map.entry("CONFUSION", "nausea"));

    private Legacy() {
    }

    public static Enchantment enchantment(String name) {
        if (name == null) return null;
        String key = ENCHANTMENTS.getOrDefault(name.toUpperCase(Locale.ROOT), name.toLowerCase(Locale.ROOT));
        return Registry.ENCHANTMENT.get(NamespacedKey.minecraft(key));
    }

    public static PotionEffectType effect(String name) {
        if (name == null) return null;
        String key = EFFECTS.getOrDefault(name.toUpperCase(Locale.ROOT), name.toLowerCase(Locale.ROOT));
        return Registry.EFFECT.get(NamespacedKey.minecraft(key));
    }
}
