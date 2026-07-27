package io.github.togar2.pvp.utils;

import net.minestom.server.coordinate.Vec;

public final class VanillaCobwebPhysics {
    public static final double HORIZONTAL_MULTIPLIER = 0.25D;
    public static final double VERTICAL_MULTIPLIER = 0.05D;
    public static final double WEAVING_HORIZONTAL_MULTIPLIER = 0.5D;
    public static final double WEAVING_VERTICAL_MULTIPLIER = 0.25D;

    private VanillaCobwebPhysics() {
    }

    public static Vec applyMovementMultiplier(Vec velocity, boolean hasWeaving) {
        double horizontal = hasWeaving ? WEAVING_HORIZONTAL_MULTIPLIER : HORIZONTAL_MULTIPLIER;
        double vertical = hasWeaving ? WEAVING_VERTICAL_MULTIPLIER : VERTICAL_MULTIPLIER;
        return velocity.mul(horizontal, vertical, horizontal);
    }
}
