package io.github.togar2.pvp.entity.projectile;

import io.github.togar2.pvp.feature.effect.EffectFeature;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.sound.SoundEvent;
import org.jetbrains.annotations.Nullable;

/**
 * Vanilla 1.21.11 {@code SpectralArrow}: applies Glowing (200 ticks, amplifier 0) on hit.
 */
public class SpectralArrow extends Arrow {
	public static final ItemStack DEFAULT_SPECTRAL_ARROW = ItemStack.of(Material.SPECTRAL_ARROW);
	private static final int DEFAULT_DURATION = 200;
	
	public SpectralArrow(@Nullable Entity shooter, EffectFeature effectFeature) {
		super(shooter, EntityType.SPECTRAL_ARROW, effectFeature);
		setItemStack(DEFAULT_SPECTRAL_ARROW);
	}
	
	@Override
	protected void onHurt(LivingEntity entity) {
		// Vanilla SpectralArrow.doPostHurtEffects:
		//   mob.addEffect(new MobEffectInstance(MobEffects.GLOWING, this.duration, 0), this.getEffectSource());
		entity.addEffect(new Potion(PotionEffect.GLOWING, 0, DEFAULT_DURATION));
	}
	
	@Override
	protected SoundEvent getDefaultSound() {
		return SoundEvent.of("minecraft:entity.spectral_arrow.hit", null);
	}
}
