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

import java.util.ArrayList;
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

    private static final int SLOT_BACK = 40; // 5행 row 4 col 4 (하단 중앙)

    public void open(Player player) {
        // Unify title and size with KitSelectorGUI
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW, GuiLayoutUtils.title("킷 커스터마이징 선택"));
        GuiLayoutUtils.applyChrome(inventory);

        List<PVPKit> customizableKits = new ArrayList<>();
        for (PVPKit k : PVPKit.values()) {
            if (k != PVPKit.SUMO) customizableKits.add(k);
        }

        int[] slots = GuiLayoutUtils.getCenteredSlots(customizableKits.size(), 5);
        for (int i = 0; i < customizableKits.size() && i < slots.length; i++) {
            PVPKit kit = customizableKits.get(i);
            inventory.setItemStack(slots[i], kit.getDisplayItemBuilder()
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(kit.getDisplayName(), NamedTextColor.YELLOW, TextDecoration.BOLD)
                                    .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            GuiLayoutUtils.divider(),
                            GuiLayoutUtils.line(kit.getDisplayName() + " 킷의 아이템 배치를", NamedTextColor.GRAY),
                            GuiLayoutUtils.line("변경합니다.", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("[클릭] ", NamedTextColor.YELLOW)
                                    .append(Component.text("설정 시작", NamedTextColor.WHITE)),
                            GuiLayoutUtils.divider()))
                    .build());
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        List<PVPKit> customizableKits = new ArrayList<>();
        for (PVPKit k : PVPKit.values()) {
            if (k != PVPKit.SUMO) customizableKits.add(k);
        }

        int[] slots = GuiLayoutUtils.getCenteredSlots(customizableKits.size(), 5);
        for (int i = 0; i < customizableKits.size() && i < slots.length; i++) {
            if (slots[i] == slot) {
                GuiLayoutUtils.playClick(player);
                KitCustomizationGUI.open(player, playerDataManager.getKitCustomizationManager(), customizableKits.get(i), this);
                return;
            }
        }
    }
}
