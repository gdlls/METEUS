package io.github.togar2.pvp.enums;

import net.minestom.server.item.Material;

import java.util.Set;

/**
 * Marker for the diamond and netherite armor supplied by the server's kits.
 */
public final class ArmorMaterial {
    private static final ArmorMaterial INSTANCE = new ArmorMaterial();
    private static final Set<Material> KIT_ARMOR = Set.of(
            Material.DIAMOND_HELMET, Material.DIAMOND_CHESTPLATE,
            Material.DIAMOND_LEGGINGS, Material.DIAMOND_BOOTS,
            Material.NETHERITE_HELMET, Material.NETHERITE_CHESTPLATE,
            Material.NETHERITE_LEGGINGS, Material.NETHERITE_BOOTS
    );

    private ArmorMaterial() {
    }

    public static ArmorMaterial fromMaterial(Material material) {
        return KIT_ARMOR.contains(material) ? INSTANCE : null;
    }
}
