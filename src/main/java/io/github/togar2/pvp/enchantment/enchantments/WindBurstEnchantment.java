package io.github.togar2.pvp.enchantment.enchantments;

import io.github.togar2.pvp.enchantment.CombatEnchantment;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.item.enchant.Enchantment;

import java.util.Set;

public class WindBurstEnchantment extends CombatEnchantment {

	public WindBurstEnchantment(EquipmentSlot... slotTypes) {
		super(Enchantment.WIND_BURST, Set.of(), slotTypes);
	}
}
