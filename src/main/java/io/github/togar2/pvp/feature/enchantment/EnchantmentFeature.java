package io.github.togar2.pvp.feature.enchantment;

import io.github.togar2.pvp.feature.CombatFeature;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

/**
 * Combat feature which manages enchantments.
 * <p>
 * It contains methods which other features depend on,
 * such as methods for the protection amount of armor enchantments and the attack damage amount of weapon enchantments.
 */
public interface EnchantmentFeature extends CombatFeature {
	EnchantmentFeature NO_OP = new EnchantmentFeature() {
		@Override
		public int getEquipmentLevel(LivingEntity entity, RegistryKey<Enchantment> enchantment) {
			return 0;
		}
		
		@Override
		public int getProtectionAmount(LivingEntity entity, DamageType damageType) {
			return 0;
		}
		
		@Override
		public float getAttackDamage(ItemStack stack) {
			return 0;
		}
		
		@Override
		public double getExplosionKnockback(LivingEntity entity, double strength) {
			return strength;
		}
		
		@Override
		public int getKnockback(LivingEntity entity) {
			return 0;
		}
		
		@Override
		public int getSweeping(LivingEntity entity) {
			return 0;
		}
		
		@Override
		public int getFireAspect(LivingEntity entity) {
			return 0;
		}
		
		@Override
		public boolean shouldUnbreakingPreventDamage(ItemStack stack) {
			return false;
		}
		
	};
	
	/**
	 * Gets the highest level of en enchantment on an entity's equipment.
	 *
	 * @param entity the entity for which to determine the equipment level
	 * @param enchantment the enchantment for which to determine the equipment level
	 * @return the equipment level
	 */
	int getEquipmentLevel(LivingEntity entity, RegistryKey<Enchantment> enchantment);
	
	int getProtectionAmount(LivingEntity entity, DamageType damageType);
	
	float getAttackDamage(ItemStack stack);
	
	double getExplosionKnockback(LivingEntity entity, double strength);
	
	int getKnockback(LivingEntity entity);
	
	int getSweeping(LivingEntity entity);
	
	int getFireAspect(LivingEntity entity);
	
	boolean shouldUnbreakingPreventDamage(ItemStack stack);
}
