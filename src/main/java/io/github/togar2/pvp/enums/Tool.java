package io.github.togar2.pvp.enums;

import io.github.togar2.pvp.utils.CombatVersion;
import io.github.togar2.pvp.utils.ModifierId;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeModifier;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.jetbrains.annotations.Nullable;

import java.util.HashMap;
import java.util.Map;
import java.util.Objects;

public enum Tool {
	WOODEN_SWORD(ToolMaterial.WOOD, 3, 4.0F, -2.4F, false, true),
	STONE_SWORD(ToolMaterial.STONE, 3, 4.0F, -2.4F, false, true),
	COPPER_SWORD(ToolMaterial.COPPER, 3, 4.0F, -2.4F, false, true),
	IRON_SWORD(ToolMaterial.IRON, 3, 4.0F, -2.4F, false, true),
	DIAMOND_SWORD(ToolMaterial.DIAMOND, 3, 4.0F, -2.4F, false, true),
	GOLDEN_SWORD(ToolMaterial.GOLD, 3, 4.0F, -2.4F, false, true),
	NETHERITE_SWORD(ToolMaterial.NETHERITE, 3, 4.0F, -2.4F, false, true),
	
	WOODEN_SHOVEL(ToolMaterial.WOOD, 1.5F, 1.0F, -3.0F),
	STONE_SHOVEL(ToolMaterial.STONE, 1.5F, 1.0F, -3.0F),
	COPPER_SHOVEL(ToolMaterial.COPPER, 1.5F, 1.0F, -3.0F),
	IRON_SHOVEL(ToolMaterial.IRON, 1.5F, 1.0F, -3.0F),
	DIAMOND_SHOVEL(ToolMaterial.DIAMOND, 1.5F, 1.0F, -3.0F),
	GOLDEN_SHOVEL(ToolMaterial.GOLD, 1.5F, 1.0F, -3.0F),
	NETHERITE_SHOVEL(ToolMaterial.NETHERITE, 1.5F, 1.0F, -3.0F),
	
	WOODEN_PICKAXE(ToolMaterial.WOOD, 1, 2.0F, -2.8F),
	STONE_PICKAXE(ToolMaterial.STONE, 1, 2.0F, -2.8F),
	COPPER_PICKAXE(ToolMaterial.COPPER, 1, 2.0F, -2.8F),
	IRON_PICKAXE(ToolMaterial.IRON, 1, 2.0F, -2.8F),
	DIAMOND_PICKAXE(ToolMaterial.DIAMOND, 1, 2.0F, -2.8F),
	GOLDEN_PICKAXE(ToolMaterial.GOLD, 1, 2.0F, -2.8F),
	NETHERITE_PICKAXE(ToolMaterial.NETHERITE, 1, 2.0F, -2.8F),
	
	WOODEN_AXE(ToolMaterial.WOOD, 6.0F, 3.0F, -3.2F, true, false),
	STONE_AXE(ToolMaterial.STONE, 7.0F, 3.0F, -3.2F, true, false),
	COPPER_AXE(ToolMaterial.COPPER, 7.0F, 3.0F, -3.2F, true, false),
	IRON_AXE(ToolMaterial.IRON, 6.0F, 3.0F, -3.1F, true, false),
	DIAMOND_AXE(ToolMaterial.DIAMOND, 5.0F, 3.0F, -3.0F, true, false),
	GOLDEN_AXE(ToolMaterial.GOLD, 6.0F, 3.0F, -3.0F, true, false),
	NETHERITE_AXE(ToolMaterial.NETHERITE, 5.0F, 3.0F, -3.0F, true, false),
	
	// Attack damage for hoes is negative to disable the ToolMaterial attack damage
	WOODEN_HOE(ToolMaterial.WOOD, 0, 0, -3.0F),
	STONE_HOE(ToolMaterial.STONE, -1, -1, -2.0F),
	COPPER_HOE(ToolMaterial.COPPER, -1, -1, -2.0F),
	IRON_HOE(ToolMaterial.IRON, -2, -2, -1.0F),
	DIAMOND_HOE(ToolMaterial.DIAMOND, -3, -3, 0.0F),
	GOLDEN_HOE(ToolMaterial.GOLD, 0, 0, -3.0F),
	NETHERITE_HOE(ToolMaterial.NETHERITE, -4, -4, 0.0F),
	
	WOODEN_SPEAR(ToolMaterial.WOOD, 0.0F, 0.0F, -2.461538434F),
	STONE_SPEAR(ToolMaterial.STONE, 0.0F, 0.0F, -2.666666627F),
	COPPER_SPEAR(ToolMaterial.COPPER, 0.0F, 0.0F, -2.823529482F),
	IRON_SPEAR(ToolMaterial.IRON, 0.0F, 0.0F, -2.947368383F),
	GOLDEN_SPEAR(ToolMaterial.GOLD, 0.0F, 0.0F, -2.947368383F),
	DIAMOND_SPEAR(ToolMaterial.DIAMOND, 0.0F, 0.0F, -3.047618985F),
	NETHERITE_SPEAR(ToolMaterial.NETHERITE, 0.0F, 0.0F, -3.130434752F),

