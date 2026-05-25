package io.github.togar2.pvp.entity.projectile;

import net.minestom.server.entity.Player;
import io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplier;
import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.Instance;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.utils.PacketSendingUtils;
import net.kyori.adventure.sound.Sound;
import io.github.togar2.pvp.player.CombatPlayer;
import org.jetbrains.annotations.NotNull;

import java.util.Collection;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Wind Charge projectile - launches entities away on impact.
 * Updated to match Vanilla 1.21 behavior exactly.
 */
public class WindChargeProjectile extends CustomEntityProjectile {
	private static final double EXPLOSION_POWER = 1.2;
	private static final double KNOCKBACK_SCALING = 1.22;
	private static final double BLOCK_HIT_OFFSET = 0.25;

	public WindChargeProjectile(@NotNull Entity shooter) {
		super(shooter, EntityType.WIND_CHARGE);
		setNoGravity(true);
	}

	@Override
	public boolean onHit(Entity hit) {
		if (hit instanceof LivingEntity living) {
			// Vanilla 1.21: Direct hit deals 6 damage (3 hearts) to mobs, 0 to players
			float damageAmount = (hit instanceof Player) ? 0.0f : 6.0f;
			if (damageAmount > 0) {
				living.damage(new Damage(DamageType.MOB_PROJECTILE, getShooter(), this, null, damageAmount));
			}
		}
		explode();
		return true;
	}

	@Override
	public boolean onStuck() {
		explode();
		return true;
	}

	private void explode() {
		Instance instance = getInstance();
		if (instance == null) return;

		Pos pos = getExplosionPosition();
		Entity shooter = getShooter();

		// Wind charge explosion - no block damage, only knockback
		hitParticle(pos);

		// Play burst sound
		instance.playSound(Sound.sound(
			SoundEvent.ENTITY_WIND_CHARGE_WIND_BURST,
			Sound.Source.NEUTRAL,
			1.0f, 1.0f
		), pos.x(), pos.y(), pos.z());

		// Vanilla wind charge uses explosion power 1.2 with player-thrown knockback scaling 1.22.
		double radius = EXPLOSION_POWER * 2.0;
		Collection<Entity> nearbyEntities = new java.util.ArrayList<>(instance.getNearbyEntities(pos, radius));
		if (shooter instanceof LivingEntity && shooter.getInstance() == instance && !nearbyEntities.contains(shooter)) {
			nearbyEntities.add(shooter);
		}
		int tps = ServerFlag.SERVER_TICKS_PER_SECOND;

		for (Entity entity : nearbyEntities) {
			if (!(entity instanceof LivingEntity)) continue;

			// Calculate direction and distance
			Vec entityImpactPoint = getExplosionImpactPoint(entity);
			Vec direction = entityImpactPoint.sub(pos.asVec());
			double distance = direction.length();

			if (distance > radius) continue;
			if (distance < 0.01) direction = new Vec(0, 1, 0); // Straight up if exactly at center
			else direction = direction.normalize();

			// Wind charges use a no-block-damage wind burst. It should still launch a player
			// when the collision point is at their feet, so do not let the hit block erase exposure.
			double exposure = getWindChargeExposure(pos, entity);
			double currentStrength = distance / radius;
			double impact = (1.0D - currentStrength) * exposure;

			if (impact <= 0) continue;

			double knockbackStrength = impact * KNOCKBACK_SCALING;
			Vec velocity = direction.mul(knockbackStrength * tps);

			// If player launches themselves, reset fall distance
			if (entity instanceof Player player && player.getPosition().y() >= pos.y()) {
				player.setTag(io.github.togar2.pvp.feature.fall.VanillaFallFeature.FALL_DISTANCE, 0.0);
			}

			// Use setVelocity (not setVelocityNoUpdate) to ensure client receives the update
			entity.setVelocity(entity.getVelocity().add(velocity));
			if (entity instanceof CombatPlayer combatPlayer) {
				combatPlayer.sendImmediateVelocityUpdate();
			}
		}

		remove();
	}

	private Pos getExplosionPosition() {
		Pos base = lastCollisionPosition != null ? lastCollisionPosition : getPosition();
		if (lastCollisionPosition == null || collisionDirection == null) {
			return base;
		}

		Vec hitDirection = collisionDirection;
		if (hitDirection.lengthSquared() < 1.0E-7) {
			return base;
		}

		Vec normal = dominantAxisNormal(hitDirection.mul(-1));
		return base.add(normal.mul(BLOCK_HIT_OFFSET));
	}

	private Vec dominantAxisNormal(Vec direction) {
		double absX = Math.abs(direction.x());
		double absY = Math.abs(direction.y());
		double absZ = Math.abs(direction.z());

		if (absY >= absX && absY >= absZ) {
			return new Vec(0, Math.signum(direction.y()), 0);
		}
		if (absX >= absZ) {
			return new Vec(Math.signum(direction.x()), 0, 0);
		}
		return new Vec(0, 0, Math.signum(direction.z()));
	}

	private Vec getExplosionImpactPoint(Entity entity) {
		return entity.getPosition().asVec().add(0, entity.getBoundingBox().height() * 0.5, 0);
	}

	private double getWindChargeExposure(Pos explosionPos, Entity entity) {
		if (entity == getShooter()) {
			return 1.0;
		}
		double exposure = VanillaExplosionSupplier.getExposure(explosionPos, entity);
		if (exposure > 0) {
			return exposure;
		}
		double horizontalDistance = Math.hypot(entity.getPosition().x() - explosionPos.x(), entity.getPosition().z() - explosionPos.z());
		if (entity.getPosition().y() >= explosionPos.y() && horizontalDistance <= 1.25) {
			return 1.0;
		}
		return 0.0;
	}

	private void hitParticle(Pos pos) {
		Instance instance = getInstance();
		if (instance == null) return;

		// Wind burst particles
		ThreadLocalRandom random = ThreadLocalRandom.current();
		for (int i = 0; i < 20; i++) {
			double offsetX = random.nextDouble(-1.0, 1.0);
			double offsetY = random.nextDouble(-1.0, 1.0);
			double offsetZ = random.nextDouble(-1.0, 1.0);
			ParticlePacket packet = new ParticlePacket(
				Particle.GUST, false, false,
				(float) (pos.x() + offsetX), (float) (pos.y() + offsetY), (float) (pos.z() + offsetZ),
				0.0f, 0.0f, 0.0f,
				0.0f, 1
			);
			PacketSendingUtils.sendGroupedPacket(instance.getPlayers(), packet);
		}
	}

	@Override
	public void onUnstuck() {
		// No behavior needed for wind charge
	}
}
