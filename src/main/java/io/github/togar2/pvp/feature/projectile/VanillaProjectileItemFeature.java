package io.github.togar2.pvp.feature.projectile;

import java.util.function.Predicate;

import org.jetbrains.annotations.Nullable;

import io.github.togar2.pvp.entity.projectile.Arrow;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerHand;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.utils.inventory.PlayerInventoryUtils;

/**
 * Vanilla implementation of {@link ProjectileItemFeature}
 */
public class VanillaProjectileItemFeature implements ProjectileItemFeature {
	public static final DefinedFeature<VanillaProjectileItemFeature> DEFINED = new DefinedFeature<>(
			FeatureType.PROJECTILE_ITEM, configuration -> new VanillaProjectileItemFeature()
	);
	
	public static final Predicate<ItemStack> ARROW_PREDICATE = stack ->
			stack.material() == Material.ARROW
					|| stack.material() == Material.TIPPED_ARROW
					|| stack.material() == Material.SPECTRAL_ARROW;
	
	// Vanilla 1.21.11: fireworks are supported only from the held hands (CrossbowItem.getSupportedHeldProjectiles),
	// never from the inventory (getAllSupportedProjectiles is arrow-only).
	public static final Predicate<ItemStack> CROSSBOW_HELD_PREDICATE = stack ->
			ARROW_PREDICATE.test(stack) || stack.material() == Material.FIREWORK_ROCKET;
	
	@Override
	public @Nullable ProjectileItem getBowProjectile(Player player) {
		return getProjectile(player, ARROW_PREDICATE, ARROW_PREDICATE);
	}
	
	@Override
	public @Nullable ProjectileItem getCrossbowProjectile(Player player) {
		return getProjectile(player, CROSSBOW_HELD_PREDICATE, ARROW_PREDICATE);
	}
	
	public static @Nullable ProjectileItem getProjectile(Player player, Predicate<ItemStack> heldSupportedPredicate,
	                                                     Predicate<ItemStack> allSupportedPredicate) {
		ProjectileItem held = getHeldItem(player, heldSupportedPredicate);
		if (held != null) return held;
		
		ItemStack[] itemStacks = player.getInventory().getItemStacks();
		for (int i = 0; i < itemStacks.length; i++) {
			ItemStack stack = itemStacks[i];
			if (stack == null || stack.isAir()) continue;
			if (allSupportedPredicate.test(stack)) return new ProjectileItem(i, stack);
		}
		
		if (player.getGameMode() == GameMode.CREATIVE) {
			return new ProjectileItem(-1, Arrow.DEFAULT_ARROW);
		} else {
			return null;
		}
	}

	public static @Nullable ProjectileItem getProjectile(ItemStack offhandItem, ItemStack heldItem, int selectedSlot,
	                                                     ItemStack[] inventory, GameMode gameMode,
	                                                     Predicate<ItemStack> heldSupportedPredicate,
	                                                     Predicate<ItemStack> allSupportedPredicate) {
		if (offhandItem != null && heldSupportedPredicate.test(offhandItem)) {
			return new ProjectileItem(PlayerInventoryUtils.OFFHAND_SLOT, offhandItem);
		}
		if (heldItem != null && heldSupportedPredicate.test(heldItem)) {
			return new ProjectileItem(selectedSlot, heldItem);
		}
		for (int slot = 0; slot < inventory.length; slot++) {
			ItemStack stack = inventory[slot];
			if (stack != null && !stack.isAir() && allSupportedPredicate.test(stack)) {
				return new ProjectileItem(slot, stack);
			}
		}
		return gameMode == GameMode.CREATIVE
				? new ProjectileItem(-1, Arrow.DEFAULT_ARROW)
				: null;
	}
	
	private static @Nullable ProjectileItem getHeldItem(Player player, Predicate<ItemStack> predicate) {
		ItemStack stack = player.getItemInHand(PlayerHand.OFF);
		if (predicate.test(stack)) return new ProjectileItem(PlayerInventoryUtils.OFFHAND_SLOT, stack);
		
		stack = player.getItemInHand(PlayerHand.MAIN);
		if (predicate.test(stack)) return new ProjectileItem(player.getHeldSlot(), stack);
		
		return null;
	}
}
