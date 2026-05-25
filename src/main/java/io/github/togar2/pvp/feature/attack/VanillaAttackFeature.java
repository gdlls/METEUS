package io.github.togar2.pvp.feature.attack;

import io.github.togar2.pvp.enchantment.EntityGroup;
import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.events.FinalAttackEvent;
import io.github.togar2.pvp.events.PrepareAttackEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.cooldown.AttackCooldownFeature;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import io.github.togar2.pvp.feature.food.ExhaustionFeature;
import io.github.togar2.pvp.feature.item.ItemDamageFeature;
import io.github.togar2.pvp.feature.knockback.KnockbackFeature;
import io.github.togar2.pvp.player.CombatPlayer;
import io.github.togar2.pvp.utils.CombatVersion;
import io.github.togar2.pvp.utils.ViewUtil;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;
import net.kyori.adventure.audience.Audience;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.ServerFlag;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.*;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.component.DataComponents;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityAttackEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.network.packet.server.play.EntityAnimationPacket;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.network.packet.server.play.WorldEventPacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.registry.RegistryKey;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.tag.Tag;
import net.minestom.server.worldevent.WorldEvent;
import org.jetbrains.annotations.Nullable;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;

/**
 * Vanilla implementation of {@link AttackFeature}
 * <p>
 * Listens on {@link EntityAttackEvent}
 */
public class VanillaAttackFeature implements AttackFeature, RegistrableFeature {
	public static final DefinedFeature<VanillaAttackFeature> DEFINED = new DefinedFeature<>(
		FeatureType.ATTACK, VanillaAttackFeature::new,
		FeatureType.ATTACK_COOLDOWN, FeatureType.EXHAUSTION, FeatureType.ITEM_DAMAGE,
		FeatureType.ENCHANTMENT, FeatureType.CRITICAL, FeatureType.SWEEPING, FeatureType.KNOCKBACK, FeatureType.VERSION
	);

	private static final float MACE_MIN_SMASH_FALL_DISTANCE = 1.5f;
	private static final double MACE_KNOCKBACK_RANGE = 3.5;
	private static final double MACE_KNOCKBACK_POWER = 0.7;
	private static final double MACE_STRONG_KNOCKBACK_FALL_DISTANCE = 5.0;
	private static final double MACE_SMASH_VERTICAL_RESET = 0.01;
	private static final int MACE_SMASH_WORLD_EVENT_DATA = 750;
	private static final Tag<Float> MACE_SMASH_DAMAGE = Tag.Transient("maceSmashDamage");
	private static final Tag<Float> MACE_SMASH_FALL_DISTANCE = Tag.Transient("maceSmashFallDistance");
	private static final Tag<Boolean> MACE_SMASH_ATTACK = Tag.Transient("maceSmashAttack");

	private final FeatureConfiguration configuration;

	private AttackCooldownFeature cooldownFeature;
	private ExhaustionFeature exhaustionFeature;
	private ItemDamageFeature itemDamageFeature;
	private EnchantmentFeature enchantmentFeature;

	private CriticalFeature criticalFeature;
	private SweepingFeature sweepingFeature;
	private KnockbackFeature knockbackFeature;

	private CombatVersion version;

