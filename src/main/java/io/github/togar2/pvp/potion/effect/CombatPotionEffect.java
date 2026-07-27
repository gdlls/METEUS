package io.github.togar2.pvp.potion.effect;

import io.github.togar2.pvp.feature.food.ExhaustionFeature;
import io.github.togar2.pvp.feature.food.FoodFeature;
import net.kyori.adventure.key.Key;
import net.minestom.server.color.AlphaColor;
import net.minestom.server.color.Color;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeInstance;
import net.minestom.server.entity.attribute.AttributeModifier;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.particle.Particle;
import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionEffect;
import org.jetbrains.annotations.Nullable;

import java.util.HashMap;
import java.util.Map;
import java.util.function.Function;

public class CombatPotionEffect {
	public static int getInstantHealthAmount(int amplifier, double proximity) {
		return (int) (proximity * (4 << amplifier) + 0.5D);
	}
	public static int regenerationIntervalForAmplifier(int amplifier) {
		return 50 >> amplifier;
	}
	private final Map<Attribute, AttributeModifier> attributeModifiers = new HashMap<>();
	private final PotionEffect potionEffect;
	private final Function<Potion, Particle> particleSupplier;
	
	public CombatPotionEffect(PotionEffect potionEffect) {
		this.potionEffect = potionEffect;
		this.particleSupplier = potion -> {
			int alpha = potion.isAmbient() ? 38 : 255;
			return Particle.ENTITY_EFFECT.withColor(new AlphaColor(alpha, new Color(potion.effect().registry().color())));
		};
	}
	
	public CombatPotionEffect(PotionEffect potionEffect, Function<Potion, Particle> particleSupplier) {
		this.potionEffect = potionEffect;
		this.particleSupplier = particleSupplier;
	}
	
	public PotionEffect getPotionEffect() {
		return potionEffect;
	}
	
	public Particle getParticle(Potion potion) {
		return particleSupplier.apply(potion);
	}
	
	public CombatPotionEffect addAttributeModifier(Attribute attribute, Key id,
	                                               double amount, AttributeOperation operation) {
		attributeModifiers.put(attribute, new AttributeModifier(id, amount, operation));
		return this;
	}
	
	public void applyUpdateEffect(LivingEntity entity, int amplifier,
	                              ExhaustionFeature exhaustionFeature, FoodFeature foodFeature) {
		if (potionEffect == PotionEffect.REGENERATION) {
			if (entity.getHealth() < entity.getAttributeValue(Attribute.MAX_HEALTH)) {
				entity.setHealth(entity.getHealth() + 1);
			}
			return;
		}
		
		if (potionEffect == PotionEffect.INSTANT_HEALTH) {
			entity.setHealth(entity.getHealth() + (float) Math.max(4 << amplifier, 0));
		}
	}
	
	public void applyInstantEffect(@Nullable Entity source, @Nullable Entity attacker, LivingEntity target,
	                               int amplifier, double proximity, ExhaustionFeature exhaustionFeature, FoodFeature foodFeature) {
		if (potionEffect != PotionEffect.INSTANT_HEALTH) {
			applyUpdateEffect(target, amplifier, exhaustionFeature, foodFeature);
			return;
		}
		
		int amount = getInstantHealthAmount(amplifier, proximity);
		target.setHealth(target.getHealth() + (float) amount);
	}
	
	public boolean canApplyUpdateEffect(int duration, int amplifier) {
		if (isInstant()) return duration >= 1;
		
		if (potionEffect == PotionEffect.REGENERATION) {
			int applyInterval = 50 >> amplifier;
			if (applyInterval <= 0) return true;
			return duration % applyInterval == 0;
		}
		return false;
	}
	
	public boolean isInstant() {
		return potionEffect.registry().isInstantaneous();
	}
	
	public void onApplied(LivingEntity entity, int amplifier) {
		attributeModifiers.forEach((attribute, modifier) -> {
			AttributeInstance instance = entity.getAttribute(attribute);
			instance.removeModifier(modifier);
			instance.addModifier(new AttributeModifier(modifier.id(), adjustModifierAmount(amplifier, modifier), modifier.operation()));
		});
	}
	
	public void onRemoved(LivingEntity entity, int amplifier) {
		attributeModifiers.forEach((attribute, modifier) ->
				entity.getAttribute(attribute).removeModifier(modifier));
	}

	public void onStarted(LivingEntity entity, int amplifier) {
	}

	public void onAttributesChanged(LivingEntity entity) {
	}
	
	private double adjustModifierAmount(int amplifier, AttributeModifier modifier) {
		return modifier.amount() * (amplifier + 1);
	}
}
