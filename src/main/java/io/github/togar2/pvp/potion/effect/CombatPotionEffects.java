package io.github.togar2.pvp.potion.effect;

import net.kyori.adventure.key.Key;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.potion.PotionEffect;

import java.util.EnumMap;
import java.util.Map;

public class CombatPotionEffects {
	private static final Map<PotionEffect, CombatPotionEffect> POTION_EFFECTS = new java.util.HashMap<>();
	
	public static CombatPotionEffect get(PotionEffect potionEffect) {
		return POTION_EFFECTS.get(potionEffect);
	}
	
	public static void register(CombatPotionEffect... potionEffects) {
		for (CombatPotionEffect potionEffect : potionEffects) {
			POTION_EFFECTS.put(potionEffect.getPotionEffect(), potionEffect);
		}
	}
	
	public static void registerAll() {
		register(
				new CombatPotionEffect(PotionEffect.SPEED).addAttributeModifier(Attribute.MOVEMENT_SPEED, Key.key("minecraft:effect.speed"), 0.2, AttributeOperation.ADD_MULTIPLIED_TOTAL),
				new CombatPotionEffect(PotionEffect.SLOWNESS).addAttributeModifier(Attribute.MOVEMENT_SPEED, Key.key("minecraft:effect.slowness"), -0.15, AttributeOperation.ADD_MULTIPLIED_TOTAL),
				new CombatPotionEffect(PotionEffect.STRENGTH).addAttributeModifier(Attribute.ATTACK_DAMAGE, Key.key("minecraft:effect.strength"), 3.0, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.WEAKNESS).addAttributeModifier(Attribute.ATTACK_DAMAGE, Key.key("minecraft:effect.weakness"), -4.0, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.HEALTH_BOOST).addAttributeModifier(Attribute.MAX_HEALTH, Key.key("minecraft:effect.health_boost"), 4.0, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.INSTANT_HEALTH),
				new CombatPotionEffect(PotionEffect.INSTANT_DAMAGE),
				new CombatPotionEffect(PotionEffect.JUMP_BOOST).addAttributeModifier(Attribute.SAFE_FALL_DISTANCE, Key.key("minecraft:effect.jump_boost"), 1.0, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.REGENERATION),
				new CombatPotionEffect(PotionEffect.RESISTANCE),
				new CombatPotionEffect(PotionEffect.FIRE_RESISTANCE),
				new CombatPotionEffect(PotionEffect.LEVITATION),
				new CombatPotionEffect(PotionEffect.HUNGER),
				new CombatPotionEffect(PotionEffect.SATURATION),
				new CombatPotionEffect(PotionEffect.POISON),
				new CombatPotionEffect(PotionEffect.WITHER),
				new AbsorptionPotionEffect(),
				new CombatPotionEffect(PotionEffect.SLOW_FALLING)
		);
	}
}
