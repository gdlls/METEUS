package io.github.togar2.pvp.entity;

import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;

import java.util.HashSet;
import java.util.Set;

/**
 * 1.21.11 vanilla {@code net.minecraft.tags.EntityTypeTags} — for our engine we maintain a
 * minimal subset that affects the per-tick combat pipeline. Tags mirror the Mojang mappings
 * decompile so checks stay 1:1 with vanilla. Mutating these sets is supported only via the
 * registration helpers; they live in the engine so that gameplay code never has to inline an
 * instance-of check that vanilla represents with a tag membership test.
 */
public final class EntityTypeTags {
	private EntityTypeTags() {
	}

	/**
	 * vanilla {@code net.minecraft.tags.EntityTypeTags#REDIRECTABLE_PROJECTILE}: set of entity
	 * types whose attack can be deflected by {@code Player.attack()}'s {@code AIM_DEFLECT} path
	 * (1.21.11 — currently WIND_CHARGE). Membership is what gates
	 * {@link io.github.togar2.pvp.feature.attack.VanillaAttackFeature#tryDeflectProjectile} so
	 * future redirectable projectiles join without code changes to the attack pipeline.
	 */
	private static final Set<EntityType> REDIRECTABLE_PROJECTILE = new HashSet<>();

	/**
	 * vanilla {@code net.minecraft.tags.EntityTypeTags#SENSITIVE_TO_IMPALING} — currently unused
	 * by our engine (no impaling path), kept here so the import surface is complete.
	 */
	private static final Set<EntityType> SENSITIVE_TO_IMPALING = new HashSet<>();

	/**
	 * vanilla {@code net.minecraft.tags.EntityTypeTags#FALL_DAMAGE_IMMUNE} — set of entity types
	 * that bypass fall damage (currently includes players in spectator / creative and the
	 * enderdragon part of the dragon). We treat it the same way {@code LivingEntity.isFallFlying}
	 * does for fall damage application.
	 */
	private static final Set<EntityType> FALL_DAMAGE_IMMUNE = new HashSet<>();

	/**
	 * Register an entity type into the engine's redirectable-projectile set. Intended to be
	 * called from projectile constructors (and tests) so the runtime set tracks vanilla's
	 * tag definitions as they evolve.
	 */
	public static void registerRedirectableProjectile(EntityType type) {
		REDIRECTABLE_PROJECTILE.add(type);
	}

	public static boolean isRedirectableProjectile(Entity entity) {
		if (entity == null) return false;
		// Tag membership alone is the gate (vanilla EntityTypeTags#REDIRECTABLE_PROJECTILE). The
		// previous `instanceof Minestom-EntityProjectile` was wrong because our wind charge extends
		// CustomEntityProjectile (not Minestom's EntityProjectile), so the type check always
		// short-circuited to false and tryDeflectProjectile never fired. Tag check is enough; the
		// callers (VanillaAttackFeature.tryDeflectProjectile) also do their own instance-of against
		// WindChargeProjectile for the actual deflection.
		return REDIRECTABLE_PROJECTILE.contains(entity.getEntityType());
	}

	public static void registerImpalingSensitive(EntityType type) {
		SENSITIVE_TO_IMPALING.add(type);
	}

	public static boolean isImpalingSensitive(Entity entity) {
		return entity != null && SENSITIVE_TO_IMPALING.contains(entity.getEntityType());
	}

	public static void registerFallDamageImmune(EntityType type) {
		FALL_DAMAGE_IMMUNE.add(type);
	}

	public static boolean isFallDamageImmune(Entity entity) {
		return entity != null && FALL_DAMAGE_IMMUNE.contains(entity.getEntityType());
	}
}
