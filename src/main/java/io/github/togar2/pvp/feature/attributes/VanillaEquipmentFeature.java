package io.github.togar2.pvp.feature.attributes;

import io.github.togar2.pvp.enums.ArmorMaterial;
import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.utils.CombatVersion;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.EquipmentSlotGroup;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.EntityEquipEvent;
import net.minestom.server.event.player.PlayerChangeHeldSlotEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;

/**
 * Vanilla implementation of {@link EquipmentFeature}
 */
public class VanillaEquipmentFeature implements EquipmentFeature, RegistrableFeature {
	public static final DefinedFeature<VanillaEquipmentFeature> DEFINED = new DefinedFeature<>(
			FeatureType.EQUIPMENT, VanillaEquipmentFeature::new,
			FeatureType.VERSION
	);
	
	private final FeatureConfiguration configuration;
	
	//TODO this probably shouldn't work this way
	// We probably want to store all the tools & armor separately per DataFeature
	private CombatVersion version;
	
	public VanillaEquipmentFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.version = configuration.get(FeatureType.VERSION);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EntityEquipEvent.class, this::onEquip);
		node.addListener(PlayerChangeHeldSlotEvent.class, event -> {
			LivingEntity entity = event.getPlayer();
			ItemStack newItem = event.getPlayer().getInventory().getItemStack(event.getNewSlot());
			updateEquipmentAttributes(entity, entity.getEquipment(EquipmentSlot.MAIN_HAND), newItem, EquipmentSlot.MAIN_HAND);
		});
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
			updateEquipmentAttributes(entity, entity.getEquipment(slot), event.getEquippedItem(), slot);
		} else if (slot.isHand()) {
			updateEquipmentAttributes(entity, entity.getEquipment(slot), event.getEquippedItem(), slot);
		}
	}

	private void updateEquipmentAttributes(LivingEntity entity, ItemStack oldStack, ItemStack newStack, EquipmentSlot slot) {
		if (version.modern()) {
			applyComponentAttributes(entity, oldStack, slot, false);
			applyComponentAttributes(entity, newStack, slot, true);
			return;
		}

		if (slot.isArmor()) {
			ArmorMaterial.updateEquipmentAttributes(entity, oldStack, newStack, slot, version);
		} else if (slot.isHand()) {
			Tool.updateEquipmentAttributes(entity, oldStack, newStack, slot, version);
		}
	}

	private static void applyComponentAttributes(LivingEntity entity, ItemStack stack, EquipmentSlot slot, boolean add) {
		var attributes = stack.get(DataComponents.ATTRIBUTE_MODIFIERS);
		if (attributes == null) return;

		for (var entry : attributes.modifiers()) {
			EquipmentSlotGroup group = entry.slot();
			if (!group.contains(slot)) continue;

			var attribute = entity.getAttribute(entry.attribute());
			if (add) {
				attribute.addModifier(entry.modifier());
			} else {
				attribute.removeModifier(entry.modifier().id());
			}
		}
	}
}
