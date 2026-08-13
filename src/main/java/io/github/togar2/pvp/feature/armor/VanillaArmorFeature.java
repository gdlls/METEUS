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
import net.minestom.server.registry.RegistryKey;
import org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine;

/**
 * Vanilla implementation of {@link ArmorFeature}
 * Delegates to VanillaCombatEngine for parity with melee path.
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
	
	/**
	 * Extended 4-arg version used by VanillaDamageFeature (instanceof check).
	 * Delegates to VanillaCombatEngine for single source of truth.
	 */
	public float getDamageWithProtection(LivingEntity entity, DamageType type, float amount, int breachLevel) {
		// Delegate to VanillaCombatEngine for single source of truth
		// vanilla 1.21.11 (LivingEntity.hurtServer:1246-1258): 갑옷/강인도 감소는
		// bypasses_armor 태그가 아닐 때만 적용된다 (fall/ender_pearl/on_fire/magic/
		// wither/drown/freeze/starve 등은 갑옷을 우회). 이전에는 이 가드가 없어
		// 갑옷이 낙하/상태이상 피해까지 줄여 바닐라보다 방어가 강했다.
		RegistryKey<DamageType> typeKey = MinecraftServer.getDamageTypeRegistry().getKey(type);
		DamageTypeInfo typeInfo = DamageTypeInfo.of(typeKey);
		net.minestom.server.entity.damage.Damage source = new net.minestom.server.entity.damage.Damage(typeKey, null, null, null, amount);
		
		// Step 1: Armor + toughness + breach
		if (!typeInfo.bypassesArmor()) {
			amount = VanillaCombatEngine.getDamageAfterArmorAbsorb(amount,
					(float) entity.getAttributeValue(Attribute.ARMOR),
					(float) entity.getAttributeValue(Attribute.ARMOR_TOUGHNESS),
					breachLevel);
			if (amount <= 0.0F) return 0.0F;
		}
		
		// Step 2: Resistance effect — vanilla 1.21.11 (LivingEntity.modifyAppliedDamage:
		// 1825-1857): bypasses_effects(starve)면 전부 건너뛰고, 저항은
		// bypasses_resistance(out_of_world/generic_kill)도 건너뛴다.
		if (!DamageTypeInfo.bypassesEffects(typeKey)
				&& !DamageTypeInfo.bypassesResistance(typeKey)) {
			amount = VanillaCombatEngine.applyResistanceEffect(entity, amount);
			if (amount <= 0.0F) return 0.0F;
		}
		
		// Step 3: Enchantment protection EPF — bypasses_effects(starve)와
		// bypasses_enchantments(sonic_boom) 모두 건너뛴다. getEnchantmentProtectionFactor가
		// 내부에서 bypasses_invulnerability(보이드)도 차단한다.
		if (!DamageTypeInfo.bypassesEffects(typeKey)
				&& !DamageTypeInfo.bypassesEnchantments(typeKey)) {
			float epf = VanillaCombatEngine.getEnchantmentProtectionFactor(entity, source);
			if (epf > 0.0F) {
				amount = VanillaCombatEngine.getDamageAfterMagicAbsorb(amount, epf);
			}
		}
		return amount;
	}
	
	// Legacy methods kept for any external callers (unused internally)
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