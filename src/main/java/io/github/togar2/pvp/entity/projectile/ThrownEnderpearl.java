package io.github.togar2.pvp.entity.projectile;

import io.github.togar2.pvp.feature.fall.FallFeature;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.entity.metadata.LivingEntityMeta;
import net.minestom.server.entity.metadata.item.ThrownEnderPearlMeta;
import net.minestom.server.instance.Instance;
import net.minestom.server.item.ItemStack;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.sound.SoundEvent;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.concurrent.ThreadLocalRandom;

public class ThrownEnderpearl extends CustomEntityProjectile implements ItemHoldingProjectile {
	public static final float TELEPORT_DAMAGE = 5.0f;
	public static final boolean VANILLA_DEFAULT_VANISH_ON_DEATH = true;

	private Pos previousPosition = Pos.ZERO;
	private final FallFeature fallFeature;

	public ThrownEnderpearl(@Nullable Entity shooter, FallFeature fallFeature) {
		super(shooter, EntityType.ENDER_PEARL);
		this.fallFeature = fallFeature;
	}

	@Override
	public boolean onHit(Entity entity) {
		if (entity instanceof LivingEntity living) {
			living.damage(new Damage(DamageType.THROWN, this, getShooter(), null, 0));
			// Vanilla LivingEntity.serverDamage: projectile sources knock the victim
			// with takeKnockback(0.4, -getKnockback()) even for 0-damage hits
			// (ProjectileEntity.getKnockback returns the projectile's own velocity;
			// the no_knockback tag excludes only outside_border).
			net.minestom.server.coordinate.Vec velocity = getVelocity();
			living.takeKnockback(0.4f, -velocity.x(), -velocity.z());
		}
		teleportOwner();
		return true;
	}

	@Override
	public boolean onStuck() {
		teleportOwner();
		return true;
	}

	@Override
	public void tick(long time) {
		Entity owner = getShooter();
		if (shouldDiscardWhenPlayerOwnerDies(owner, VANILLA_DEFAULT_VANISH_ON_DEATH)) {
			remove();
			return;
		}

		previousPosition = getPosition();
		super.tick(time);
	}

	private void teleportOwner() {
		Pos impact = getPosition();
		Pos destination = previousPosition;
		ThreadLocalRandom random = ThreadLocalRandom.current();
		for (int index = 0; index < 32; index++) {
			sendPacketToViewersAndSelf(new ParticlePacket(
					Particle.PORTAL, false, false,
					impact.x(), impact.y() + random.nextDouble() * 2.0, impact.z(),
					(float) random.nextGaussian(), 0.0f, (float) random.nextGaussian(),
					0.0f, 1
			));
		}

		Entity owner = getShooter();
		Instance instance = getInstance();
		if (!isAllowedToTeleportOwner(owner, instance)) {
			remove();
			return;
		}
		if (isRemoved()) return;

		io.github.togar2.pvp.utils.ViewUtil.viewersAndSelf(owner).playSound(Sound.sound(
				SoundEvent.ENTITY_PLAYER_TELEPORT, getTeleportSoundSource(), 1.0f, 1.0f),
				destination.x(), destination.y(), destination.z());

		Pos ownerPosition = owner.getPosition();
		destination = destination.withPitch(ownerPosition.pitch()).withYaw(ownerPosition.yaw());
		if (owner instanceof Player player) {
			teleportPlayer(player, instance, destination);
		} else {
			owner.teleport(destination);
		}
	}

	private void teleportPlayer(Player player, Instance instance, Pos destination) {
		if (!isAllowedToTeleportOwner(player, instance)) return;
		if (player.getVehicle() != null) player.getVehicle().removePassenger(player);
		player.setVelocity(net.minestom.server.coordinate.Vec.ZERO);
		player.teleport(destination);
		if (fallFeature != null) fallFeature.resetFallDistance(player);
		io.github.togar2.pvp.feature.fall.VanillaFallFeature.resetImpulseContext(player);
		player.damage(DamageType.ENDER_PEARL, TELEPORT_DAMAGE);
	}

	public static boolean shouldDiscardWhenPlayerOwnerDies(@Nullable Entity owner, boolean vanishOnDeath) {
		return vanishOnDeath && owner instanceof Player player && player.isDead();
	}

	public static boolean isAllowedToTeleportOwner(@Nullable Entity owner, @Nullable Instance projectileInstance) {
		if (owner == null || projectileInstance == null || owner.getInstance() == null) return false;
		if (!owner.getInstance().getDimensionType().equals(projectileInstance.getDimensionType())) return false;
		if (owner instanceof Player player) {
			return player.isOnline() && !player.isDead() && !isSleeping(player);
		}
		if (owner instanceof LivingEntity living) {
			return !living.isDead() && !isSleeping(living);
		}
		return !owner.isRemoved();
	}

	public static boolean isSleeping(@NotNull Entity entity) {
		return entity.getEntityMeta() instanceof LivingEntityMeta meta
				&& meta.getBedInWhichSleepingPosition() != null;
	}

	public static Sound.Source getTeleportSoundSource() {
		return Sound.Source.PLAYER;
	}

	@Override
	public void setItem(@NotNull ItemStack item) {
		((ThrownEnderPearlMeta) getEntityMeta()).setItem(item.withAmount(1));
	}
}
