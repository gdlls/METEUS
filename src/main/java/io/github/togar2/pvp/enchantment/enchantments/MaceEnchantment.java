package io.github.togar2.pvp.enchantment.enchantments;

import io.github.togar2.pvp.enchantment.CombatEnchantment;
import io.github.togar2.pvp.enchantment.EntityGroup;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

import java.util.Set;

public class MaceEnchantment extends CombatEnchantment {
	private final Type type;

	public MaceEnchantment(RegistryKey<Enchantment> enchantment, Type type, EquipmentSlot... slotTypes) {
		super(enchantment, Set.of(), slotTypes);
		this.type = type;
	}

	@Override
	public float getAttackDamage(int level, EntityGroup group,
	                             EnchantmentFeature feature, FeatureConfiguration configuration) {
		// Breach ignores armor (handled in damage calculation)
		// Density increases smash attack damage (per block fallen)
		return 0.0F; // These effects are handled elsewhere
	}

	public Type getType() {
		return type;
	}

	public enum Type {
		DENSITY, BREACH
	}
}
