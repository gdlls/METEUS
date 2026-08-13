package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;

import java.util.ArrayList;
import java.util.List;

public class ReportGUI {
    private MainMenuGUI mainMenuGUI;

    public ReportGUI() {}

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    private static final int[] PLAYER_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34,
            37, 38, 39, 40, 41, 42, 43
    };

    private static final int SLOT_BACK = 49;
    private static final int SLOT_MANUAL = 53;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("신고할 플레이어 선택"));
        GuiLayoutUtils.applyChrome(inventory);

        List<Player> onlinePlayers = new ArrayList<>();
        for (Player p : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (!p.getUuid().equals(player.getUuid())) {
                onlinePlayers.add(p);
            }
        }

        int slot = 0;
        for (Player target : onlinePlayers) {
            if (slot >= PLAYER_SLOTS.length) break;
            inventory.setItemStack(PLAYER_SLOTS[slot++], buildPlayerHead(target));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
        inventory.setItemStack(SLOT_MANUAL, GuiLayoutUtils.namedButton(
                Material.WRITABLE_BOOK,
                GuiLayoutUtils.gradientBold("수동 입력", "#90CAF9", "#1565C0"),
                List.of(
                        GuiLayoutUtils.line("오프라인 유저이거나 목록에 없으면", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("직접 입력해서 신고할 수 있습니다.", NamedTextColor.GRAY))));

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack buildPlayerHead(Player target) {
        return ItemStack.builder(Material.PLAYER_HEAD)
                .set(DataComponents.CUSTOM_NAME, Component.text(target.getUsername(), NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("클릭 시 신고 사유 입력창이 열립니다.", NamedTextColor.GRAY)))
                .build();
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        if (slot == SLOT_MANUAL) {
            GuiLayoutUtils.playClick(player);
            player.closeInventory();
            org.qoneq.minestom.util.AnvilInputGUI.open(player, "신고할 플레이어 입력", "이름", (targetName) -> {
                askForReason(player, targetName);
            });
            return;
        }

        List<Player> onlinePlayers = new ArrayList<>();
        for (Player p : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (!p.getUuid().equals(player.getUuid())) {
                onlinePlayers.add(p);
            }
        }

        int idx = indexOf(PLAYER_SLOTS, slot);
        if (idx >= 0 && idx < onlinePlayers.size()) {
            Player target = onlinePlayers.get(idx);
            GuiLayoutUtils.playClick(player);
            player.closeInventory();
            askForReason(player, target.getUsername());
        }
    }

    private void askForReason(Player player, String targetName) {
        org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                player, "신고 사유 입력", "핵 사용, 욕설 등", "report " + targetName + " %input%");
    }

    private static int indexOf(int[] arr, int v) {
        for (int i = 0; i < arr.length; i++) if (arr[i] == v) return i;
        return -1;
    }
}
