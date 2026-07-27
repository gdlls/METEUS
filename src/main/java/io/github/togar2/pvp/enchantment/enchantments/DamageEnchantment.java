package io.github.togar2.pvp.enchantment.enchantments;

import io.github.togar2.pvp.enchantment.CombatEnchantment;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

public class DamageEnchantment extends CombatEnchantment {
	public DamageEnchantment(RegistryKey<Enchantment> enchantment, EquipmentSlot... slotTypes) {
		super(enchantment, slotTypes);
	}
	
	@Override
	public float getAttackDamage(int level, EnchantmentFeature feature, FeatureConfiguration configuration) {
		return level <= 0 ? 0.0F : 1.0F + (float) (level - 1) * 0.5F;
	}
}
