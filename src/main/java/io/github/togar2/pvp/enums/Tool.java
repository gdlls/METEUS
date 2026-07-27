package io.github.togar2.pvp.enums;

import io.github.togar2.pvp.utils.ModifierId;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.item.Material;

/**
 * Reachable 1.21.11 weapon predicates. Attribute values come from the item's
 * data components; legacy hard-coded tool tables are intentionally absent.
 */
public final class Tool {
    private Tool() {
    }

    public static boolean isSword(Material material) {
        return material == Material.DIAMOND_SWORD || material == Material.NETHERITE_SWORD;
    }

    public static boolean isAxe(Material material) {
        return material == Material.DIAMOND_AXE || material == Material.NETHERITE_AXE;
    }

    public static void refreshMainHandAttributes(LivingEntity entity) {
        entity.getAttribute(Attribute.ATTACK_DAMAGE)
                .removeModifier(ModifierId.ATTACK_DAMAGE_MODIFIER_ID);
        entity.getAttribute(Attribute.ATTACK_SPEED)
                .removeModifier(ModifierId.ATTACK_SPEED_MODIFIER_ID);

        var attributes = entity.getItemInMainHand().get(DataComponents.ATTRIBUTE_MODIFIERS);
        if (attributes == null) return;
        for (var entry : attributes.modifiers()) {
            if (entry.slot().contains(EquipmentSlot.MAIN_HAND)) {
                entity.getAttribute(entry.attribute()).addModifier(entry.modifier());
            }
        }
    }
}
