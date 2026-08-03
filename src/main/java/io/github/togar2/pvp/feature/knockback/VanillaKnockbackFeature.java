package io.github.togar2.pvp.feature.knockback;

import io.github.togar2.pvp.events.EntityKnockbackEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.player.CombatPlayer;
import io.github.togar2.pvp.entity.projectile.CustomEntityProjectile;
import io.github.togar2.pvp.entity.projectile.FireworkRocketEntity;
import io.github.togar2.pvp.entity.projectile.ThrownPotion;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.network.packet.server.play.HitAnimationPacket;
import org.jetbrains.annotations.Nullable;

import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link KnockbackFeature}
 */
public class VanillaKnockbackFeature implements KnockbackFeature, io.github.togar2.pvp.feature.RegistrableFeature {
	public void init(net.minestom.server.event.EventNode<net.minestom.server.event.trait.EntityInstanceEvent> n) {}
	public static double getAttackKnockbackSettingsScale(double strength) { return strength * 2.0; }
	private static final double MIN_DIRECTION_LENGTH_SQUARED = 9.999999747378752E-6;

	public static final DefinedFeature<VanillaKnockbackFeature> DEFINED = new DefinedFeature<>(
			FeatureType.KNOCKBACK, VanillaKnockbackFeature::new
	);
	
	public VanillaKnockbackFeature(FeatureConfiguration configuration) {
	}
	
	@Override
	public boolean applyDamageKnockback(Damage damage, LivingEntity target) {
		Entity attacker = damage.getAttacker();
		Entity source = damage.getSource();
		
		Vec direction = computeDamageKnockbackDirection(damage, target);
		if (direction == null) return false;
		double dx = direction.x();
		double dz = direction.z();
		
		ThreadLocalRandom random = ThreadLocalRandom.current();
		while (dx * dx + dz * dz < MIN_DIRECTION_LENGTH_SQUARED) {
			dx = (random.nextDouble() - random.nextDouble()) * 0.01;
			dz = (random.nextDouble() - random.nextDouble()) * 0.01;
		}
		
		// Set the velocity
		return applyKnockback(
				target, attacker, source,
				EntityKnockbackEvent.KnockbackType.DAMAGE, 0,
				dx, dz
		);
	}
	
	@Override
	public boolean applyAttackKnockback(LivingEntity attacker, LivingEntity target, double knockback) {
		if (knockback <= 0) return false;
		
		double dx = Math.sin(Math.toRadians(attacker.getPosition().yaw()));
		double dz = -Math.cos(Math.toRadians(attacker.getPosition().yaw()));
		
		if (!applyKnockback(
				target, attacker, attacker,
				EntityKnockbackEvent.KnockbackType.ATTACK, knockback,
				dx, dz
		)) return false;
		
		if (attacker instanceof CombatPlayer custom)
			custom.afterSprintAttack();
		
		attacker.setSprinting(false);
		return true;
	}
	
	@Override
	public boolean applySweepingKnockback(LivingEntity attacker, LivingEntity target) {
		double dx = Math.sin(Math.toRadians(attacker.getPosition().yaw()));
		double dz = -Math.cos(Math.toRadians(attacker.getPosition().yaw()));
		
		return applyKnockback(
				target, attacker, null,
				EntityKnockbackEvent.KnockbackType.SWEEPING, 0,
				dx, dz
		);
	}
	
	public record KnockbackValues(
			Vec horizontalModifier,
			double vertical, double verticalLimit,
			EntityKnockbackEvent.AnimationType animationType
	) {}
	
