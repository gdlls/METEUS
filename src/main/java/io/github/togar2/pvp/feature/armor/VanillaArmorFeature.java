package io.github.togar2.pvp.feature.armor;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.potion.TimedPotion;
import net.minestom.server.utils.MathUtils;

/**
 * Vanilla implementation of {@link ArmorFeature}
 */
public class VanillaArmorFeature implements ArmorFeature {
	public static final DefinedFeature<VanillaArmorFeature> DEFINED = new DefinedFeature<>(
			FeatureType.ARMOR, VanillaArmorFeature::new,
			FeatureType.ENCHANTMENT
	);
	
	private final FeatureConfiguration configuration;
	private EnchantmentFeature enchantmentFeature;
	
	public VanillaArmorFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.enchantmentFeature = configuration.get(FeatureType.ENCHANTMENT);
	}
	
	@Override
	public float getDamageWithProtection(LivingEntity entity, DamageType type, float amount) {
		return getDamageWithProtection(entity, type, amount, 0);
	}
	
	public float getDamageWithProtection(LivingEntity entity, DamageType type, float amount, int breachLevel) {
		DamageTypeInfo info = DamageTypeInfo.of(MinecraftServer.getDamageTypeRegistry().getKey(type));
		amount = getDamageWithArmor(entity, info, amount, breachLevel);
		return getDamageWithEnchantments(entity, type, amount);
	}
	
	protected float getDamageWithArmor(LivingEntity entity, DamageTypeInfo typeInfo, float amount, int breachLevel) {
		if (typeInfo.bypassesArmor()) return amount;
		
		double armorValue = entity.getAttributeValue(Attribute.ARMOR);
		double armorToughness = entity.getAttributeValue(Attribute.ARMOR_TOUGHNESS);
		
		return getDamageLeft(
				amount, (float) Math.floor(armorValue),
				(float) armorToughness, breachLevel
		);
	}
	
	protected float getDamageWithEnchantments(LivingEntity entity, DamageType damageType, float amount) {
		var damageTypeKey = MinecraftServer.getDamageTypeRegistry().getKey(damageType);
		if (DamageTypeInfo.bypassesEffects(damageTypeKey)) return amount;
		
		int k;
		TimedPotion effect = entity.getEffect(PotionEffect.RESISTANCE);
		if (effect != null && !DamageTypeInfo.bypassesResistance(damageTypeKey)) {
			k = (effect.potion().amplifier() + 1) * 5;
			int j = 25 - k;
			float f = amount * (float) j;
			amount = Math.max(f / 25, 0);
		}
		
		if (amount <= 0) {
			return 0;
		} else {
			if (DamageTypeInfo.bypassesEnchantments(damageTypeKey)) return amount;
			k = enchantmentFeature.getProtectionAmount(entity, damageType);
			if (k > 0) {
				amount = getDamageAfterProtectionEnchantment(amount, (float) k);
			}
			
			return amount;
		}
	}
	
	protected float getDamageLeft(float damage, float armor, float armorToughness) {
		float f = 2.0f + armorToughness / 4.0f;
		float g = MathUtils.clamp(armor - damage / f, armor * 0.2f, 20.0f);
		return damage * (1.0F - g / 25.0F);
	}
	
	protected float getDamageLeft(float damage, float armor, float armorToughness, int modifiers) {
		float toughnessFactor = 2.0f + armorToughness / 4.0f;
		float effectiveArmor = MathUtils.clamp(
				armor - damage / toughnessFactor,
				armor * 0.2f,
				20.0f
		);
		float reductionRatio = effectiveArmor / 25.0f;
		reductionRatio = MathUtils.clamp(reductionRatio - modifiers * 0.15f, 0.0f, 1.0f);
		return damage * (1.0f - reductionRatio);
	}


	protected float getDamageAfterProtectionEnchantment(float damageDealt, float protection) {
		float f = MathUtils.clamp(protection, 0.0f, 20.0f);
		return damageDealt * (1.0f - f / 25.0f);
	}
}
