package io.github.togar2.pvp.utils;

import java.util.function.BiPredicate;

import net.minestom.server.entity.Entity;
import org.jetbrains.annotations.Nullable;

/**
 * Server-installable predicate deciding whether {@code source} may affect
 * {@code target} with combat effects: projectile collisions, splash potions,
 * explosion damage/knockback, sweeping, and smash/wind-burst AoE.
 *
 * <p>When no filter is installed (the default, and the state under unit tests)
 * everything is allowed, which matches vanilla behavior. The server installs a
 * filter at boot to fully isolate concurrent fights that share one instance:
 * entities that may not affect each other are excluded from candidate
 * selection, so projectiles pass through them instead of colliding.
 */
public final class CombatTargetFilter {
	private static volatile BiPredicate<Entity, Entity> filter;

	private CombatTargetFilter() {
	}

	public static void setFilter(@Nullable BiPredicate<Entity, Entity> newFilter) {
		filter = newFilter;
	}

	/** Whether a server filter is installed (isolation mode active). */
	public static boolean isActive() {
		return filter != null;
	}

	/**
	 * @param source the entity causing the effect (shooter, attacker, explosion causer)
	 * @param target the entity about to be affected
	 * @return whether the effect may apply; vacuously true when either side is
	 *         null or no filter is installed
	 */
	public static boolean canAffect(@Nullable Entity source, @Nullable Entity target) {
		BiPredicate<Entity, Entity> f = filter;
		return f == null || source == null || target == null || f.test(source, target);
	}
}
