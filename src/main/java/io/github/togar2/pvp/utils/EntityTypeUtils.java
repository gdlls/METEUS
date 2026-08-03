package io.github.togar2.pvp.utils;

import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;

/**
 * Helper predicates for distinguishing "vanilla LivingEntity equivalent"
 * from entities that the MinestomPvP adapter extends from
 * {@link LivingEntity} only to reuse the Minestom damage dispatch and
 * attribute hooks.
 *
 * <p>Concrete case: our {@code CrystalEntity} extends
 * {@code LivingEntity} so it can use the Minestom damage pipeline, but in
 * 1.21.11 vanilla {@code EndCrystalEntity} is a plain {@code Entity} and
 * therefore does not receive any LivingEntity-only behaviour
 * (critical hit, sweeping-edge secondary target, postHit
 * (sharpness / fire_aspect / smite / breech / density / wind_burst)
 * application, fall damage, mace smash, splash-potion effect, wind-charge
 * knockback, totem of undying, attribute modifiers, etc.).
 * Code paths that read the cached {@code LivingEntity}-only state of an
 * <em>attacker</em> must therefore skip the crystal. Defensive calls
 * (where the crystal is the <em>target</em> of an attack) keep the
 * {@code instanceof LivingEntity} check so the override
 * {@code CrystalEntity.damage(Damage)} runs and triggers the explosion
 * exactly like vanilla 1.21.11.
 */
public final class EntityTypeUtils {
    private EntityTypeUtils() {}

    /**
     * True iff {@code entity} should be treated as a vanilla-equivalent
     * LivingEntity for attacker-side effects (postHit, attributes, sweeping,
     * potion, etc.). Specifically excludes {@link EntityType#END_CRYSTAL}.
     */
    public static boolean isVanillaLivingAttacker(Entity entity) {
        if (!(entity instanceof LivingEntity)) return false;
        return entity.getEntityType() != EntityType.END_CRYSTAL;
    }
}
