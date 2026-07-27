package io.github.togar2.pvp.feature.attack;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;
import io.github.togar2.pvp.feature.state.PlayerStateFeature;
import io.github.togar2.pvp.utils.FluidUtil;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.potion.PotionEffect;

import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link CriticalFeature}
 */
public class VanillaCriticalFeature implements CriticalFeature {
	public static boolean meetsModernCriticalConditions(boolean strongAttack, boolean hasFallDistance, boolean onGround, boolean onClimbable, boolean inWater, boolean blindness, boolean isPassenger, boolean isSprinting) {
		return strongAttack && hasFallDistance && !onGround && !onClimbable && !inWater && !blindness && !isPassenger && !isSprinting;
	}
	public void init(net.minestom.server.event.EventNode<net.minestom.server.event.trait.EntityInstanceEvent> node) {}
	public static final DefinedFeature<VanillaCriticalFeature> DEFINED = new DefinedFeature<>(
			FeatureType.CRITICAL, VanillaCriticalFeature::new,
			FeatureType.PLAYER_STATE
	);
	
	private final FeatureConfiguration configuration;
	
	private PlayerStateFeature playerStateFeature;
	
	public VanillaCriticalFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.playerStateFeature = configuration.get(FeatureType.PLAYER_STATE);
	}
	
	@Override
	public boolean shouldCrit(LivingEntity attacker, AttackValues.PreCritical values) {
		boolean strongAttack = values.strong();
		boolean fallDistance = hasFallDistance(attacker);
		boolean onGround = attacker.isOnGround();
		boolean onClimbable = playerStateFeature.isClimbing(attacker);
		boolean inWater = isTouchingWater(attacker);
		boolean blindness = attacker.hasEffect(PotionEffect.BLINDNESS);
		boolean isPassenger = attacker.getVehicle() != null;
		boolean isSprinting = attacker.isSprinting();

		return meetsModernCriticalConditions(
				strongAttack, fallDistance, onGround, onClimbable,
				inWater, blindness, isPassenger, isSprinting);
	}
	
	@Override
	public float applyToDamage(float damage) {
		return damage * 1.5f;
	}

	private static boolean hasFallDistance(LivingEntity entity) {
		Double fallDistance = entity.getTag(VanillaFallFeature.FALL_DISTANCE);
		if (fallDistance != null) return fallDistance > 0.0;
		return entity.getVelocity().y() < 0;
	}

	private static boolean isTouchingWater(LivingEntity entity) {
		return entity instanceof Player player && player.getInstance() != null && FluidUtil.isTouchingWater(player);
	}
}