	// We don't know the legacy attack damage for tridents, since they didn't exist
	// 5.0 seems to be balanced
	TRIDENT(null, 8.0F, 5.0F, -2.9F),
	MACE(null, 5.0F, 5.0F, -3.4F);
	
	private final Material material;
	private boolean isAxe = false;
	private boolean isSword = false;
	
	private final Map<Attribute, AttributeModifier> attributeModifiers = new HashMap<>();
	private final Map<Attribute, AttributeModifier> legacyAttributeModifiers = new HashMap<>();
	
	Tool(@Nullable ToolMaterial toolMaterial, float attackDamage, float legacyAttackDamage, float attackSpeed) {
		float finalAttackDamage = attackDamage + (toolMaterial == null ? 0 : toolMaterial.getAttackDamage());
		float finalLegacyAttackDamage = legacyAttackDamage + (toolMaterial == null ? 0 : toolMaterial.getAttackDamage());
		this.material = Material.fromKey(this.name().toLowerCase());
		
		this.attributeModifiers.put(Attribute.ATTACK_DAMAGE, new AttributeModifier(ModifierId.ATTACK_DAMAGE_MODIFIER_ID, finalAttackDamage, AttributeOperation.ADD_VALUE));
		this.attributeModifiers.put(Attribute.ATTACK_SPEED, new AttributeModifier(ModifierId.ATTACK_SPEED_MODIFIER_ID, attackSpeed, AttributeOperation.ADD_VALUE));
		
		this.legacyAttributeModifiers.put(Attribute.ATTACK_DAMAGE, new AttributeModifier(ModifierId.ATTACK_DAMAGE_MODIFIER_ID, finalLegacyAttackDamage, AttributeOperation.ADD_VALUE));
	}
	
	Tool(@Nullable ToolMaterial toolMaterial, float attackDamage, float legacyAttackDamage, float attackSpeed, boolean isAxe, boolean isSword) {
		this(toolMaterial, attackDamage, legacyAttackDamage, attackSpeed);
		this.isAxe = isAxe;
		this.isSword = isSword;
	}
	
	public static void updateEquipmentAttributes(LivingEntity entity, ItemStack oldStack, ItemStack newStack,
	                                             EquipmentSlot slot, CombatVersion version) {
		if (slot != EquipmentSlot.MAIN_HAND) return;
		
		Tool oldTool = fromMaterial(oldStack.material());
		Tool newTool = fromMaterial(newStack.material());
		
		// Remove attributes from previous tool
		if (oldTool != null && hasDefaultAttributes(oldStack)) {
			entity.getAttribute(Attribute.ATTACK_DAMAGE).removeModifier(ModifierId.ATTACK_DAMAGE_MODIFIER_ID);
			entity.getAttribute(Attribute.ATTACK_SPEED).removeModifier(ModifierId.ATTACK_SPEED_MODIFIER_ID);
		}
		
		// Add attributes from new tool
		if (newTool != null && hasDefaultAttributes(newStack)) {
			(version.legacy() ? newTool.legacyAttributeModifiers : newTool.attributeModifiers).forEach((attribute, modifier) ->
					entity.getAttribute(attribute).addModifier(modifier));
		}
	}

	public static void refreshMainHandAttributes(LivingEntity entity, CombatVersion version) {
		entity.getAttribute(Attribute.ATTACK_DAMAGE).removeModifier(ModifierId.ATTACK_DAMAGE_MODIFIER_ID);
		entity.getAttribute(Attribute.ATTACK_SPEED).removeModifier(ModifierId.ATTACK_SPEED_MODIFIER_ID);

		if (version.modern()) {
			var attributes = entity.getItemInMainHand().get(DataComponents.ATTRIBUTE_MODIFIERS);
			if (attributes != null) {
				for (var entry : attributes.modifiers()) {
					if (entry.slot().contains(EquipmentSlot.MAIN_HAND)) {
						entity.getAttribute(entry.attribute()).addModifier(entry.modifier());
					}
				}
			}
			return;
		}

		Tool tool = fromMaterial(entity.getItemInMainHand().material());
		if (tool != null && hasDefaultAttributes(entity.getItemInMainHand())) {
			(version.legacy() ? tool.legacyAttributeModifiers : tool.attributeModifiers).forEach((attribute, modifier) ->
					entity.getAttribute(attribute).addModifier(modifier));
		}
	}
	
	private static boolean hasDefaultAttributes(ItemStack stack) {
		// When modifiers tag is not empty, default modifiers are not
		return !stack.has(DataComponents.ATTRIBUTE_MODIFIERS)
				|| Objects.requireNonNull(stack.get(DataComponents.ATTRIBUTE_MODIFIERS)).modifiers().isEmpty();
	}
	
	public boolean isAxe() {
		return isAxe;
	}
	
	public boolean isSword() {
		return isSword;
	}
	
	public static Tool fromMaterial(Material material) {
		for (Tool tool : values()) {
			if (tool.material == material) {
				return tool;
			}
		}
		
		return null;
	}
}
