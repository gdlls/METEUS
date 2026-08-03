package io.github.togar2.pvp.enchantment;

import io.github.togar2.pvp.enchantment.enchantments.DamageEnchantment;
import io.github.togar2.pvp.enchantment.enchantments.ProtectionEnchantment;
import io.github.togar2.pvp.feature.FeatureType;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

public class CombatEnchantments {
	private static final Map<RegistryKey<Enchantment>, CombatEnchantment> ENCHANTMENTS = new HashMap<>();
	
	public static CombatEnchantment get(RegistryKey<Enchantment> enchantment) {
		return ENCHANTMENTS.get(enchantment);
	}
	
	public static void register(CombatEnchantment... enchantments) {
		for (CombatEnchantment enchantment : enchantments) {
			ENCHANTMENTS.put(enchantment.getEnchantment(), enchantment);
		}
	}
	
	public static FeatureType<?>[] getAllFeatureDependencies() {
		Set<FeatureType<?>> features = new HashSet<>();
		
		for (CombatEnchantment enchantment : ENCHANTMENTS.values()) {
			features.addAll(enchantment.getDependencies());
		}
		
		return features.toArray(FeatureType[]::new);
	}
	
	private static boolean registered = false;
	
	static {
		registerAll();
	}
	
	public static void registerAll() {
		if (registered) return;
		registered = true;
		
		EquipmentSlot[] ALL_ARMOR_SLOTS = EquipmentSlot.armors().toArray(EquipmentSlot[]::new);
		
		register(
				new ProtectionEnchantment(Enchantment.PROTECTION, ProtectionEnchantment.Type.ALL, ALL_ARMOR_SLOTS),
				new ProtectionEnchantment(Enchantment.FEATHER_FALLING, ProtectionEnchantment.Type.FALL, ALL_ARMOR_SLOTS),
				new ProtectionEnchantment(Enchantment.BLAST_PROTECTION, ProtectionEnchantment.Type.EXPLOSION, ALL_ARMOR_SLOTS),
				new ProtectionEnchantment(Enchantment.PROJECTILE_PROTECTION, ProtectionEnchantment.Type.PROJECTILE, ALL_ARMOR_SLOTS),
				new ProtectionEnchantment(Enchantment.FIRE_PROTECTION, ProtectionEnchantment.Type.FIRE, ALL_ARMOR_SLOTS),
				new CombatEnchantment(Enchantment.RESPIRATION, ALL_ARMOR_SLOTS),
				new CombatEnchantment(Enchantment.AQUA_AFFINITY, ALL_ARMOR_SLOTS),
				new CombatEnchantment(Enchantment.DEPTH_STRIDER, ALL_ARMOR_SLOTS),
				new CombatEnchantment(Enchantment.SOUL_SPEED, EquipmentSlot.BOOTS),
				// 31-1 fix: Smite와 Bane of Arthropods가 등록되지 않아 보너스 데미지가
				// 0으로 계산됐던 버그. vanilla 1.21.11과 정확히 일치하도록 추가.
				new DamageEnchantment(Enchantment.SHARPNESS, DamageEnchantment.Bonus.SHARPNESS, EquipmentSlot.MAIN_HAND),
				new DamageEnchantment(Enchantment.SMITE, DamageEnchantment.Bonus.SMITE, EquipmentSlot.MAIN_HAND),
				new DamageEnchantment(Enchantment.BANE_OF_ARTHROPODS, DamageEnchantment.Bonus.BANE_OF_ARTHROPODS, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.KNOCKBACK, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.FIRE_ASPECT, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.SWEEPING_EDGE, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.EFFICIENCY, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.UNBREAKING, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.FORTUNE, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.POWER, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.PUNCH, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.MULTISHOT, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.QUICK_CHARGE, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.PIERCING, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.WIND_BURST, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.DENSITY, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.BREACH, EquipmentSlot.MAIN_HAND),
				new CombatEnchantment(Enchantment.MENDING, EquipmentSlot.values())
		);
	}
}
