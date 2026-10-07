package kr.meteus.pvp;

import org.bukkit.entity.Player;

/**
 * Hunger as on the PvP server (MCTiers rules): kits without food keep a full, frozen hunger bar
 * (no sprint loss, no regeneration from saturation); food kits use vanilla hunger.
 */
final class Food {
    private Food() {
    }

    static void apply(Player player, Kit kit) {
        player.setFoodLevel(20);
        boolean locked = kit == null || !kit.hasFood();
        player.setSaturation(locked ? 0f : 5f);
        if (locked) player.setExhaustion(0f);
    }

    static void lock(Player player) {
        player.setExhaustion(0f);
        if (player.getFoodLevel() != 20) player.setFoodLevel(20);
        if (player.getSaturation() != 0f) player.setSaturation(0f);
    }
}
