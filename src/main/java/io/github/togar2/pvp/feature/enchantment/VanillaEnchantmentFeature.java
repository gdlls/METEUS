package io.github.togar2.pvp.feature.enchantment;

import io.github.togar2.pvp.enchantment.CombatEnchantment;
import io.github.togar2.pvp.enchantment.CombatEnchantments;
import io.github.togar2.pvp.enums.ArmorMaterial;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.component.EnchantmentList;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

import java.util.*;
import java.util.concurrent.ThreadLocalRandom;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.BiConsumer;

import org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine;

/**
 * Vanilla implementation of {@link EnchantmentFeature}
 * <p>
 * Utilizes the enchantment classes in the {@link io.github.togar2.pvp.enchantment} package.
 * Delegates EPF calculation to VanillaCombatEngine for parity with melee path.
 */
public class VanillaEnchantmentFeature implements EnchantmentFeature, RegistrableFeature {
	public static boolean shouldUnbreakingPreventDamage(int level, boolean armor, Random random) {
		if (level <= 0) return false;

		// 1.21.11's data-driven UNBREAKING enchantment removes each pending
		// durability point using a binomial probability. Armor deliberately has
		// a lower prevention chance than other items.
		float preventionChance = armor
				? (2.0F * level) / (5.0F * (level + 1))
				: (float) level / (level + 1);
		return random.nextFloat() < preventionChance;
	}

	public static double calculateExplosionKnockback(double strength, double baseResistance, int blastProtectionLevel) {
		double resistance = Math.min(1.0, Math.max(0.0, baseResistance + blastProtectionLevel * 0.15));
		return strength * (1.0 - resistance);
	}

	public static final DefinedFeature<VanillaEnchantmentFeature> DEFINED = new DefinedFeature<>(
			FeatureType.ENCHANTMENT, VanillaEnchantmentFeature::new,
			CombatEnchantments.getAllFeatureDependencies()
	);
	
	private final FeatureConfiguration configuration;
	
	public VanillaEnchantmentFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
	}
	
	public static void forEachEnchantment(Iterable<ItemStack> stacks, BiConsumer<CombatEnchantment, Integer> consumer) {
		for (ItemStack itemStack : stacks) {
			EnchantmentList enchantmentList = itemStack.get(DataComponents.ENCHANTMENTS);
			Set<RegistryKey<Enchantment>> enchantments = enchantmentList.enchantments().keySet();
			
			for (RegistryKey<Enchantment> enchantment : enchantments) {
				CombatEnchantment combatEnchantment = CombatEnchantments.get(enchantment);
				if (combatEnchantment != null) {
					consumer.accept(combatEnchantment, enchantmentList.level(enchantment));
				}
			}
		}
	}
	
	@Override
	public int getEquipmentLevel(LivingEntity entity, RegistryKey<Enchantment> enchantment) {
		Iterator<ItemStack> iterator = CombatEnchantments.get(enchantment).getEquipment(entity).values().iterator();
		
		int total = 0;
		while (iterator.hasNext()) {
			ItemStack itemStack = iterator.next();
			total += itemStack.get(DataComponents.ENCHANTMENTS).level(enchantment);
		}
		
		return total;
	}
	
	@Override
	public int getProtectionAmount(LivingEntity entity, DamageType damageType) {
		// Delegate to VanillaCombatEngine for single source of truth (EPF calculation)
		RegistryKey<DamageType> typeKey = MinecraftServer.getDamageTypeRegistry().getKey(damageType);
		var source = new net.minestom.server.entity.damage.Damage(typeKey, null, null, null, 0);
		float epf = VanillaCombatEngine.getEnchantmentProtectionFactor(entity, source);
		return (int) epf;
	}
	
	@Override
	public float getAttackDamage(ItemStack stack) {
		AtomicReference<Float> result = new AtomicReference<>((float) 0);
		stack.get(DataComponents.ENCHANTMENTS).enchantments().forEach((enchantment, level) -> {
			CombatEnchantment combatEnchantment = CombatEnchantments.get(enchantment);
			if (combatEnchantment != null) {
				result.updateAndGet(v -> v + combatEnchantment.getAttackDamage(level, this, configuration));
			}
		});

		return result.get();
	}
	
	@Override
	public double getExplosionKnockback(LivingEntity entity, double strength) {
		int level = getEquipmentLevel(entity, Enchantment.BLAST_PROTECTION);
		double baseResistance = entity.getAttributeValue(net.minestom.server.entity.attribute.Attribute.EXPLOSION_KNOCKBACK_RESISTANCE);
		return calculateExplosionKnockback(strength, baseResistance, level);
	}
	
	@Override
	public int getKnockback(LivingEntity entity) {
		return getEquipmentLevel(entity, Enchantment.KNOCKBACK);
	}
	
	@Override
	public int getSweeping(LivingEntity entity) {
		return getEquipmentLevel(entity, Enchantment.SWEEPING_EDGE);
	}
	
	@Override
	public int getFireAspect(LivingEntity entity) {
		return getEquipmentLevel(entity, Enchantment.FIRE_ASPECT);
	}
	
	@Override
	public boolean shouldUnbreakingPreventDamage(ItemStack stack) {
		int unbreakingLevel = stack.get(DataComponents.ENCHANTMENTS).level(Enchantment.UNBREAKING);
		return shouldUnbreakingPreventDamage(
				unbreakingLevel,
				ArmorMaterial.fromMaterial(stack.material()) != null,
				ThreadLocalRandom.current()
		);
	}
	
}