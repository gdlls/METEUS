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

    // 슬롯 (3행) — 가운데 3슬롯 (cols 2, 4, 6) 균등 배치
    private static final int SLOT_TRAIL = 11;   // col 2 (좌)
    private static final int SLOT_KILL = 13;    // col 4 (중앙)
    private static final int SLOT_DEATH = 15;   // col 6 (우)
    private static final int SLOT_BACK = 22;    // col 4 (하단 중앙)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title("치장품 메뉴"));
        GuiLayoutUtils.applyChrome(inventory);

        inventory.setItemStack(SLOT_TRAIL, GuiLayoutUtils.namedButton(
                Material.FEATHER,
                GuiLayoutUtils.gradientBold("이동 파티클", "#80DEEA", "#00838F"),
                List.of(
                        GuiLayoutUtils.line("이동할 때 발밑에 나타나는", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("아름다운 효과들입니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 선택", NamedTextColor.YELLOW))));

        inventory.setItemStack(SLOT_KILL, GuiLayoutUtils.namedButton(
                Material.DIAMOND_SWORD,
                GuiLayoutUtils.gradientBold("처치 효과", "#FF8A80", "#C62828"),
                List.of(
                        GuiLayoutUtils.line("상대를 쓰러뜨렸을 때", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("폭발하는 화려한 효과입니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 선택", NamedTextColor.YELLOW))));

        inventory.setItemStack(SLOT_DEATH, GuiLayoutUtils.namedButton(
                Material.SKELETON_SKULL,
                GuiLayoutUtils.gradientBold("사망 효과", "#B39DDB", "#5E35B1"),
                List.of(
                        GuiLayoutUtils.line("자신이 사망했을 때 나타나는", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("독특한 효과들입니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 선택", NamedTextColor.YELLOW))));

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            player.closeInventory();
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            return;
        }
        switch (slot) {
            case SLOT_TRAIL -> {
                GuiLayoutUtils.playClick(player);
                new CosmeticCategoryGUI(cosmeticManager, CosmeticType.TRAIL).open(player);
            }
            case SLOT_KILL -> {
                GuiLayoutUtils.playClick(player);
                new CosmeticCategoryGUI(cosmeticManager, CosmeticType.KILL_EFFECT).open(player);
            }
            case SLOT_DEATH -> {
                GuiLayoutUtils.playClick(player);
                new CosmeticCategoryGUI(cosmeticManager, CosmeticType.DEATH_EFFECT).open(player);
            }
            default -> { /* no-op */ }
        }
    }
}
