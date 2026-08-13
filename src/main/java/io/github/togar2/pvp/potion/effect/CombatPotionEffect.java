package io.github.togar2.pvp.potion.effect;

import io.github.togar2.pvp.enchantment.enchantments.DamageEnchantment;
import io.github.togar2.pvp.feature.food.ExhaustionFeature;
import io.github.togar2.pvp.feature.food.FoodFeature;
import net.kyori.adventure.key.Key;
import net.minestom.server.color.AlphaColor;
import net.minestom.server.color.Color;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeInstance;
import net.minestom.server.entity.attribute.AttributeModifier;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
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
			// vanilla RegenerationMobEffect: 50 >> amp 틱마다 최대 체력 이하일 때만 1.0 회복
			if (entity.getHealth() < entity.getAttributeValue(Attribute.MAX_HEALTH)) {
				entity.setHealth(entity.getHealth() + 1);
			}
			return;
		}
		
		if (potionEffect == PotionEffect.POISON) {
			// vanilla PoisonMobEffect: 체력 > 1.0일 때만 1.0 마법 피해 (25 >> amp 틱마다)
			if (entity.getHealth() > 1.0F) {
				entity.damage(new Damage(DamageType.MAGIC, null, null, null, 1.0F));
			}
			return;
		}
		
		if (potionEffect == PotionEffect.WITHER) {
			// vanilla WitherMobEffect: 40 >> amp 틱마다 1.0 위더 피해 (체력 1 이하여도 유지)
			entity.damage(new Damage(DamageType.WITHER, null, null, null, 1.0F));
			return;
		}
		
		if (potionEffect == PotionEffect.HUNGER) {
			// vanilla HungerMobEffect: 매 틱 0.005 × (amp+1) 배고픔 소모 (Player만)
			if (entity instanceof Player player) {
				exhaustionFeature.applyHungerEffect(player, amplifier);
			}
			return;
		}
		
		if (potionEffect == PotionEffect.LEVITATION) {
			// 이동 속도는 CombatPlayerImpl이 처리
			return;
		}
	}
	
	public void applyInstantEffect(@Nullable Entity source, @Nullable Entity attacker, LivingEntity target,
	                               int amplifier, double proximity, ExhaustionFeature exhaustionFeature, FoodFeature foodFeature) {
		if (potionEffect == PotionEffect.SATURATION) {
			// vanilla SaturationMobEffect: eat(amp + 1, 1.0)
			if (target instanceof Player player) {
				foodFeature.applySaturationEffect(player, amplifier);
			}
			return;
		}
		
		if (potionEffect == PotionEffect.INSTANT_HEALTH || potionEffect == PotionEffect.INSTANT_DAMAGE) {
			// vanilla HealOrHarmMobEffect: isInvertedHealAndHarm(언데드)면 치유/피해가 반전
			boolean harm = potionEffect == PotionEffect.INSTANT_DAMAGE;
			boolean inverted = DamageEnchantment.isUndead(target);
			if (harm != inverted) {
				int amount = (int) (proximity * (6 << amplifier) + 0.5);
				target.damage(new Damage(source != null ? DamageType.INDIRECT_MAGIC : DamageType.MAGIC, source, attacker, null, amount));
			} else {
				int amount = (int) (proximity * (4 << amplifier) + 0.5);
				target.setHealth(target.getHealth() + (float) amount);
			}
			return;
		}
		
		applyUpdateEffect(target, amplifier, exhaustionFeature, foodFeature);
	}
	
	public boolean canApplyUpdateEffect(int duration, int amplifier) {
		if (isInstant()) return false;
		
		if (potionEffect == PotionEffect.REGENERATION) {
			int applyInterval = 50 >> amplifier;
			if (applyInterval <= 0) return true;
			return duration % applyInterval == 0;
		}
		if (potionEffect == PotionEffect.POISON) {
			int applyInterval = 25 >> amplifier;
			if (applyInterval <= 0) return true;
			return duration % applyInterval == 0;
		}
		if (potionEffect == PotionEffect.WITHER) {
			int applyInterval = 40 >> amplifier;
			if (applyInterval <= 0) return true;
			return duration % applyInterval == 0;
		}
		if (potionEffect == PotionEffect.HUNGER) {
			return true;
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
