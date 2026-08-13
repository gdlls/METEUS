package io.github.togar2.pvp.damage;

import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.registry.RegistryKey;

import java.util.HashMap;
import java.util.Map;
import java.util.Set;

public record DamageTypeInfo(boolean damagesHelmet, boolean bypassesArmor, boolean outOfWorld,
                             boolean unblockable, boolean fire, ScaleWithDifficulty scaleWithDifficulty,
                             boolean magic, boolean explosive, boolean fall, boolean thorns, boolean projectile,
                             boolean freeze, boolean bypassesCooldown, boolean noImpact, boolean bypassesShield) {
	private static final DamageTypeInfo DEFAULT = new DamageTypeInfo();

	public DamageTypeInfo() {
		this(
				false, false, false,
				false, false, ScaleWithDifficulty.NEVER,
				false, false, false, false, false, false, false,
				false, false
		);
	}

	public static DamageTypeInfo of(RegistryKey<DamageType> type) {
		DamageTypeInfo info = INFO_MAP.getOrDefault(type, DEFAULT);
		// vanilla 1.21.11 data/minecraft/tags/damage_type/bypasses_shield.json:
		// #bypasses_armor 전체 + cactus/campfire/dry_out/falling_anvil/
		// falling_stalactite/hot_floor/in_fire/lava/lightning_bolt/sweet_berry_bush.
		// falling_block은 목록에 없다 (falling_anvil/falling_stalactite만 방패 우회).
		if (BYPASSES_SHIELD.contains(type)) info = info.bypassesShield(true);
		// vanilla 1.21.11 data/minecraft/tags/damage_type/no_impact.json: {drown}만
		// 피격 애니메이션을 생략한다.
		if (DamageType.DROWN.equals(type)) info = info.noImpact(true);
		return info;
	}

	private static final Set<RegistryKey<DamageType>> NO_KNOCKBACK = Set.of(
			DamageType.EXPLOSION, DamageType.PLAYER_EXPLOSION, DamageType.BAD_RESPAWN_POINT,
			DamageType.IN_FIRE, DamageType.ON_FIRE, DamageType.LAVA, DamageType.HOT_FLOOR,
			DamageType.IN_WALL, DamageType.CRAMMING, DamageType.DROWN, DamageType.STARVE,
			DamageType.CACTUS, DamageType.FALL, DamageType.ENDER_PEARL, DamageType.FLY_INTO_WALL,
			DamageType.OUT_OF_WORLD, DamageType.GENERIC, DamageType.MAGIC,
			DamageType.WITHER, DamageType.DRAGON_BREATH, DamageType.FREEZE,
			DamageType.STALAGMITE, DamageType.OUTSIDE_BORDER, DamageType.GENERIC_KILL,
			DamageType.CAMPFIRE, DamageType.SPEAR, DamageType.SWEET_BERRY_BUSH,
			DamageType.DRY_OUT, DamageType.LIGHTNING_BOLT
	);
	private static final Set<RegistryKey<DamageType>> BYPASSES_INVULNERABILITY = Set.of(
			DamageType.OUT_OF_WORLD, DamageType.GENERIC_KILL
	);
	private static final Set<RegistryKey<DamageType>> BYPASSES_SHIELD = Set.of(
			DamageType.ON_FIRE, DamageType.IN_WALL, DamageType.CRAMMING, DamageType.DROWN,
			DamageType.FLY_INTO_WALL, DamageType.GENERIC, DamageType.WITHER, DamageType.DRAGON_BREATH,
			DamageType.STARVE, DamageType.FALL, DamageType.ENDER_PEARL, DamageType.FREEZE,
			DamageType.STALAGMITE, DamageType.MAGIC, DamageType.INDIRECT_MAGIC, DamageType.OUT_OF_WORLD,
			DamageType.GENERIC_KILL, DamageType.SONIC_BOOM, DamageType.OUTSIDE_BORDER,
			DamageType.CACTUS, DamageType.CAMPFIRE, DamageType.DRY_OUT, DamageType.FALLING_ANVIL,
			DamageType.FALLING_STALACTITE, DamageType.HOT_FLOOR, DamageType.IN_FIRE, DamageType.LAVA,
			DamageType.LIGHTNING_BOLT, DamageType.SWEET_BERRY_BUSH
	);
	private static final Set<RegistryKey<DamageType>> BYPASSES_EFFECTS = Set.of(
			DamageType.STARVE
	);
	private static final Set<RegistryKey<DamageType>> BYPASSES_RESISTANCE = Set.of(
			DamageType.OUT_OF_WORLD, DamageType.GENERIC_KILL
	);
	private static final Set<RegistryKey<DamageType>> BYPASSES_ENCHANTMENTS = Set.of(
			DamageType.SONIC_BOOM
	);

	public static boolean hasNoKnockback(RegistryKey<DamageType> type) {
		return NO_KNOCKBACK.contains(type);
	}

	public static boolean bypassesInvulnerability(RegistryKey<DamageType> type) {
		return BYPASSES_INVULNERABILITY.contains(type);
	}

	public static boolean bypassesEffects(RegistryKey<DamageType> type) {
		return BYPASSES_EFFECTS.contains(type);
	}

	public static boolean bypassesResistance(RegistryKey<DamageType> type) {
		return BYPASSES_RESISTANCE.contains(type);
	}

	public static boolean bypassesEnchantments(RegistryKey<DamageType> type) {
		return BYPASSES_ENCHANTMENTS.contains(type);
	}

	public static final Map<RegistryKey<DamageType>, DamageTypeInfo> INFO_MAP = new HashMap<>() {
		{
			// Fire damage types
			put(DamageType.IN_FIRE, new DamageTypeInfo().fire(true));
			put(DamageType.ON_FIRE, new DamageTypeInfo().bypassesArmor(true).fire(true));
			put(DamageType.LAVA, new DamageTypeInfo().fire(true));
			put(DamageType.HOT_FLOOR, new DamageTypeInfo().fire(true));
			put(DamageType.CAMPFIRE, new DamageTypeInfo().fire(true));
			put(DamageType.FIREBALL, new DamageTypeInfo().projectile(true).fire(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.UNATTRIBUTED_FIREBALL, new DamageTypeInfo().projectile(true).fire(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));

			// Environmental damage types that bypass armor
			put(DamageType.IN_WALL, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.CRAMMING, new DamageTypeInfo().bypassesArmor(true).bypassesCooldown(true));
			put(DamageType.DROWN, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.STARVE, new DamageTypeInfo().bypassesArmor(true).unblockable(true).bypassesCooldown(true));
			// vanilla 1.21.11 (data/minecraft/tags/damage_type/bypasses_armor.json):
			// cactus/sweet_berry_bush/campfire/lightning_bolt/dry_out 는 갑옷을
			// 우회하지 않는다 — 갑옷 포인트가 피해를 줄이고 방어구 내구도가 닳는다.
			put(DamageType.CACTUS, new DamageTypeInfo());
			put(DamageType.LIGHTNING_BOLT, new DamageTypeInfo());
			put(DamageType.DRY_OUT, new DamageTypeInfo());
			put(DamageType.SWEET_BERRY_BUSH, new DamageTypeInfo());
			put(DamageType.FLY_INTO_WALL, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.OUT_OF_WORLD, new DamageTypeInfo().bypassesArmor(true).outOfWorld(true).unblockable(true).bypassesCooldown(true));
			put(DamageType.GENERIC, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.WITHER, new DamageTypeInfo().bypassesArmor(true).bypassesCooldown(true));
			put(DamageType.DRAGON_BREATH, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.FREEZE, new DamageTypeInfo().freeze(true).bypassesArmor(true).bypassesCooldown(true));
			put(DamageType.STALAGMITE, new DamageTypeInfo().bypassesArmor(true).fall(true));
			put(DamageType.OUTSIDE_BORDER, new DamageTypeInfo().bypassesArmor(true));
			put(DamageType.GENERIC_KILL, new DamageTypeInfo().bypassesArmor(true).bypassesCooldown(true));
			put(DamageType.MAGIC, new DamageTypeInfo().bypassesArmor(true).magic(true).bypassesCooldown(true));
			put(DamageType.INDIRECT_MAGIC, new DamageTypeInfo().bypassesArmor(true).magic(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER).bypassesCooldown(true));
			put(DamageType.SONIC_BOOM, new DamageTypeInfo().bypassesArmor(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));

			// Fall damage types
			put(DamageType.FALL, new DamageTypeInfo().bypassesArmor(true).fall(true));
			put(DamageType.ENDER_PEARL, new DamageTypeInfo().bypassesArmor(true).fall(true));
			put(DamageType.FALLING_ANVIL, new DamageTypeInfo().damagesHelmet(true));
			put(DamageType.FALLING_BLOCK, new DamageTypeInfo().damagesHelmet(true));
			put(DamageType.FALLING_STALACTITE, new DamageTypeInfo().damagesHelmet(true));

			// Projectile damage types
			put(DamageType.ARROW, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.TRIDENT, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.MOB_PROJECTILE, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.WITHER_SKULL, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.THROWN, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.WIND_CHARGE, new DamageTypeInfo().projectile(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.STING, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.SPIT, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));

			// Attack damage types
			put(DamageType.MOB_ATTACK, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.MOB_ATTACK_NO_AGGRO, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.PLAYER_ATTACK, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
			put(DamageType.SPEAR, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));

			// Explosion damage types
			put(DamageType.EXPLOSION, new DamageTypeInfo().scale(ScaleWithDifficulty.ALWAYS).explosive(true));
			put(DamageType.PLAYER_EXPLOSION, new DamageTypeInfo().scale(ScaleWithDifficulty.ALWAYS).explosive(true));
			put(DamageType.BAD_RESPAWN_POINT, new DamageTypeInfo().scale(ScaleWithDifficulty.ALWAYS).explosive(true));
			put(DamageType.FIREWORKS, new DamageTypeInfo().scale(ScaleWithDifficulty.ALWAYS).explosive(true));

			// Mace smash
			put(DamageType.MACE_SMASH, new DamageTypeInfo().scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));

			// Special
			put(DamageType.THORNS, new DamageTypeInfo().magic(true).thorns(true).scale(ScaleWithDifficulty.WHEN_CAUSED_BY_LIVING_NON_PLAYER));
		}
	};

	public DamageTypeInfo damagesHelmet(boolean damagesHelmet) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo bypassesArmor(boolean bypassesArmor) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo outOfWorld(boolean outOfWorld) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo unblockable(boolean unblockable) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo fire(boolean fire) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo scale(ScaleWithDifficulty scale) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scale,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo magic(boolean magic) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo explosive(boolean explosive) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo fall(boolean fall) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo thorns(boolean thorns) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo projectile(boolean projectile) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo freeze(boolean freeze) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo bypassesCooldown(boolean bypassesCooldown) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo noImpact(boolean noImpact) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public DamageTypeInfo bypassesShield(boolean bypassesShield) {
		return new DamageTypeInfo(
				damagesHelmet, bypassesArmor, outOfWorld,
				unblockable, fire, scaleWithDifficulty,
				magic, explosive, fall, thorns, projectile,
				freeze, bypassesCooldown, noImpact, bypassesShield
		);
	}

	public enum ScaleWithDifficulty {
		ALWAYS,
		WHEN_CAUSED_BY_LIVING_NON_PLAYER,
		NEVER
	}

	public boolean shouldScaleWithDifficulty(Damage damage) {
		return switch (scaleWithDifficulty) {
			case ALWAYS -> true;
			case WHEN_CAUSED_BY_LIVING_NON_PLAYER -> damage.getAttacker() instanceof LivingEntity living && !(living instanceof Player);
			case NEVER -> false;
		};
	}
}
