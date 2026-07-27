package io.github.togar2.pvp.feature.projectile;

import io.github.togar2.pvp.entity.projectile.*;
import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.cooldown.ItemCooldownFeature;
import io.github.togar2.pvp.feature.fall.FallFeature;
import io.github.togar2.pvp.utils.ViewUtil;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;

import java.util.Objects;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link MiscProjectileFeature}
 */
public class VanillaMiscProjectileFeature implements MiscProjectileFeature, RegistrableFeature {
	public static final int ENDER_PEARL_COOLDOWN_TICKS = 20;
	public static final int WIND_CHARGE_COOLDOWN_TICKS = 10;
	public static final float THROW_INACCURACY = 1.0f;
	public static final float THROW_VELOCITY = 1.5f;
	public static final float EXPERIENCE_BOTTLE_VELOCITY = 0.7f;
	public static final float EXPERIENCE_BOTTLE_Y_BIAS = -20.0f;
	public static final DefinedFeature<VanillaMiscProjectileFeature> DEFINED = new DefinedFeature<>(
			FeatureType.MISC_PROJECTILE, VanillaMiscProjectileFeature::new,
			FeatureType.ITEM_COOLDOWN, FeatureType.FALL
	);
	
	private final FeatureConfiguration configuration;
	
	private ItemCooldownFeature itemCooldownFeature;
	private FallFeature fallFeature;
	
	public VanillaMiscProjectileFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.itemCooldownFeature = configuration.get(FeatureType.ITEM_COOLDOWN);
		this.fallFeature = configuration.get(FeatureType.FALL);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerUseItemEvent.class, event -> {
			Material mat = event.getItemStack().material();
			if (mat == null) return;
			String matName = mat.name().toUpperCase();
			if (!matName.contains("ENDER_PEARL") && !matName.contains("WIND_CHARGE")
					&& mat != Material.EXPERIENCE_BOTTLE)
				return;

			Player player = event.getPlayer();
			ItemStack stack = event.getItemStack();

			boolean enderpearl = matName.contains("ENDER_PEARL");
			boolean windCharge = matName.contains("WIND_CHARGE");
			boolean experienceBottle = mat == Material.EXPERIENCE_BOTTLE;

			SoundEvent soundEvent;
			CustomEntityProjectile projectile;
			if (enderpearl) {
				soundEvent = SoundEvent.ENTITY_ENDER_PEARL_THROW;
				projectile = new ThrownEnderpearl(player, fallFeature);
			} else if (windCharge) {
				soundEvent = SoundEvent.ENTITY_WIND_CHARGE_THROW;
				projectile = new WindChargeProjectile(player);
			} else {
				soundEvent = SoundEvent.ENTITY_EXPERIENCE_BOTTLE_THROW;
				projectile = new ThrownExperienceBottle(player);
			}

			if (projectile instanceof ItemHoldingProjectile itemHoldingProjectile) {
				itemHoldingProjectile.setItem(stack);
			}

			ThreadLocalRandom random = ThreadLocalRandom.current();
			ViewUtil.viewersAndSelf(player).playSound(Sound.sound(
					soundEvent,
					enderpearl || experienceBottle ? Sound.Source.NEUTRAL : Sound.Source.PLAYER,
					0.5f, 0.4f / (random.nextFloat() * 0.4f + 0.8f)
			), player);

			if (enderpearl) {
				itemCooldownFeature.setCooldown(player, Material.ENDER_PEARL.key().asString(), ENDER_PEARL_COOLDOWN_TICKS);
			} else if (windCharge) {
				itemCooldownFeature.setCooldown(player, Material.WIND_CHARGE.key().asString(), WIND_CHARGE_COOLDOWN_TICKS);
			}

			Pos position = player.getPosition().add(0, player.getEyeHeight() - (windCharge ? 0.1 : 0.0), 0);
			projectile.shootFromRotation(position.pitch(), position.yaw(),
					experienceBottle ? EXPERIENCE_BOTTLE_Y_BIAS : 0.0f,
					experienceBottle ? EXPERIENCE_BOTTLE_VELOCITY : THROW_VELOCITY,
					THROW_INACCURACY);
			projectile.setInstance(Objects.requireNonNull(player.getInstance()), position);

			if (player.getGameMode() != GameMode.CREATIVE) {
				player.setItemInHand(event.getHand(), stack.withAmount(stack.amount() - 1));
			}
		});
	}
}
