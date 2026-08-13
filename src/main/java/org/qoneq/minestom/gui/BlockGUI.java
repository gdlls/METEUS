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
import org.qoneq.minestom.manager.BlockManager;

import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.UUID;

public class BlockGUI {
    private final BlockManager blockManager;
    private MainMenuGUI mainMenuGUI;

    public BlockGUI(BlockManager blockManager) {
        this.blockManager = blockManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    // 6행 인벤토리에서 차단 목록 슬롯
    private static final int[] BLOCK_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34,
            37, 38, 39, 40, 41, 42, 43
    };

    // 하단 컨트롤
    private static final int SLOT_BACK = 49;
    private static final int SLOT_ADD = 53;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("차단 목록"));
        GuiLayoutUtils.applyChrome(inventory);

        Set<UUID> blockedList = blockManager.getBlockedUuids(player.getUuid());

        int slot = 0;

        for (UUID blockedUuid : blockedList) {
            if (slot >= BLOCK_SLOTS.length) break;
            Player onlineTarget = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(blockedUuid);
            
            if (onlineTarget != null) {
                inventory.setItemStack(BLOCK_SLOTS[slot++], buildBlockHead(onlineTarget.getUsername(), true));
            } else {
                inventory.setItemStack(BLOCK_SLOTS[slot++], buildBlockHead("오프라인 유저", false));
            }
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
        inventory.setItemStack(SLOT_ADD, GuiLayoutUtils.namedButton(
                Material.BARRIER,
                GuiLayoutUtils.gradientBold("차단 추가", "#EF5350", "#B71C1C"),
                List.of(
                        GuiLayoutUtils.line("플레이어의 이름을 입력하여", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("차단 목록에 추가합니다.", NamedTextColor.GRAY))));

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack buildBlockHead(String name, boolean online) {
        return ItemStack.builder(Material.WITHER_SKELETON_SKULL)
                .set(DataComponents.CUSTOM_NAME, Component.text(name, NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("상태: " + (online ? "온라인" : "오프라인"), NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("우클릭: 차단 해제", NamedTextColor.YELLOW)))
                .build();
    }

    public void handleClick(Player player, int slot, boolean rightClick) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        if (slot == SLOT_ADD) {
            GuiLayoutUtils.playClick(player);
            player.closeInventory();
            org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                    player, "차단 추가", "플레이어명", "block %input%");
            return;
        }

        Set<UUID> blockedSet = blockManager.getBlockedUuids(player.getUuid());
        List<UUID> blockedList = new ArrayList<>(blockedSet);

        int idx = indexOf(BLOCK_SLOTS, slot);
        if (idx >= 0 && idx < blockedList.size()) {
            if (rightClick) {
                UUID targetUuid = blockedList.get(idx);
                blockManager.unblock(player, targetUuid);
                GuiLayoutUtils.playBack(player);
                player.sendMessage(Component.text("차단을 해제했습니다.", NamedTextColor.GREEN));
                open(player); // 새로고침
            }
        }
    }

    private static int indexOf(int[] arr, int v) {
        for (int i = 0; i < arr.length; i++) if (arr[i] == v) return i;
        return -1;
    }
}
