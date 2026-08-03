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
	public static final double PLAYER_THROWN_KNOCKBACK_MULTIPLIER = 1.22;
	public static final int INITIAL_NO_DEFLECT_TICKS = 5;
	public static final float DRAG = 1.0f;
	public static float getDirectHitDamage() { return 1.0f; }
	public static boolean canWindChargeHit(net.minestom.server.entity.EntityType type, boolean isWindCharge) {
		return !isWindCharge
				&& type != EntityType.WIND_CHARGE
				&& type != EntityType.BREEZE_WIND_CHARGE
				&& type != EntityType.END_CRYSTAL;
	}
	public static boolean exceedsVanillaUpperBound(int blockY, int maxY) { return blockY > maxY + 30; }
	public static boolean shouldSuppressRenderNearCamera(int tickCount, double cameraDistanceSquared) {
		return tickCount < 2 && cameraDistanceSquared < MIN_CAMERA_DISTANCE_SQUARED;
	}
	public static final double MIN_CAMERA_DISTANCE_SQUARED = 12.25;
	public static boolean shouldDiscardWithoutVanillaTick(Entity owner, Entity projectile) {
		return owner == null || owner.isRemoved();
	}

	public static final double EXPLOSION_POWER = 1.2;
	private static final double KNOCKBACK_SCALING = 1.22;
	private static final double BLOCK_HIT_OFFSET = 0.25;

	private int noDeflectTicks = 5;

	public WindChargeProjectile(@NotNull Entity shooter) {
		super(shooter, EntityType.WIND_CHARGE);
		io.github.togar2.pvp.entity.EntityTypeTags.registerRedirectableProjectile(EntityType.WIND_CHARGE);
		setNoGravity(true);
	}

	@Override
	public void tick(long time) {
		if (this.noDeflectTicks > 0) {
			this.noDeflectTicks--;
		}
		Instance instance = getInstance();
		if (instance != null) {
			if (getShooter() != null && getShooter().isRemoved()) {
				remove();
				return;
			}
			if (exceedsVanillaUpperBound(getPosition().blockY(), instance.getCachedDimensionType().maxY())) {
				explode();
				return;
			}
		}
		if (getVelocity().lengthSquared() <= 1.0E-12) return;
		super.tick(time);
	}

	public boolean canBeDeflected() {
		return this.noDeflectTicks <= 0;
	}

	public boolean deflect(Entity deflector) {
		if (!canBeDeflected()) return false;

		this.shooter = deflector;

		Vec direction = deflector.getPosition().direction();
		// In vanilla, deflection sets velocity to 1.0 blocks/tick (20 units in Minestom)
		this.setVelocity(direction.normalize().mul(20.0));

		if (this instanceof CombatPlayer combatPlayer) {
			combatPlayer.sendImmediateVelocityUpdate();
		}

		return true;
	}

	@Override
	public boolean onHit(Entity hit) {
		if (hit instanceof LivingEntity living) {
			living.damage(new Damage(DamageType.WIND_CHARGE, this, getShooter(), null, getDirectHitDamage()));
		}
		explode();
		return true;
	}

	@Override
	public boolean onStuck() {
		explode();
		return true;
	}

	public void explode() {
		Instance instance = getInstance();
		if (instance == null) return;

		Pos pos = getExplosionPosition();
		Entity shooter = getShooter();

		// Wind charge explosion - no block damage, only knockback
		hitParticle(pos);

		// Play burst sound
		io.github.togar2.pvp.utils.ViewUtil.viewersAndSelf(shooter != null ? shooter : this).playSound(Sound.sound(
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
			if (!io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(shooter, entity)) continue;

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

			LivingEntity living = (LivingEntity) entity;
			double resistance = Math.clamp(living.getAttributeValue(net.minestom.server.entity.attribute.Attribute.KNOCKBACK_RESISTANCE), 0.0, 1.0);
			double knockbackStrength = impact * KNOCKBACK_SCALING * (1.0 - resistance);
			if (knockbackStrength <= 0) continue;
			Vec velocity = direction.mul(knockbackStrength * tps);

			if (entity instanceof Player player) {
				// ServerPlayer.onExplosionHit records every wind-charge impulse,
				// not only self-launches, so later fall damage is measured
				// relative to this impact position.
				io.github.togar2.pvp.feature.fall.VanillaFallFeature.startImpulseContext(player, true);
				if (player.getPosition().y() >= pos.y()) {
					player.setTag(io.github.togar2.pvp.feature.fall.VanillaFallFeature.FALL_DISTANCE, 0.0);
				}
			}

			// Use setVelocity (not setVelocityNoUpdate) to ensure client receives the update
			Vec baseVelocity = entity instanceof CombatPlayer && entity instanceof Player player
					? io.github.togar2.pvp.utils.KnownMovement.realVelocity(player)
					: entity.getVelocity();
			entity.setVelocity(baseVelocity.add(velocity));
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
