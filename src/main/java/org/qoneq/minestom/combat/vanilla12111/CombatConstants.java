package org.qoneq.minestom.combat.vanilla12111;

import net.minestom.server.tag.Tag;
import java.util.UUID;

public class CombatConstants {
    public static final Tag<Long> ATTACK_STRENGTH_TICKER = Tag.Long("attack_strength_ticker");
    public static final Tag<Long> INVULNERABLE_TICKS = Tag.Long("invulnerable_ticks");
    public static final Tag<Boolean> VANILLA_INVULNERABILITY = Tag.Boolean("vanilla_invulnerability");
    public static final Tag<Double> ABSORPTION = Tag.Double("vanilla_absorption");
    public static final Tag<UUID> LAST_HURT_MOB = Tag.UUID("last_hurt_mob");
    public static final Tag<Long> LAST_HURT_PLAYER_MS = Tag.Long("last_hurt_player_ms");

    public static final float BASE_KNOCKBACK_STRENGTH = 0.4F;
    public static final double MAX_KNOCKBACK_RESISTANCE = 1.0D;
    public static final float MACE_SMASH_HEAVY_FALL = 5.0F;
    public static final double MACE_KNOCKBACK_RADIUS = 3.5D;
    public static final double MACE_KNOCKBACK_POWER = 0.7D;
    public static final int MACE_SMASH_LEVEL_EVENT = 2013;

    public static final double WIND_BURST_RADIUS = 3.5D;

    public static final float BANE_SLOWNESS_BASE_SECONDS = 1.5F;
    public static final float BANE_SLOWNESS_PER_LEVEL_SECONDS = 0.5F;
    public static final int BANE_SLOWNESS_AMPLIFIER = 3;

    public static final double LUNGE_FOOD_THRESHOLD = 6.0D;
    public static final double LUNGE_IMPULSE_PER_LEVEL = 0.458D;
    public static final float LUNGE_EXHAUSTION_PER_LEVEL = 4.0F;
}
