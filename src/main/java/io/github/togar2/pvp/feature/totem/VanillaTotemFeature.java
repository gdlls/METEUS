package io.github.togar2.pvp.feature.totem;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.events.TotemUseEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.food.VanillaFoodFeature;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.PlayerHand;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.component.ConsumeEffect;
import net.minestom.server.item.component.DeathProtection;

import java.util.Random;
import java.util.concurrent.ThreadLocalRandom;

import org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine;

/**
 * Vanilla implementation of {@link TotemFeature}
 * Delegates to VanillaCombatEngine for parity with melee path.
 */
public class VanillaTotemFeature implements TotemFeature {
	public static final DefinedFeature<VanillaTotemFeature> DEFINED = new DefinedFeature<>(
			FeatureType.TOTEM, configuration -> new VanillaTotemFeature()
	);
	
	@Override
	public boolean tryProtect(LivingEntity entity, DamageType type) {
		if (DamageTypeInfo.bypassesInvulnerability(
				MinecraftServer.getDamageTypeRegistry().getKey(type))) return false;
		
		DeathProtection deathProtection = null;
		PlayerHand totemHand = null;
		ItemStack totemStack = null;
		for (PlayerHand hand : PlayerHand.values()) {
			ItemStack stack = entity.getItemInHand(hand);
			if (stack.has(DataComponents.DEATH_PROTECTION) || 
				(stack.material() != null && stack.material().key().asString().equals("minecraft:totem_of_undying"))) {
				TotemUseEvent totemUseEvent = new TotemUseEvent(entity, hand);
				EventDispatcher.call(totemUseEvent);
				
				if (totemUseEvent.isCancelled()) continue;
				
				deathProtection = stack.get(DataComponents.DEATH_PROTECTION);
				totemHand = hand;
				totemStack = stack;
				break;
			}
		}
		
		if (totemStack != null) {
			entity.setItemInHand(totemHand, totemStack.withAmount(totemStack.amount() - 1));
			entity.setHealth(1.0F);
			entity.setTag(VanillaCombatEngine.ABSORPTION, 0.0F);
			entity.clearEffects();
			
			if (deathProtection != null) {
				Random random = ThreadLocalRandom.current();
				for (ConsumeEffect deathEffect : deathProtection.deathEffects()) {
					VanillaFoodFeature.applyConsumeEffect(entity, deathEffect, random);
				}
			} else {
				entity.addEffect(new net.minestom.server.potion.Potion(net.minestom.server.potion.PotionEffect.REGENERATION, (byte) 1, 45 * 20, (byte) 0));
				entity.addEffect(new net.minestom.server.potion.Potion(net.minestom.server.potion.PotionEffect.ABSORPTION, (byte) 1, 5 * 20, (byte) 0));
				entity.addEffect(new net.minestom.server.potion.Potion(net.minestom.server.potion.PotionEffect.FIRE_RESISTANCE, (byte) 0, 40 * 20, (byte) 0));
			}
			
			entity.triggerStatus((byte) 35);
			return true;
		}
		
		return false;
	}
}
