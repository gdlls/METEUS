package io.github.togar2.pvp.potion.item;

import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionType;

import java.util.List;

public class CombatPotionType {
	private final PotionType potionType;
	private final List<Potion> effects;
	
	public CombatPotionType(PotionType potionType, Potion... effects) {
		this.potionType = potionType;
		this.effects = List.of(effects);
	}
	
	public PotionType getPotionType() {
		return potionType;
	}
	
	public List<Potion> getEffects() {
		return effects;
	}
}
