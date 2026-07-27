package io.github.togar2.pvp.potion.effect;

import net.kyori.adventure.key.Key;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.potion.PotionEffect;

import java.util.HashMap;
import java.util.Map;

public class CombatPotionEffects {
	private static final Map<PotionEffect, CombatPotionEffect> POTION_EFFECTS = new HashMap<>();
	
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
				new CombatPotionEffect(PotionEffect.STRENGTH).addAttributeModifier(Attribute.ATTACK_DAMAGE, Key.key("minecraft:effect.strength"), 3.0, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.INSTANT_HEALTH),
				new CombatPotionEffect(PotionEffect.JUMP_BOOST).addAttributeModifier(Attribute.SAFE_FALL_DISTANCE, Key.key("minecraft:effect.jump_boost"), 1.0, AttributeOperation.ADD_VALUE)
						.addAttributeModifier(Attribute.JUMP_STRENGTH, Key.key("minecraft:effect.jump_boost"), 0.1, AttributeOperation.ADD_VALUE),
				new CombatPotionEffect(PotionEffect.REGENERATION),
				new CombatPotionEffect(PotionEffect.FIRE_RESISTANCE),
				new AbsorptionPotionEffect(),
				new CombatPotionEffect(PotionEffect.SLOW_FALLING)
		);
	}
}
