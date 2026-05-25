package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.manager.CosmeticManager;

public class CosmeticGUI {
    public static void open(Player player, CosmeticManager cosmeticManager) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("코스메틱 메뉴", NamedTextColor.DARK_GRAY));

        ItemStack flame = ItemStack.builder(Material.FLINT_AND_STEEL)
                .set(DataComponents.CUSTOM_NAME, Component.text("불꽃 파티클", NamedTextColor.RED))
                .build();

        ItemStack heart = ItemStack.builder(Material.RED_DYE)
                .set(DataComponents.CUSTOM_NAME, Component.text("하트 파티클", NamedTextColor.LIGHT_PURPLE))
                .build();

        inventory.setItemStack(11, flame);
        inventory.setItemStack(15, heart);

        player.openInventory(inventory);
    }

    public static void handleClick(Player p, int slot, org.qoneq.minestom.manager.CosmeticManager cosmeticManager) {
        if (slot == 11)
            cosmeticManager.setParticle(p, "FLAME");
        if (slot == 15)
            cosmeticManager.setParticle(p, "HEART");
    }
}