	public VanillaAttackFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}

	@Override
	public void initDependencies() {
		this.cooldownFeature = configuration.get(FeatureType.ATTACK_COOLDOWN);
		this.exhaustionFeature = configuration.get(FeatureType.EXHAUSTION);
		this.itemDamageFeature = configuration.get(FeatureType.ITEM_DAMAGE);
		this.enchantmentFeature = configuration.get(FeatureType.ENCHANTMENT);
		this.criticalFeature = configuration.get(FeatureType.CRITICAL);
		this.sweepingFeature = configuration.get(FeatureType.SWEEPING);
		this.knockbackFeature = configuration.get(FeatureType.KNOCKBACK);
		this.version = configuration.get(FeatureType.VERSION);
	}

	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EntityAttackEvent.class, event -> {
			if (event.getEntity() instanceof Player player && player.getGameMode() != GameMode.SPECTATOR && !player.isDead()) {
				Entity target = event.getTarget();
				if (isAttackInRange(player, target))
					performAttack(player, target);
			}
		});
	}

	@Override
	public boolean performAttack(LivingEntity attacker, Entity target) {
		PrepareAttackEvent prepareAttackEvent = new PrepareAttackEvent(attacker, target);
		EventDispatcher.call(prepareAttackEvent);
		if (prepareAttackEvent.isCancelled()) {
			clearMaceSmash(attacker);
			return false;
		}
		AttackValues.Final attack = prepareAttack(attacker, target);
		if (attack == null) {
			clearMaceSmash(attacker);
			return false; // Event cancelled
		}

		float originalHealth = 0;
		boolean damageSucceeded = false;
		CombatPlayer batchedTarget = target instanceof CombatPlayer custom ? custom : null;
		if (batchedTarget != null) {
			batchedTarget.beginVelocityBatch();
		}
		if (target instanceof LivingEntity livingTarget) {
			try {
				originalHealth = livingTarget.getHealth();
				damageSucceeded = livingTarget.damage(new Damage(
					createAttackDamageType(attacker),
					attacker, attacker,
					null, attack.damage()
				));
			} finally {
				if (!damageSucceeded && batchedTarget != null) {
					batchedTarget.endVelocityBatch();
					batchedTarget = null;
				}
			}
		}

		if (!damageSucceeded) {
			clearMaceSmash(attacker);
			// No damage sound
			if (attack.sounds() && attack.playSoundsOnFail()) {
				ViewUtil.viewersAndSelf(attacker).playSound(Sound.sound(
					SoundEvent.ENTITY_PLAYER_ATTACK_NODAMAGE, Sound.Source.PLAYER,
					1.0f, 1.0f
				), attacker);
			}
			return false;
		}

		// Target is always living now, because the damage would not have succeeded if it wasn't
		LivingEntity living = (LivingEntity) target;
		Collection<LivingEntity> affectedEntities = new ArrayList<>();
		affectedEntities.add(living);

		// Knockback and sweeping
		try {
			var piercingWeapon = attacker.getItemInMainHand().get(DataComponents.PIERCING_WEAPON);
			if (piercingWeapon == null || piercingWeapon.dealsKnockback()) {
				knockbackFeature.applyAttackKnockback(attacker, living, attack.knockback());
			}
			if (piercingWeapon != null) {
				affectedEntities.addAll(applyPiercingAttack(attacker, living, attack, piercingWeapon.dealsKnockback()));
			}
			if (attack.sweeping()) {
				affectedEntities.addAll(sweepingFeature.applySweeping(attacker, living, attack.damage()));
			}
		} finally {
			if (batchedTarget != null) {
				batchedTarget.endVelocityBatch();
			}
		}

		// Send immediate velocity updates for all affected entities (including sweeping victims)
		for (LivingEntity affectedEntity : affectedEntities) {
			if (affectedEntity instanceof CombatPlayer affectedPlayer)
				affectedPlayer.sendImmediateVelocityUpdate();
		}

		if (attacker instanceof Player player && attacker.hasTag(MACE_SMASH_ATTACK)) {
			applyMacePostHitEffects(player, living);
		} else {
			clearMaceSmash(attacker);
		}

		// Play attack sounds
		if (attack.sounds()) {
			Audience audience = attacker.getViewersAsAudience();
			if (attacker instanceof Player player)
				audience = Audience.audience(audience, player);

			if (attack.sprint()) audience.playSound(Sound.sound(
				SoundEvent.ENTITY_PLAYER_ATTACK_KNOCKBACK, Sound.Source.PLAYER,
				1.0f, 1.0f
			), attacker);

			if (attack.sweeping()) audience.playSound(Sound.sound(
				SoundEvent.ENTITY_PLAYER_ATTACK_SWEEP, Sound.Source.PLAYER,
				1.0f, 1.0f
			), attacker);

			if (attack.critical()) audience.playSound(Sound.sound(
				SoundEvent.ENTITY_PLAYER_ATTACK_CRIT, Sound.Source.PLAYER,
				1.0f, 1.0f
			), attacker);

			if (!attack.critical() && !attack.sweeping()) audience.playSound(Sound.sound(
				attack.strong() ?
					SoundEvent.ENTITY_PLAYER_ATTACK_STRONG :
					SoundEvent.ENTITY_PLAYER_ATTACK_WEAK,
				Sound.Source.PLAYER, 1.0f, 1.0f
			), attacker);
		}

		// Play attack effects
		if (attack.critical()) attacker.sendPacketToViewersAndSelf(new EntityAnimationPacket(
			target.getEntityId(),
			EntityAnimationPacket.Animation.CRITICAL_EFFECT
		));
		if (attack.magical()) attacker.sendPacketToViewersAndSelf(new EntityAnimationPacket(
			target.getEntityId(),
			EntityAnimationPacket.Animation.MAGICAL_CRITICAL_EFFECT
		));

		for (LivingEntity affectedEntity : affectedEntities) {
			// Thorns
			enchantmentFeature.onUserDamaged(affectedEntity, attacker);
			enchantmentFeature.onTargetDamaged(attacker, affectedEntity);

			if (attack.fireAspect() > 0) {
				for (LivingEntity entity : affectedEntities) {
					entity.setFireTicks(attack.fireAspect() * 4 * ServerFlag.SERVER_TICKS_PER_SECOND);
				}
			}
		}

		// Damage item
		int damagePerAttack = getWeaponDamagePerAttack(attacker.getItemInMainHand());
		if (damagePerAttack > 0) itemDamageFeature.damageEquipment(attacker, EquipmentSlot.MAIN_HAND, damagePerAttack);

		// Damage indicator particles
		float damageDone = originalHealth - living.getHealth();
		if (damageDone > 2) {
			int particleCount = (int) (damageDone * 0.5);
			Pos targetPosition = target.getPosition();
			target.sendPacketToViewersAndSelf(new ParticlePacket(
				Particle.DAMAGE_INDICATOR, false, false,
				targetPosition.x(), targetPosition.y() + target.getBoundingBox().height() * 0.5, targetPosition.z(),
				0.1f, 0, 0.1f,
				0.2F, particleCount
			));
		}

		if (attacker instanceof Player player)
			exhaustionFeature.addAttackExhaustion(player);

		return true;
	}

	protected @Nullable AttackValues.Final prepareAttack(LivingEntity attacker, Entity target) {
		clearMaceSmash(attacker);

		float damage = (float) attacker.getAttributeValue(Attribute.ATTACK_DAMAGE);
		float magicalDamage = enchantmentFeature.getAttackDamage(
			attacker.getItemInMainHand(),
			target instanceof LivingEntity living ? EntityGroup.ofEntity(living) : EntityGroup.DEFAULT
		);

		ItemStack mainHand = attacker.getItemInMainHand();
		double cooldownProgress = 1;
		if (attacker instanceof Player player) {
			cooldownProgress = cooldownFeature.getAttackCooldownProgress(player);
			Float minimumAttackCharge = mainHand.get(DataComponents.MINIMUM_ATTACK_CHARGE);
			if (minimumAttackCharge != null && cooldownProgress < minimumAttackCharge) {
				return null;
			}
			cooldownFeature.resetCooldownProgress(player);
		}

		// Mace smash attack - apply fall damage bonus when attacking mid-air with mace
		Material material = mainHand.material();
		boolean holdingMace = isMace(material);
		if (holdingMace && damage < 5.0f) {
			damage = 5.0f;
		}
		if (holdingMace && !attacker.isOnGround() && !attacker.isFlyingWithElytra()) {
			// Calculate fall distance since last on ground
			if (attacker instanceof Player player) {
				Double fallDistanceTag = player.getTag(VanillaFallFeature.FALL_DISTANCE);
				float fallDistance = fallDistanceTag != null ? fallDistanceTag.floatValue() : 0.0f;
				if (fallDistance > MACE_MIN_SMASH_FALL_DISTANCE) {
					float smashDamage = calculateMaceSmashDamage(fallDistance);
					int densityLevel = getEnchantmentLevel(mainHand, Enchantment.DENSITY);
					smashDamage += fallDistance * (0.5f * densityLevel);

					attacker.setTag(MACE_SMASH_DAMAGE, smashDamage);
					attacker.setTag(MACE_SMASH_FALL_DISTANCE, fallDistance);
					attacker.setTag(MACE_SMASH_ATTACK, true);
				}
			}
		}

		// Apply cooldownProgress to damage
		damage *= (float) (0.2 + cooldownProgress * cooldownProgress * 0.8);
		magicalDamage *= (float) cooldownProgress;
		boolean maceSmash = attacker.hasTag(MACE_SMASH_ATTACK);
		if (maceSmash) {
			damage += attacker.getTag(MACE_SMASH_DAMAGE);
		}

		// Calculate attacks
		// Vanilla sprint-knockback requires 84.8% (0.848) cooldown charge
		boolean strongAttack = cooldownProgress > 0.848;
		boolean sprintAttack = attacker.isSprinting() && strongAttack;
		int knockback = enchantmentFeature.getKnockback(attacker);
		int fireAspect = enchantmentFeature.getFireAspect(attacker);

		// Use features to determine critical and sweeping
		AttackValues.PreCritical preCritical = new AttackValues.PreCritical(
			damage, magicalDamage, cooldownProgress,
			strongAttack, sprintAttack, knockback, fireAspect
		);
		AttackValues.PreSweeping preSweeping = preCritical.withCritical(!maceSmash && criticalFeature.shouldCrit(attacker, preCritical));
		AttackValues.PreSounds preSounds = preSweeping.withSweeping(!maceSmash && sweepingFeature.shouldSweep(attacker, preSweeping));

		boolean critical = preSounds.critical();
		boolean sweeping = preSounds.sweeping();

		boolean sounds = version.modern();

		// Call event which can modify attack values
		FinalAttackEvent finalAttackEvent = new FinalAttackEvent(
			attacker, target, sprintAttack, critical, sweeping, damage,
			magicalDamage, sounds, sounds
		);
		EventDispatcher.call(finalAttackEvent);
		if (finalAttackEvent.isCancelled()) {
			clearMaceSmash(attacker);
			return null;
		}

		sprintAttack = finalAttackEvent.isSprint();
		critical = finalAttackEvent.isCritical();
		sweeping = finalAttackEvent.isSweeping();
		damage = finalAttackEvent.getBaseDamage();
		magicalDamage = finalAttackEvent.getEnchantsExtraDamage();

		if (critical) damage = criticalFeature.applyToDamage(damage);
		damage += magicalDamage;
		
		if (sprintAttack) knockback++;

		return new AttackValues.Final(
			damage, strongAttack, sprintAttack, knockback, critical,
			magicalDamage > 0, fireAspect, sweeping,
			finalAttackEvent.hasAttackSounds(),
			finalAttackEvent.playSoundsOnFail()
		);
	}

	private Collection<LivingEntity> applyPiercingAttack(LivingEntity attacker, LivingEntity primaryTarget,
	                                                     AttackValues.Final attack, boolean dealsKnockback) {
		if (attacker.getInstance() == null) return List.of();

		ItemStack weapon = attacker.getItemInMainHand();
		AttackReach reach = getAttackReach(attacker, weapon);
		Vec origin = attacker.getPosition().add(0, attacker.getEyeHeight(), 0).asVec();
		Vec direction = attacker.getPosition().direction();
		if (direction.lengthSquared() <= 1.0E-7) return List.of();
		direction = direction.normalize();

		List<LivingEntity> pierced = new ArrayList<>();
		for (Entity entity : attacker.getInstance().getNearbyEntities(attacker.getPosition(), reach.maxReach() + 2.0)) {
			if (entity == attacker || entity == primaryTarget || !(entity instanceof LivingEntity living)) continue;
			if (entity.getEntityType() == EntityType.ARMOR_STAND) continue;
			if (!rayIntersectsExpandedBox(origin, direction, living, reach)) continue;

			boolean damaged = living.damage(new Damage(
					createAttackDamageType(attacker),
					attacker, attacker,
					null, attack.damage()
			));
			if (!damaged) continue;

			if (dealsKnockback) {
				knockbackFeature.applyAttackKnockback(attacker, living, attack.knockback());
			}
			pierced.add(living);
		}
		return pierced;
	}

	private static float calculateMaceSmashDamage(float fallDistance) {
		if (fallDistance <= 3.0f) {
			return 4.0f * fallDistance;
		}
		if (fallDistance <= 8.0f) {
			return 12.0f + 2.0f * (fallDistance - 3.0f);
		}
		return 22.0f + fallDistance - 8.0f;
	}

	private static void applyMacePostHitEffects(Player attacker, LivingEntity target) {
		Float fallDistanceTag = attacker.getTag(MACE_SMASH_FALL_DISTANCE);
		float fallDistance = fallDistanceTag != null ? fallDistanceTag : 0.0f;
		try {
			if (attacker.getInstance() == null) return;

			Pos targetPos = target.getPosition();
			attacker.setVelocity(attacker.getVelocity().withY(MACE_SMASH_VERTICAL_RESET * ServerFlag.SERVER_TICKS_PER_SECOND));
			if (attacker instanceof CombatPlayer combatPlayer) {
				combatPlayer.sendImmediateVelocityUpdate();
			}

			attacker.sendPacketToViewersAndSelf(new WorldEventPacket(
					WorldEvent.PARTICLES_SMASH_ATTACK.id(),
					targetPos,
					MACE_SMASH_WORLD_EVENT_DATA,
					false
			));

			Collection<Entity> nearby = attacker.getInstance().getNearbyEntities(targetPos, MACE_KNOCKBACK_RANGE);
			for (Entity entity : nearby) {
				if (entity == attacker || entity == target || !(entity instanceof LivingEntity living)) continue;

				Vec offset = living.getPosition().asVec().sub(targetPos.asVec());
				double distance = offset.length();
				if (distance <= 0.0 || distance > MACE_KNOCKBACK_RANGE) continue;

				double resistance = Math.clamp(living.getAttributeValue(Attribute.KNOCKBACK_RESISTANCE), 0.0, 1.0);
				double strength = (MACE_KNOCKBACK_RANGE - distance) * MACE_KNOCKBACK_POWER;
				if (fallDistance > MACE_STRONG_KNOCKBACK_FALL_DISTANCE) {
					strength *= 2.0;
				}
				strength *= 1.0 - resistance;
				if (strength <= 0.0) continue;

				Vec horizontal = new Vec(offset.x(), 0, offset.z());
				if (horizontal.lengthSquared() <= 1.0E-7) continue;
				Vec direction = horizontal.normalize();
				Vec velocity = new Vec(
					direction.x() * strength,
					MACE_KNOCKBACK_POWER,
					direction.z() * strength
				).mul(ServerFlag.SERVER_TICKS_PER_SECOND);

				living.setVelocity(living.getVelocity().add(velocity));
				if (living instanceof CombatPlayer combatPlayer) {
					combatPlayer.sendImmediateVelocityUpdate();
				}
			}

			int windBurstLevel = getEnchantmentLevel(attacker.getItemInMainHand(), Enchantment.WIND_BURST);
			if (windBurstLevel > 0) {
				double launchVelocity = getWindBurstVelocity(windBurstLevel) * ServerFlag.SERVER_TICKS_PER_SECOND;
				attacker.setVelocity(attacker.getVelocity().withY(launchVelocity));
				if (attacker instanceof CombatPlayer combatPlayer) {
					combatPlayer.sendImmediateVelocityUpdate();
				}

				attacker.getInstance().playSound(Sound.sound(SoundEvent.ENTITY_WIND_CHARGE_WIND_BURST, Sound.Source.PLAYER, 1.0f, 1.2f), targetPos);
				attacker.sendPacketToViewersAndSelf(new ParticlePacket(
					Particle.GUST, false, false,
					(float) targetPos.x(), (float) targetPos.y(), (float) targetPos.z(),
					0.5f, 0.5f, 0.5f, 0.1f, 10
				));
			}

			attacker.setTag(VanillaFallFeature.FALL_DISTANCE, 0.0);
		} finally {
			clearMaceSmash(attacker);
		}
	}

	private static double getWindBurstVelocity(int level) {
		return switch (Math.clamp(level, 1, 3)) {
			case 1 -> 1.099;
			case 2 -> 1.627;
			default -> 2.057;
		};
	}

	private static int getEnchantmentLevel(ItemStack stack, RegistryKey<Enchantment> enchantment) {
		var enchantments = stack.get(DataComponents.ENCHANTMENTS);
		return enchantments == null ? 0 : enchantments.level(enchantment);
	}

	private static boolean isMace(Material material) {
		return material != null && (material == Material.MACE || material.name().equalsIgnoreCase("MACE"));
	}

	private static RegistryKey<DamageType> createAttackDamageType(LivingEntity attacker) {
		RegistryKey<DamageType> componentType = attacker.getItemInMainHand().get(DataComponents.DAMAGE_TYPE);
		if (componentType != null) return componentType;
		return attacker instanceof Player ? DamageType.PLAYER_ATTACK : DamageType.MOB_ATTACK;
	}

	private static int getWeaponDamagePerAttack(ItemStack stack) {
		var weapon = stack.get(DataComponents.WEAPON);
		if (weapon != null) return weapon.itemDamagePerAttack();

		Tool tool = Tool.fromMaterial(stack.material());
		if (tool == null) return 0;
		return (tool.isSword() || tool == Tool.TRIDENT || tool == Tool.MACE) ? 1 : 2;
	}

	private static boolean isAttackInRange(Player player, Entity target) {
		AttackReach reach = getAttackReach(player, player.getItemInMainHand());
		// 공격 씹힘(Hit dropping) 현상 방지를 위해 여유 공간(margin)과 최대 거리를 넉넉하게 보정합니다.
		// 서버와 클라이언트 간의 위치 동기화 지연(핑)을 고려해 최대 거리에 1.5 블록의 여유를 둡니다.
		double lenientMargin = reach.hitboxMargin() + 0.5;
		double distanceSquared = distanceSquaredToExpandedHitbox(player, target, lenientMargin);
		double lenientMaxReach = reach.maxReach() + 1.5;
		return distanceSquared >= reach.minReach() * reach.minReach() && distanceSquared <= lenientMaxReach * lenientMaxReach;
	}

	private static AttackReach getAttackReach(LivingEntity attacker, ItemStack weapon) {
		var attackRange = weapon.get(DataComponents.ATTACK_RANGE);
		double minReach = 0.0;
		double maxReach = attacker instanceof Player player && player.getGameMode() == GameMode.CREATIVE
				? 5.0
				: attacker.getAttributeValue(Attribute.ENTITY_INTERACTION_RANGE);
		double hitboxMargin = 0.3;

		if (attackRange != null) {
			minReach = attackRange.effectiveMinReach(attacker);
			maxReach = attackRange.effectiveMaxReach(attacker);
			hitboxMargin = attackRange.hitboxMargin();
		}
		return new AttackReach(minReach, maxReach, hitboxMargin);
	}

	private static double distanceSquaredToExpandedHitbox(Player player, Entity target, double margin) {
		Vec eye = player.getPosition().add(0, player.getEyeHeight(), 0).asVec();
		Pos targetPos = target.getPosition();
		var box = target.getBoundingBox();

		double minX = targetPos.x() + box.minX() - margin;
		double maxX = targetPos.x() + box.maxX() + margin;
		double minY = targetPos.y() + box.minY() - margin;
		double maxY = targetPos.y() + box.maxY() + margin;
		double minZ = targetPos.z() + box.minZ() - margin;
		double maxZ = targetPos.z() + box.maxZ() + margin;

		double closestX = Math.clamp(eye.x(), minX, maxX);
		double closestY = Math.clamp(eye.y(), minY, maxY);
		double closestZ = Math.clamp(eye.z(), minZ, maxZ);
		double dx = eye.x() - closestX;
		double dy = eye.y() - closestY;
		double dz = eye.z() - closestZ;
		return dx * dx + dy * dy + dz * dz;
	}

	private static boolean rayIntersectsExpandedBox(Vec origin, Vec direction, Entity target, AttackReach reach) {
		Pos pos = target.getPosition();
		BoundingBox box = target.getBoundingBox();
		double margin = reach.hitboxMargin();

		double minX = pos.x() + box.minX() - margin;
		double maxX = pos.x() + box.maxX() + margin;
		double minY = pos.y() + box.minY() - margin;
		double maxY = pos.y() + box.maxY() + margin;
		double minZ = pos.z() + box.minZ() - margin;
		double maxZ = pos.z() + box.maxZ() + margin;

		double tMin = reach.minReach();
		double tMax = reach.maxReach();
		double[] result = clipRay(origin.x(), direction.x(), minX, maxX, tMin, tMax);
		if (result == null) return false;
		result = clipRay(origin.y(), direction.y(), minY, maxY, result[0], result[1]);
		if (result == null) return false;
		result = clipRay(origin.z(), direction.z(), minZ, maxZ, result[0], result[1]);
		return result != null && result[1] >= reach.minReach() && result[0] <= reach.maxReach();
	}

	private static double[] clipRay(double origin, double direction, double min, double max, double tMin, double tMax) {
		if (Math.abs(direction) < 1.0E-7) {
			return origin >= min && origin <= max ? new double[]{tMin, tMax} : null;
		}

		double inv = 1.0 / direction;
		double t1 = (min - origin) * inv;
		double t2 = (max - origin) * inv;
		if (t1 > t2) {
			double tmp = t1;
			t1 = t2;
			t2 = tmp;
		}
		tMin = Math.max(tMin, t1);
		tMax = Math.min(tMax, t2);
		return tMax >= tMin ? new double[]{tMin, tMax} : null;
	}

	private record AttackReach(double minReach, double maxReach, double hitboxMargin) {}

	private static void clearMaceSmash(LivingEntity entity) {
		entity.removeTag(MACE_SMASH_DAMAGE);
		entity.removeTag(MACE_SMASH_FALL_DISTANCE);
		entity.removeTag(MACE_SMASH_ATTACK);
	}
}
