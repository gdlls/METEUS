package io.github.togar2.pvp.entity.projectile;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.ExperienceOrb;
import net.minestom.server.entity.Player;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.item.ItemStack;
import net.minestom.server.worldevent.WorldEvent;
import io.github.togar2.pvp.utils.EffectUtil;

import java.util.Objects;
import java.util.concurrent.ThreadLocalRandom;

public class ThrownExperienceBottle extends CustomEntityProjectile implements ItemHoldingProjectile {
	public static final double THROW_POWER = 0.7;
	public static final double THROW_Y_BIAS = -20.0;

	public static final double GRAVITY = 0.07;
	public static final int MIN_EXPERIENCE = 3;
	public static final int MAX_EXPERIENCE = 11;
	public static int getExperienceAmount(java.util.Random random) { return MIN_EXPERIENCE + random.nextInt(5) + random.nextInt(5); }
	
	public static Vec computeVanillaSpawnVelocity(Vec direction, java.util.Random r) {
		double dx = (r.nextDouble() * 0.2D - 0.1D) * 2.0D;
		double dy = (r.nextDouble() * 0.2D) * 2.0D;
		double dz = (r.nextDouble() * 0.2D - 0.1D) * 2.0D;
		Vec velocity = new Vec(dx, dy, dz);
		if (direction.lengthSquared() > 1.0E-12 && direction.dot(velocity) < 0.0) {
			velocity = velocity.mul(-1.0);
		}
		return velocity;
	}
	
	public static net.minestom.server.coordinate.Vec computeVanillaSpawnPositionOffset(net.minestom.server.entity.ExperienceOrb orb, net.minestom.server.coordinate.Vec vec) {
		return vec.mul(orb.getBoundingBox().width() * 0.5);
	}
	
	public static net.minestom.server.coordinate.Pos resolveImpactPosition(net.minestom.server.coordinate.Pos pos, net.minestom.server.coordinate.Pos pos2) {
		return pos2 != null ? pos2 : pos;
	}
	
	public static void forEachVanillaOrbValue(int v, java.util.function.Consumer<Integer> c) {
		while (v > 0) {
			int value = getOrbValue(v);
			v -= value;
			c.accept(value);
		}
	}
	
	private static int getOrbValue(int value) {
		if (value >= 32767) return 32767;
		if (value >= 16367) return 16367;
		if (value >= 8183) return 8183;
		if (value >= 4967) return 4967;
		if (value >= 2477) return 2477;
		if (value >= 1237) return 1237;
		if (value >= 733) return 733;
		if (value >= 307) return 307;
		if (value >= 149) return 149;
		if (value >= 73) return 73;
		if (value >= 37) return 37;
		if (value >= 17) return 17;
		if (value >= 7) return 7;
		if (value >= 3) return 3;
		return 1;
	}
	
	public void setItem(@org.jetbrains.annotations.NotNull ItemStack item) {
		((net.minestom.server.entity.metadata.item.ThrownExperienceBottleMeta) getEntityMeta()).setItem(item.withAmount(1));
	}
	
	public @org.jetbrains.annotations.NotNull ItemStack getItem() {
		return ((net.minestom.server.entity.metadata.item.ThrownExperienceBottleMeta) getEntityMeta()).getItem();
	}

	public ThrownExperienceBottle(Entity shooter) {
		super(shooter, EntityType.EXPERIENCE_BOTTLE);
		setAerodynamics(getAerodynamics().withGravity(GRAVITY));
	}

	@Override
	public boolean onHit(Entity entity) {
		breakBottle();
		return true;
	}

	@Override
	public boolean onStuck() {
		breakBottle();
		return true;
	}

	private void breakBottle() {
		if (getInstance() == null) return;
		Pos impact = resolveImpactPosition(getPosition(), lastCollisionPosition);
		EffectUtil.sendNearby(Objects.requireNonNull(getInstance()),
				WorldEvent.PARTICLES_SPELL_POTION_SPLASH,
				impact.blockX(), impact.blockY(), impact.blockZ(), -13083194,
				64.0, false);

		int experience = getExperienceAmount(ThreadLocalRandom.current());
		Vec direction = getVelocity().lengthSquared() < 1.0E-12
				? Vec.ZERO : getVelocity().normalize().mul(-1.0);
		forEachVanillaOrbValue(experience, value -> {
			ExperienceOrb orb = new ExperienceOrb((short) (int) value);
			Vec spawnOffset = computeVanillaSpawnPositionOffset(orb, direction);
			orb.setVelocity(computeVanillaSpawnVelocity(direction, ThreadLocalRandom.current()));
			orb.setInstance(Objects.requireNonNull(getInstance()), impact.add(spawnOffset));
		});
	}
}
