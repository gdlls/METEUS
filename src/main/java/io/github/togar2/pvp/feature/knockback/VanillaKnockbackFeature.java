package io.github.togar2.pvp.feature.knockback;

import io.github.togar2.pvp.events.EntityKnockbackEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.player.CombatPlayer;
import io.github.togar2.pvp.utils.CombatVersion;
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
public class VanillaKnockbackFeature implements KnockbackFeature {
	private static final double MIN_DIRECTION_LENGTH_SQUARED = 9.999999747378752E-6;

	public static final DefinedFeature<VanillaKnockbackFeature> DEFINED = new DefinedFeature<>(
			FeatureType.KNOCKBACK, VanillaKnockbackFeature::new,
			FeatureType.VERSION
	);
	
	private final FeatureConfiguration configuration;
	
	private CombatVersion version;
	
	public VanillaKnockbackFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.version = configuration.get(FeatureType.VERSION);
	}
	
	@Override
	public boolean applyDamageKnockback(Damage damage, LivingEntity target) {
		Entity attacker = damage.getAttacker();
		Entity source = damage.getSource();
		
		double dx = attacker.getPosition().x() - target.getPosition().x();
		double dz = attacker.getPosition().z() - target.getPosition().z();
		
		ThreadLocalRandom random = ThreadLocalRandom.current();
		while (dx * dx + dz * dz < MIN_DIRECTION_LENGTH_SQUARED) {
			dx = (random.nextDouble() - random.nextDouble()) * 0.01;
			dz = (random.nextDouble() - random.nextDouble()) * 0.01;
		}
		
		// Set the velocity
		return applyKnockback(
				target, attacker, source,
				EntityKnockbackEvent.KnockbackType.DAMAGE, 0,
				dx, dz, version.legacy()
		);
	}
	
	@Override
	public boolean applyAttackKnockback(LivingEntity attacker, LivingEntity target, int knockback) {
		if (knockback <= 0) return false;
		
		// If legacy, attacker velocity is reduced before the knockback
		if (version.legacy() && attacker instanceof CombatPlayer custom)
			custom.afterSprintAttack();
		
		double dx = Math.sin(Math.toRadians(attacker.getPosition().yaw()));
		double dz = -Math.cos(Math.toRadians(attacker.getPosition().yaw()));
		
		if (!applyKnockback(
				target, attacker, attacker,
				EntityKnockbackEvent.KnockbackType.ATTACK, knockback,
				dx, dz, version.legacy()
		)) return false;
		
		// If not legacy, attacker velocity is reduced after the knockback
		if (version.modern() && attacker instanceof CombatPlayer custom)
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
				dx, dz, version.legacy()
		);
	}
	
	public record KnockbackValues(
			Vec horizontalModifier,
			double vertical, double verticalLimit,
			EntityKnockbackEvent.AnimationType animationType
	) {}
	
	protected @Nullable KnockbackValues prepareKnockback(LivingEntity target, Entity attacker, @Nullable Entity source,
	                                                     EntityKnockbackEvent.KnockbackType type, int extraKnockback,
	                                                     double dx, double dz, boolean legacy) {
		var animationType = legacy
				? EntityKnockbackEvent.AnimationType.FIXED
				: type == EntityKnockbackEvent.KnockbackType.DAMAGE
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
			double baseVertical = legacy ?
					settings.extraVertical() :
					settings.vertical() + settings.extraVertical();
			
			horizontal = settings.extraHorizontal() * extraKnockback;
			vertical = legacy ? baseVertical : baseVertical * extraKnockback;
		}
		
		horizontal *= (1 - kbResistance);
		vertical *= (1 - kbResistance);
		if (horizontal <= 0 && vertical <= 0) return null;
		
		Vec horizontalModifier = new Vec(dx, dz).normalize().mul(horizontal);
		return new KnockbackValues(horizontalModifier, vertical, settings.verticalLimit(), knockbackEvent.getAnimationType());
	}
	
	protected boolean applyKnockback(LivingEntity target, Entity attacker, @Nullable Entity source,
	                                 EntityKnockbackEvent.KnockbackType type, int extraKnockback,
	                                 double dx, double dz, boolean legacy) {
		KnockbackValues values = prepareKnockback(target, attacker, source, type, extraKnockback, dx, dz, legacy);
		if (values == null) return false;
		
		Vec velocity = target.getVelocity();
		
		if (legacy && type == EntityKnockbackEvent.KnockbackType.ATTACK) {
			target.setVelocity(velocity.add(
					-values.horizontalModifier().x(),
					values.vertical(),
					-values.horizontalModifier().z()
			));
		} else {
			double verticalVelocity;
			
			if (legacy) {
				// 1.8 always halves and adds vertical, capping at 0.4, even in the air
				verticalVelocity = velocity.y() / 2d + values.vertical();
				if (verticalVelocity > values.verticalLimit()) {
					verticalVelocity = values.verticalLimit();
				}
			} else {
				verticalVelocity = calculateModernVerticalVelocity(
						velocity.y(), values.vertical(), values.verticalLimit(), target.isOnGround()
				);
			}

			target.setVelocity(new Vec(
					velocity.x() / 2d - values.horizontalModifier().x(),
					verticalVelocity,
					velocity.z() / 2d - values.horizontalModifier().z()
			));
		}
		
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

	static double calculateModernVerticalVelocity(double currentY, double vertical, double verticalLimit, boolean onGround) {
		return onGround ? Math.min(verticalLimit, currentY / 2d + vertical) : currentY;
	}
	
	protected void sendDirectionalEvent(Player player, double dx, double dz) {
		float hurtDir = (float) (Math.toDegrees(Math.atan2(dz, dx)) - player.getPosition().yaw());
		player.sendPacket(new HitAnimationPacket(player.getEntityId(), hurtDir));
	}
}
