package io.github.togar2.pvp.feature.potion;

import io.github.togar2.pvp.entity.projectile.ThrownPotion;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.effect.EffectFeature;
import io.github.togar2.pvp.utils.ViewUtil;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerHand;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;

import java.util.Objects;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link PotionFeature}
 */
public class VanillaPotionFeature implements PotionFeature, RegistrableFeature {
	public static final DefinedFeature<VanillaPotionFeature> DEFINED = new DefinedFeature<>(
			FeatureType.POTION, VanillaPotionFeature::new,
			FeatureType.EFFECT
	);

	private final FeatureConfiguration configuration;

	private EffectFeature effectFeature;

	public VanillaPotionFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}

	@Override
	public void initDependencies() {
		this.effectFeature = configuration.get(FeatureType.EFFECT);
	}

	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerUseItemEvent.class, event -> {
			if (event.getItemStack().material() != Material.SPLASH_POTION) return;

			ThreadLocalRandom random = ThreadLocalRandom.current();
			ViewUtil.viewersAndSelf(event.getPlayer()).playSound(Sound.sound(
					SoundEvent.ENTITY_SPLASH_POTION_THROW, Sound.Source.PLAYER,
					0.5f, 0.4f / (random.nextFloat() * 0.4f + 0.8f)
			), event.getPlayer());

			throwPotion(event.getPlayer(), event.getItemStack(), event.getHand());
		});
	}

	protected void throwPotion(Player player, ItemStack stack, PlayerHand hand) {
		ThrownPotion thrownPotion = new ThrownPotion(player, effectFeature);
		thrownPotion.setItem(stack);

		Pos position = player.getPosition().add(0, player.getEyeHeight(), 0);
		thrownPotion.shootFromRotation(position.pitch(), position.yaw(), -20, 0.5, 1.0);
		thrownPotion.setInstance(Objects.requireNonNull(player.getInstance()), position.withView(thrownPotion.getPosition()));

		if (player.getGameMode() != GameMode.CREATIVE) {
			player.setItemInHand(hand, stack.withAmount(stack.amount() - 1));
		}
	}

}
