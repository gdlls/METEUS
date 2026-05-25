package org.qoneq.minestom.util;

import io.github.togar2.pvp.feature.food.VanillaExhaustionFeature;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;

public final class FoodPolicy {
    private static final int FULL_FOOD = 20;
    private static final float LOCKED_SATURATION = 0f;
    private static final float FOOD_KIT_SATURATION = 5f;

    private FoodPolicy() {
    }

    public static boolean shouldLock(PVPKit kit) {
        return kit == null || !kit.hasFood();
    }

    public static void applyForKit(Player player, PVPKit kit) {
        player.setFood(FULL_FOOD);
        player.setFoodSaturation(shouldLock(kit) ? LOCKED_SATURATION : FOOD_KIT_SATURATION);
        if (shouldLock(kit)) {
            clearExhaustion(player);
        }
    }

    public static void lock(Player player) {
        clearExhaustion(player);
        if (player.getFood() != FULL_FOOD) {
            player.setFood(FULL_FOOD);
        }
        if (player.getFoodSaturation() != LOCKED_SATURATION) {
            player.setFoodSaturation(LOCKED_SATURATION);
        }
    }

    public static void clearExhaustion(Player player) {
        player.setTag(VanillaExhaustionFeature.EXHAUSTION, 0.0f);
    }
}
