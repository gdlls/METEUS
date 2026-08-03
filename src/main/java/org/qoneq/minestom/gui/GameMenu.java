package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;

import java.util.List;

public class GameMenu {
    private MainMenuGUI mainMenuGUI;

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("게임 선택", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        for (int i = 0; i < 27; i++)
            inventory.setItemStack(i, filler);

        // FFA
        inventory.setItemStack(11, ItemStack.builder(Material.IRON_SWORD)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("모두의 PvP (FFA)", NamedTextColor.YELLOW, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(Component.text("자유롭게 전투를 즐기세요.", NamedTextColor.GRAY)))
                .build());

        // Duels
        inventory.setItemStack(13, ItemStack.builder(Material.DIAMOND_SWORD)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("듀얼 (Duels)", NamedTextColor.AQUA, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(Component.text("1대1 진검승부!", NamedTextColor.GRAY)))
                .build());

        // Party Battle
        inventory.setItemStack(15, ItemStack.builder(Material.GOLDEN_SWORD)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("파티전 (Party)", NamedTextColor.LIGHT_PURPLE, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(Component.text("팀워크를 증명하세요.", NamedTextColor.GRAY)))
                .build());

        // Back
        inventory.setItemStack(22, ItemStack.builder(Material.ARROW)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == 22) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        switch (slot) {
            case 11 -> player.getInventory().clear(); // To be handled by FFA join logic
            case 13 -> player.closeInventory(); // To be handled
            case 15 -> player.closeInventory(); // To be handled
        }
    }
}
