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
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PlayerDataManager;

import java.util.List;

public class KitCustomizationSelectionGUI {
    private final PlayerDataManager playerDataManager;
    private MainMenuGUI mainMenuGUI;

    public KitCustomizationSelectionGUI(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        // Unify title and size with KitSelectorGUI
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW, Component.text("킷 커스터마이징 선택", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));
        
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();

        for (int i = 0; i < inventory.getSize(); i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 4 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        PVPKit[] allKits = PVPKit.values();
        List<PVPKit> customizableKits = new java.util.ArrayList<>();
        for (PVPKit k : allKits) {
            if (k != PVPKit.SUMO) {
                customizableKits.add(k);
            }
        }
        
        int[] slots = GuiLayoutUtils.getCenteredSlots(customizableKits.size(), 5);

        for (int i = 0; i < customizableKits.size() && i < slots.length; i++) {
            PVPKit kit = customizableKits.get(i);
            ItemStack icon = kit.getDisplayItemBuilder()
                    .set(DataComponents.CUSTOM_NAME, Component.text("§e§l" + kit.getDisplayName()))
                    .set(DataComponents.LORE, List.of(
                            Component.text("§8§m                       "),
                            Component.text("§7" + kit.getDisplayName() + " 킷의 아이템 배치를"),
                            Component.text("§7변경합니다."),
                            Component.text(""),
                            Component.text("§e[클릭] §f설정 시작"),
                            Component.text("§8§m                       ")))
                    .build();
            inventory.setItemStack(slots[i], icon);
        }

        // 뒤로가기 (Slot 40 - Bottom Center)
        ItemStack back = ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build();
        inventory.setItemStack(40, back);

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == 40) {
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        PVPKit[] allKits = PVPKit.values();
        List<PVPKit> customizableKits = new java.util.ArrayList<>();
        for (PVPKit k : allKits) {
            if (k != PVPKit.SUMO) {
                customizableKits.add(k);
            }
        }
        
        int[] slots = GuiLayoutUtils.getCenteredSlots(customizableKits.size(), 5);

        for (int i = 0; i < customizableKits.size() && i < slots.length; i++) {
            if (slot == slots[i]) {
                PVPKit kit = customizableKits.get(i);
                KitCustomizationGUI.open(player, playerDataManager.getKitCustomizationManager(), kit, this);
                return;
            }
        }
    }
}
