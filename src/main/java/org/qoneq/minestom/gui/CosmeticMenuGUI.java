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
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.manager.CosmeticManager;

import java.util.List;

public class CosmeticMenuGUI {
    private final CosmeticManager cosmeticManager;
    private MainMenuGUI mainMenuGUI;

    public CosmeticMenuGUI(CosmeticManager cosmeticManager) {
        this.cosmeticManager = cosmeticManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public CosmeticManager getCosmeticManager() {
        return cosmeticManager;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("치장품 메뉴", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 27; i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 2 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        inventory.setItemStack(11, ItemStack.builder(Material.FEATHER)
                .set(DataComponents.CUSTOM_NAME, Component.text("이동 파티클", NamedTextColor.AQUA, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("이동할 때 발밑에 나타나는", NamedTextColor.GRAY),
                        Component.text("아름다운 효과들입니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("클릭하여 선택", NamedTextColor.YELLOW)))
                .build());

        inventory.setItemStack(13, ItemStack.builder(Material.DIAMOND_SWORD)
                .set(DataComponents.CUSTOM_NAME, Component.text("처치 효과", NamedTextColor.RED, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("상대를 쓰러뜨렸을 때", NamedTextColor.GRAY),
                        Component.text("폭발하는 화려한 효과입니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("클릭하여 선택", NamedTextColor.YELLOW)))
                .build());

        inventory.setItemStack(15, ItemStack.builder(Material.SKELETON_SKULL)
                .set(DataComponents.CUSTOM_NAME, Component.text("사망 효과", NamedTextColor.GRAY, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("자신이 사망했을 때 나타나는", NamedTextColor.GRAY),
                        Component.text("독특한 효과들입니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("클릭하여 선택", NamedTextColor.YELLOW)))
                .build());

        inventory.setItemStack(22, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == 22) {
            player.closeInventory();
            if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            }
            return;
        }

        if (slot == 11) {
            new CosmeticCategoryGUI(cosmeticManager, CosmeticType.TRAIL).open(player);
        } else if (slot == 13) {
            new CosmeticCategoryGUI(cosmeticManager, CosmeticType.KILL_EFFECT).open(player);
        } else if (slot == 15) {
            new CosmeticCategoryGUI(cosmeticManager, CosmeticType.DEATH_EFFECT).open(player);
        }
    }
}
