package io.github.togar2.pvp.potion.item;

import io.github.togar2.pvp.utils.PotionFlags;
import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.potion.PotionType;

import java.util.EnumMap;
import java.util.Map;

public class CombatPotionTypes {
	private static final Map<PotionType, CombatPotionType> POTION_EFFECTS = new java.util.HashMap<>();
	
	public static CombatPotionType get(PotionType potionType) {
		return POTION_EFFECTS.get(potionType);
	}
	
	public static void register(CombatPotionType... potionTypes) {
		for (CombatPotionType potionType : potionTypes) {
			POTION_EFFECTS.put(potionType.getPotionType(), potionType);
		}
	}
	
	public static void registerAll() {
		register(
				new CombatPotionType(PotionType.STRONG_LEAPING, new Potion(PotionEffect.JUMP_BOOST, (byte) 1, 1800, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.LONG_FIRE_RESISTANCE, new Potion(PotionEffect.FIRE_RESISTANCE, (byte) 0, 9600, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.STRONG_SWIFTNESS, new Potion(PotionEffect.SPEED, (byte) 1, 1800, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.STRONG_HEALING, new Potion(PotionEffect.INSTANT_HEALTH, (byte) 1, 1, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.STRONG_REGENERATION, new Potion(PotionEffect.REGENERATION, (byte) 1, 450, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.STRONG_STRENGTH, new Potion(PotionEffect.STRENGTH, (byte) 1, 1800, PotionFlags.defaultFlags())),
				new CombatPotionType(PotionType.SLOW_FALLING, new Potion(PotionEffect.SLOW_FALLING, (byte) 0, 1800, PotionFlags.defaultFlags()))
		);
	}
}