	protected @Nullable KnockbackValues prepareKnockback(LivingEntity target, Entity attacker, @Nullable Entity source,
	                                                     EntityKnockbackEvent.KnockbackType type, double extraKnockback,
	                                                     double dx, double dz) {
		var animationType = type == EntityKnockbackEvent.KnockbackType.DAMAGE
				? EntityKnockbackEvent.AnimationType.DIRECTIONAL
				: EntityKnockbackEvent.AnimationType.FIXED;
		EntityKnockbackEvent knockbackEvent = new EntityKnockbackEvent(target, source == null ? attacker : source, type, animationType);
		EventDispatcher.call(knockbackEvent);
		if (knockbackEvent.isCancelled()) return null;
		
		KnockbackSettings settings = knockbackEvent.getSettings();
		
		double kbResistance = Math.clamp(target.getAttributeValue(Attribute.KNOCKBACK_RESISTANCE), 0, 1);
		double horizontal, vertical;
		if (extraKnockback <= 0) {
			horizontal = settings.horizontal();
			vertical = settings.vertical();
		} else {
			horizontal = settings.extraHorizontal() * extraKnockback;
			vertical = settings.extraVertical() * extraKnockback;
		}
		
		horizontal *= (1 - kbResistance);
		vertical *= (1 - kbResistance);
		if (horizontal <= 0 && vertical <= 0) return null;
		
		Vec horizontalModifier = new Vec(dx, dz).normalize().mul(horizontal);
		return new KnockbackValues(horizontalModifier, vertical, settings.verticalLimit(), knockbackEvent.getAnimationType());
	}
	
	protected boolean applyKnockback(LivingEntity target, Entity attacker, @Nullable Entity source,
	                                 EntityKnockbackEvent.KnockbackType type, double extraKnockback,
	                                 double dx, double dz) {
		KnockbackValues values = prepareKnockback(target, attacker, source, type, extraKnockback, dx, dz);
		if (values == null) return false;
		
		Vec velocity = target.getVelocity();

		double verticalVelocity = calculateModernVerticalVelocity(
				velocity.y(), values.vertical(), values.verticalLimit(), target.isOnGround()
		);
		target.setVelocity(new Vec(
				velocity.x() / 2d - values.horizontalModifier().x(),
				verticalVelocity,
				velocity.z() / 2d - values.horizontalModifier().z()
		));
		
		if (target instanceof CombatPlayer combatPlayer) {
			combatPlayer.sendImmediateVelocityUpdate();
		}
		
		if (values.animationType() == EntityKnockbackEvent.AnimationType.DIRECTIONAL) {
			// Send player a packet with its hurt direction
			if (target instanceof Player player) {
				sendDirectionalEvent(player, dx, dz);
			}
		}
		
		return true;
	}

	static @Nullable Vec computeDamageKnockbackDirection(Damage damage, LivingEntity target) {
		Entity source = damage.getSource();
		if (source instanceof FireworkRocketEntity firework) {
			// Vanilla FireworkRocketEntity.calculateHorizontalHurtKnockbackDirection
			// returns (target - rocket); LivingEntity.hurt() negates it, so the effective
			// knockback direction is (rocket - target): away from the rocket position.
			return new Vec(
				firework.getPosition().x() - target.getPosition().x(),
				0.0,
				firework.getPosition().z() - target.getPosition().z());
		}
		if (source instanceof CustomEntityProjectile projectile && !(projectile instanceof ThrownPotion)) {
			// Vanilla projectiles use the direction in which the direct projectile is moving.
			return new Vec(-projectile.getVelocity().x(), 0.0, -projectile.getVelocity().z());
		}
		Entity attacker = damage.getAttacker();
		var sourcePosition = damage.getSourcePosition();
		if (sourcePosition == null && source != null) sourcePosition = source.getPosition();
		if (sourcePosition == null && attacker != null) sourcePosition = attacker.getPosition();
		if (sourcePosition == null) return null;
		return new Vec(
				sourcePosition.x() - target.getPosition().x(),
				0.0,
				sourcePosition.z() - target.getPosition().z());
		}

	static double calculateModernVerticalVelocity(double currentY, double vertical, double verticalLimit, boolean onGround) {
		return onGround ? Math.min(verticalLimit, currentY / 2d + vertical) : currentY;
	}
	
	protected void sendDirectionalEvent(Player player, double dx, double dz) {
		float hurtDir = (float) (Math.toDegrees(Math.atan2(dz, dx)) - player.getPosition().yaw());
		player.sendPacket(new HitAnimationPacket(player.getEntityId(), hurtDir));
	}
}
