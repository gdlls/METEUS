package io.github.togar2.pvp.entity.projectile;

import io.github.togar2.pvp.feature.effect.EffectFeature;
import io.github.togar2.pvp.utils.EffectUtil;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.metadata.item.SplashPotionMeta;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.component.PotionContents;
import net.minestom.server.potion.Potion;
import net.minestom.server.worldevent.WorldEvent;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.List;
import java.util.Objects;
import java.util.stream.Collectors;

/**
 * Splash-potion projectile used by the server's potion kits.
 */
public final class ThrownPotion extends CustomEntityProjectile implements ItemHoldingProjectile {
	public static final double SPLASH_RANGE_SQUARED = 16.0;

	private final EffectFeature effectFeature;

	public ThrownPotion(@Nullable Entity shooter, EffectFeature effectFeature) {
		super(shooter, EntityType.SPLASH_POTION);
		this.effectFeature = effectFeature;
		// Vanilla throwable potions use gravity 0.05. Minestom's registry value is 0.03.
		setAerodynamics(getAerodynamics().withGravity(0.05));
	}

	@Override
	public boolean onHit(Entity entity) {
		splash();
		return true;
	}

	@Override
	public boolean onStuck() {
		splash();
		return true;
	}

	private void splash() {
		ItemStack item = getItem();
		PotionContents contents = item.get(DataComponents.POTION_CONTENTS);
		if (contents == null) contents = PotionContents.EMPTY;
		List<Potion> potions = effectFeature.getAllPotions(contents);
		Pos impact = lastCollisionPosition != null ? lastCollisionPosition : getPosition();

		if (!potions.isEmpty()) applySplash(contents, impact);

		boolean instant = potions.stream()
				.anyMatch(potion -> potion.effect().registry().isInstantaneous());
		WorldEvent particles = instant
				? WorldEvent.PARTICLES_INSTANT_POTION_SPLASH
				: WorldEvent.PARTICLES_SPELL_POTION_SPLASH;
		EffectUtil.sendNearby(
				Objects.requireNonNull(getInstance()), particles,
				impact.blockX(), impact.blockY(), impact.blockZ(),
				effectFeature.getPotionColor(contents), 64.0, false);
	}

	private void applySplash(PotionContents contents, Pos impact) {
		Entity shooter = getShooter();
		float durationScale = Objects.requireNonNullElse(
				getItem().get(DataComponents.POTION_DURATION_SCALE), 1.0F);
		BoundingBox potionBox = getBoundingBox();
		BoundingBox searchBox = potionBox.growSymmetrically(4.0, 2.0, 4.0);

		List<LivingEntity> entities = Objects.requireNonNull(getInstance()).getEntities().stream()
				.filter(entity -> searchBox.intersectEntity(impact, entity))
				.filter(entity -> entity instanceof LivingEntity)
				.map(entity -> (LivingEntity) entity)
				.filter(entity -> !(entity instanceof Player player
						&& player.getGameMode() == GameMode.SPECTATOR))
				.collect(Collectors.toList());

		for (LivingEntity entity : entities) {
			if (entity.getEntityType() == EntityType.ARMOR_STAND) continue;
			if (entity != shooter
					&& !io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(shooter, entity)) {
				continue;
			}

			double distanceSquared = boxDistanceSquared(
					potionBox, impact, entity, getHitboxMargin());
			if (distanceSquared >= SPLASH_RANGE_SQUARED) continue;

			double proximity = 1.0 - Math.sqrt(distanceSquared) / 4.0;
			effectFeature.addSplashPotionEffects(
					entity, contents, proximity, durationScale, this, shooter);
		}
	}

	public static double boxDistanceSquared(
			BoundingBox potionBox, Pos potionPos, Entity victim, double margin) {
		BoundingBox victimBox = victim.getBoundingBox();
		Pos victimPos = victim.getPosition();
		double gapX = axisGap(
				potionPos.x() + potionBox.minX(), potionPos.x() + potionBox.maxX(),
				victimPos.x() + victimBox.minX() - margin,
				victimPos.x() + victimBox.maxX() + margin);
		double gapY = axisGap(
				potionPos.y() + potionBox.minY(), potionPos.y() + potionBox.maxY(),
				victimPos.y() + victimBox.minY() - margin,
				victimPos.y() + victimBox.maxY() + margin);
		double gapZ = axisGap(
				potionPos.z() + potionBox.minZ(), potionPos.z() + potionBox.maxZ(),
				victimPos.z() + victimBox.minZ() - margin,
				victimPos.z() + victimBox.maxZ() + margin);
		return gapX * gapX + gapY * gapY + gapZ * gapZ;
	}

	private static double axisGap(double minA, double maxA, double minB, double maxB) {
		if (maxA < minB) return minB - maxA;
		if (maxB < minA) return minA - maxB;
		return 0.0;
	}

	public @NotNull ItemStack getItem() {
		return ((SplashPotionMeta) getEntityMeta()).getItem();
	}

	@Override
	public void setItem(@NotNull ItemStack item) {
		((SplashPotionMeta) getEntityMeta()).setItem(item.withAmount(1));
	}
}
