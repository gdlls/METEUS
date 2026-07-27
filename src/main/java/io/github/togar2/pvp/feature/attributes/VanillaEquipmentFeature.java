package io.github.togar2.pvp.feature.attributes;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import net.kyori.adventure.key.Key;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.EquipmentSlotGroup;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeModifier;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.EntityEquipEvent;
import net.minestom.server.event.player.PlayerChangeHeldSlotEvent;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.tag.Tag;

import java.util.EnumMap;
import java.util.Map;

/**
 * Vanilla implementation of {@link EquipmentFeature}
 */
public class VanillaEquipmentFeature implements EquipmentFeature, RegistrableFeature {
	private static final Tag<Map<EquipmentSlot, ItemStack>> LAST_EQUIPMENT =
			Tag.Transient("vanillaLastEquipment");
	private static final EquipmentSlot[] PLAYER_SLOTS = {
			EquipmentSlot.MAIN_HAND, EquipmentSlot.OFF_HAND,
			EquipmentSlot.HELMET, EquipmentSlot.CHESTPLATE,
			EquipmentSlot.LEGGINGS, EquipmentSlot.BOOTS
	};
	private static final Key RESPIRATION_MODIFIER = Key.key("minestom_pvp", "respiration");
	private static final Key AQUA_AFFINITY_MODIFIER = Key.key("minestom_pvp", "aqua_affinity");
	private static final Key DEPTH_STRIDER_MODIFIER = Key.key("minestom_pvp", "depth_strider");
	private static final Key EFFICIENCY_MODIFIER = Key.key("minestom_pvp", "efficiency");

	public static final DefinedFeature<VanillaEquipmentFeature> DEFINED = new DefinedFeature<>(
			FeatureType.EQUIPMENT, VanillaEquipmentFeature::new
	);

	public VanillaEquipmentFeature(FeatureConfiguration configuration) {
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EntityEquipEvent.class, this::onEquip);
		node.addListener(PlayerChangeHeldSlotEvent.class, event -> {
			LivingEntity entity = event.getPlayer();
			ItemStack newItem = event.getPlayer().getInventory().getItemStack(event.getNewSlot());
			entity.updateEquipmentAttributes(
					entity.getEquipment(EquipmentSlot.MAIN_HAND), newItem, EquipmentSlot.MAIN_HAND);
		});
		node.addListener(PlayerTickEvent.class, event -> syncPlayerEquipment(event.getPlayer()));
	}

	private void syncPlayerEquipment(Player player) {
		Map<EquipmentSlot, ItemStack> previous = player.getTag(LAST_EQUIPMENT);
		if (previous == null) {
			previous = new EnumMap<>(EquipmentSlot.class);
			player.setTag(LAST_EQUIPMENT, previous);
		}
		for (EquipmentSlot slot : PLAYER_SLOTS) {
			ItemStack current = player.getEquipment(slot);
			ItemStack old = previous.getOrDefault(slot, ItemStack.AIR);
			if (!old.equals(current)) {
				if (slot == EquipmentSlot.MAIN_HAND && !old.isAir()
						&& old.material() != current.material()) {
					player.setTag(io.github.togar2.pvp.feature.cooldown.VanillaAttackCooldownFeature.LAST_ATTACKED_TICKS,
							player.getAliveTicks());
				}
				player.updateEquipmentAttributes(old, current, slot);
				previous.put(slot, current);
			}
		}
		if (player.isFlyingWithElytra()
				&& player.getEquipment(EquipmentSlot.CHESTPLATE).material() != Material.ELYTRA) {
			player.setFlyingWithElytra(false);
		}
		syncEnchantmentAttributes(player);
	}

	private static void syncEnchantmentAttributes(Player player) {
		int respiration = enchantmentLevel(player.getEquipment(EquipmentSlot.HELMET), Enchantment.RESPIRATION);
		int aquaAffinity = enchantmentLevel(player.getEquipment(EquipmentSlot.HELMET), Enchantment.AQUA_AFFINITY);
		int depthStrider = enchantmentLevel(player.getEquipment(EquipmentSlot.BOOTS), Enchantment.DEPTH_STRIDER);
		int efficiency = enchantmentLevel(player.getEquipment(EquipmentSlot.MAIN_HAND), Enchantment.EFFICIENCY);

		replaceModifier(player, Attribute.OXYGEN_BONUS, RESPIRATION_MODIFIER,
				respiration, AttributeOperation.ADD_VALUE);
		replaceModifier(player, Attribute.SUBMERGED_MINING_SPEED, AQUA_AFFINITY_MODIFIER,
				4.0 * aquaAffinity, AttributeOperation.ADD_MULTIPLIED_TOTAL);
		replaceModifier(player, Attribute.WATER_MOVEMENT_EFFICIENCY, DEPTH_STRIDER_MODIFIER,
				depthStrider * 0.33333334D, AttributeOperation.ADD_VALUE);
		replaceModifier(player, Attribute.MINING_EFFICIENCY, EFFICIENCY_MODIFIER,
				efficiency <= 0 ? 0.0 : efficiency * efficiency + 1.0, AttributeOperation.ADD_VALUE);
	}

	private static int enchantmentLevel(ItemStack stack,
			net.minestom.server.registry.RegistryKey<net.minestom.server.item.enchant.Enchantment> enchantment) {
		var enchantments = stack.get(DataComponents.ENCHANTMENTS);
		return enchantments == null ? 0 : enchantments.level(enchantment);
	}

	private static void replaceModifier(LivingEntity entity, Attribute attribute, Key id,
			double amount, AttributeOperation operation) {
		var instance = entity.getAttribute(attribute);
		instance.removeModifier(id);
		if (amount != 0.0) instance.addModifier(new AttributeModifier(id, amount, operation));
	}
	
	protected void onEquip(EntityEquipEvent event) {
		if (!(event.getEntity() instanceof LivingEntity entity)) return;
		
		EquipmentSlot slot = event.getSlot();
		if (slot.isArmor()) {
			if (slot == EquipmentSlot.CHESTPLATE && entity instanceof Player player
					&& event.getEquippedItem().material() != Material.ELYTRA
					&& player.isFlyingWithElytra()) {
				player.setFlyingWithElytra(false);
			}
			entity.updateEquipmentAttributes(entity.getEquipment(slot), event.getEquippedItem(), slot);
		} else if (slot.isHand()) {
			entity.updateEquipmentAttributes(entity.getEquipment(slot), event.getEquippedItem(), slot);
		}
	}
	
}
