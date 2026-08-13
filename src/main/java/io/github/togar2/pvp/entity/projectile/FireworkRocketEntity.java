package io.github.togar2.pvp.entity.projectile;

import net.kyori.adventure.sound.Sound;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.entity.metadata.projectile.FireworkRocketMeta;
import net.minestom.server.instance.Instance;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.component.FireworkExplosion;
import net.minestom.server.item.component.FireworkList;
import net.minestom.server.sound.SoundEvent;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.List;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla 1.21.11 {@code FireworkRocketEntity} (projectile mode).
 * <p>
 * Flight: no gravity; when not shot at an angle the rocket accelerates each tick
 * ({@code *1.15} horizontally, {@code +0.04} vertically). Explodes on entity/block
 * hit or after its lifetime; the explosion is a pure damage computation (radius 5,
 * two line-of-sight probes, {@code sqrt} falloff) plus a client-side firework render
 * via entity status 17.
 */
public class FireworkRocketEntity extends CustomEntityProjectile {
	private static final double DAMAGE_RADIUS = 5.0;
	
	private int life = 0;
	private final int lifetime;
	private final ItemStack itemStack;
	private final boolean shotAtAngle;
	
	public FireworkRocketEntity(@Nullable Entity shooter, ItemStack itemStack, boolean shotAtAngle) {
		super(shooter, EntityType.FIREWORK_ROCKET);
		this.itemStack = itemStack.withAmount(1);
		this.shotAtAngle = shotAtAngle;
		
		FireworkRocketMeta meta = (FireworkRocketMeta) getEntityMeta();
		meta.setFireworkInfo(this.itemStack);
		meta.setShotAtAngle(shotAtAngle);
		
		setNoGravity(true);
		
		int flightCount = 1 + itemStack.get(DataComponents.FIREWORKS, FireworkList.EMPTY).flightDuration();
		ThreadLocalRandom random = ThreadLocalRandom.current();
		lifetime = 10 * flightCount + random.nextInt(6) + random.nextInt(7);
		// Vanilla hand-launch initial velocity (random.triangle(0, 0.002297) per axis);
		// crossbow shooting overwrites this.
		velocity = new Vec(
				0.002297 * (random.nextDouble() - random.nextDouble()),
				0.05,
				0.002297 * (random.nextDouble() - random.nextDouble()));
	}
	
	@Override
	public void update(long time) {
		if (life == 0) {
			getViewersAsAudience().playSound(Sound.sound(
					SoundEvent.of("minecraft:entity.firework_rocket.launch", null),
					Sound.Source.AMBIENT, 3.0F, 1.0F
			), this);
		}
		life++;
		
		if (!shotAtAngle && !isStuck()) {
			velocity = velocity.mul(1.15, 1.0, 1.15).add(0.0, 0.04, 0.0);
		}
		
		if (life > lifetime) {
			explode();
		}
	}
	
	@Override
	public boolean onHit(@NotNull Entity entity) {
		explode();
		return true;
	}
	
	@Override
	public boolean onStuck() {
		// Vanilla only explodes on block hit when the firework has explosions;
		// otherwise it stays put until its lifetime ends.
		if (getExplosions().isEmpty()) return false;
		explode();
		return true;
	}
	
	private void explode() {
		if (isRemoved()) return;
		// Entity status 17 makes the client render the firework burst.
		triggerStatus((byte) 17);
		dealExplosionDamage();
		scheduler().scheduleNextProcess(this::remove);
	}
	
	private void dealExplosionDamage() {
		List<FireworkExplosion> explosions = getExplosions();
		if (explosions.isEmpty()) return;
		
		float damageAmount = 5.0F + explosions.size() * 2;
		Instance instance = getInstance();
		Entity owner = getShooter();
		// vanilla 1.21.11 (FireworkRocketEntity.explode:222-225): 발사자(shooter)는
		// 거리/차폐와 무관하게 풀 데미지(5 + 2×폭발수)를 받는다. 이후 폴오프 루프는
		// shooter를 제외한다.
		if (owner instanceof LivingEntity livingShooter) {
			livingShooter.damage(new Damage(DamageType.FIREWORKS, this, owner, null, damageAmount));
		}
		Vec rocketPos = getPosition().asVec();
		
		// Vanilla FireworkRocketEntity.dealExplosionDamage: bounding box inflated by 5.0,
		// distance^2 <= 25, two line-of-sight probes (feet and mid height).
		for (Entity entity : instance.getEntities()) {
			if (!(entity instanceof LivingEntity target)) continue;
			if (entity.getPosition().distanceSquared(getPosition()) > DAMAGE_RADIUS * DAMAGE_RADIUS) continue;
			if (!hasLineOfSight(instance, rocketPos, target)) continue;
			
			double distance = entity.getPosition().distance(getPosition());
			float damage = (float) (damageAmount * Math.sqrt((DAMAGE_RADIUS - distance) / DAMAGE_RADIUS));
			target.damage(new Damage(DamageType.FIREWORKS, this, owner, null, damage));
		}
	}
	
	private static boolean hasLineOfSight(Instance instance, Vec rocketPos, LivingEntity target) {
		double height = target.getBoundingBox().height();
		for (int step = 0; step < 2; step++) {
			Pos probe = new Pos(
					target.getPosition().x(),
					target.getPosition().y() + 0.5 * step * height,
					target.getPosition().z());
			if (rayClear(instance, rocketPos, probe.asVec())) return true;
		}
		return false;
	}
	
	private static boolean rayClear(Instance instance, Vec start, Vec end) {
		Vec delta = end.sub(start);
		double distance = delta.length();
		if (distance == 0.0) return true;
		
		Vec step = delta.normalize().mul(0.1);
		Vec current = start;
		int startX = start.blockX();
		int startY = start.blockY();
		int startZ = start.blockZ();
		
		for (double traveled = 0.0; traveled < distance; traveled += 0.1) {
			if ((current.blockX() != startX || current.blockY() != startY || current.blockZ() != startZ)
					&& instance.getBlock(current).isSolid()) {
				return false;
			}
			current = current.add(step);
		}
		return true;
	}
	
	private List<FireworkExplosion> getExplosions() {
		FireworkList fireworks = itemStack.get(DataComponents.FIREWORKS);
		return fireworks == null ? List.of() : fireworks.explosions();
	}
}
