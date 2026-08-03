package io.github.togar2.pvp.feature.attack;

import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import io.github.togar2.pvp.feature.knockback.KnockbackFeature;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerTickEndEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;

import io.github.togar2.pvp.feature.RegistrableFeature;

/**
 * Vanilla implementation of {@link SweepingFeature}
 */
public class VanillaSweepingFeature implements SweepingFeature, RegistrableFeature {
	public void init(net.minestom.server.event.EventNode<net.minestom.server.event.trait.EntityInstanceEvent> node) {
		node.addListener(PlayerMoveEvent.class, event -> {
			Pos current = event.getPlayer().getPosition();
			Pos next = event.getNewPosition();
			io.github.togar2.pvp.utils.KnownMovement.record(event.getPlayer(), new net.minestom.server.coordinate.Vec(
					next.x() - current.x(), next.y() - current.y(), next.z() - current.z()));
		});
		node.addListener(PlayerTickEndEvent.class,
				event -> io.github.togar2.pvp.utils.KnownMovement.clientTickEnded(event.getPlayer()));
	}
	public static final double SWEEP_MOVEMENT_FACTOR = 1.0;
	public static final double SWEEP_TARGET_EXPAND_XZ = 1.0;
	public static final double SWEEP_TARGET_EXPAND_Y = 0.25;
	public static float calculateSweepingDamage(float baseDamage, int level) {
		float sweepingMultiplier = 0;
		if (level > 0) sweepingMultiplier = 1.0f - (1.0f / (float) (level + 1));
		return 1.0f + sweepingMultiplier * baseDamage;
	}
	public static float calculateSweepingVictimDamage(float baseDamage, float cooldownProgress) { return baseDamage * cooldownProgress; }
	public static final DefinedFeature<VanillaSweepingFeature> DEFINED = new DefinedFeature<>(
			FeatureType.SWEEPING, VanillaSweepingFeature::new,
			FeatureType.ENCHANTMENT, FeatureType.KNOCKBACK
	);
	
	private final FeatureConfiguration configuration;
	
	private EnchantmentFeature enchantmentFeature;
	private KnockbackFeature knockbackFeature;
	
	public VanillaSweepingFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.enchantmentFeature = configuration.get(FeatureType.ENCHANTMENT);
		this.knockbackFeature = configuration.get(FeatureType.KNOCKBACK);
	}
	
	@Override
	public boolean shouldSweep(LivingEntity attacker, AttackValues.PreSweeping values) {
		if (!values.strong() || values.critical() || values.sprint() || !attacker.isOnGround()) return false;
		
		var movement = io.github.togar2.pvp.utils.KnownMovement.value(attacker);
		double horizontalSpeedSquared = movement.x() * movement.x() + movement.z() * movement.z();
		double maximumSpeed = attacker.getAttributeValue(Attribute.MOVEMENT_SPEED) * 2.5;
		if (horizontalSpeedSquared >= maximumSpeed * maximumSpeed) return false;
		
		return Tool.isSword(attacker.getItemInMainHand().material());
	}
	
	@Override
	public float getSweepingDamage(LivingEntity attacker, float damage) {
		float sweepingMultiplier = 0;
		int sweepingLevel = enchantmentFeature.getSweeping(attacker);
		if (sweepingLevel > 0) sweepingMultiplier = 1.0f - (1.0f / (float) (sweepingLevel + 1));
		return 1.0f + sweepingMultiplier * damage;
	}
	
	@Override
	public Collection<LivingEntity> applySweeping(LivingEntity attacker, LivingEntity target,
	                                              float baseDamage, double cooldownProgress) {
		float sweepingDamage = getSweepingDamage(attacker, baseDamage);
		Instance instance = target.getInstance();
		if (instance == null || attacker.getInstance() != instance) {
			return new ArrayList<>();
		}
		
		// Loop and check for colliding entities
		List<LivingEntity> affectedEntities = new ArrayList<>();
		BoundingBox boundingBox = target.getBoundingBox().expand(1.0, 0.25, 1.0);
		double searchRadius = Math.max(3.0, target.getBoundingBox().width() + 1.0);
		for (Entity nearbyEntity : instance.getNearbyEntities(target.getPosition(), searchRadius)) {
			if (nearbyEntity == target || nearbyEntity == attacker) continue;
			if (!(nearbyEntity instanceof LivingEntity living)) continue;
			if (nearbyEntity.getEntityType() == EntityType.ARMOR_STAND) continue;
			if (!io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(attacker, living)) continue;
			if (!boundingBox.intersectEntity(target.getPosition(), nearbyEntity)) continue;
			
			// Vanilla only applies sweeping knockback after the secondary hit
			// was accepted.
			if (attacker.getPosition().distanceSquared(nearbyEntity.getPosition()) < 9.0) {
				// Vanilla 1.21.11: getEnchantedDamage is target-specific (Smite/BoA only
				// apply to the correct entity types). Use CombatTargetCache to make
				// getAttackDamage target-aware for each nearby entity.
				float enchantDamage;
				try (io.github.togar2.pvp.utils.CombatTargetCache ignored =
							io.github.togar2.pvp.utils.CombatTargetCache.push(living)) {
					enchantDamage = enchantmentFeature.getAttackDamage(attacker.getItemInMainHand());
				}
				float currentDamage = sweepingDamage + enchantDamage;
				currentDamage *= (float) cooldownProgress;
				
				if (living.damage(new Damage(
						attacker instanceof Player ? DamageType.PLAYER_ATTACK : DamageType.MOB_ATTACK,
						attacker, attacker,
						null, currentDamage
				))) {
					knockbackFeature.applySweepingKnockback(attacker, living);
					affectedEntities.add(living);
				}
			}
		}
		
		// Spawn sweeping particles
		Pos pos = attacker.getPosition();
		double x = -Math.sin(Math.toRadians(pos.yaw()));
		double z = Math.cos(Math.toRadians(pos.yaw()));
		
		attacker.sendPacketToViewersAndSelf(new ParticlePacket(
				Particle.SWEEP_ATTACK, false,false,
				pos.x() + x, pos.y() + attacker.getBoundingBox().height() * 0.5, pos.z() + z,
				(float) x, 0, (float) z,
				0, 0
		));
		
		return affectedEntities;
	}
}
