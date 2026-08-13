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
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.FriendManager;

import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.UUID;

public class FriendGUI {
    private final FriendManager friendManager;
    private MainMenuGUI mainMenuGUI;

    public FriendGUI(FriendManager friendManager) {
        this.friendManager = friendManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    // 6행 인벤토리에서 친구 목록 슬롯 (rows 1~4 의 inner area, 28 슬롯)
    private static final int[] FRIEND_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34,
            37, 38, 39, 40, 41, 42, 43
    };
    // 친구 요청 (row 4, cols 1~7)
    private static final int REQUEST_ROW_START = 46;
    private static final int REQUEST_ROW_END = 52;

    // 하단 컨트롤
    private static final int SLOT_BACK = 49;       // row 5 col 4 (중앙)
    private static final int SLOT_ADD = 53;        // row 5 col 8 (우측 끝)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("친구 목록"));
        GuiLayoutUtils.applyChrome(inventory);

        Set<UUID> friends = friendManager.getFriends(player.getUuid());
        Set<UUID> pending = friendManager.getIncomingRequests(player.getUuid());

        int slot = 0;

        // 온라인 친구 먼저
        List<UUID> onlineFriends = new ArrayList<>();
        for (UUID friendUuid : friends) {
            Player onlineFriend = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid);
            if (onlineFriend != null) onlineFriends.add(friendUuid);
        }
        for (UUID friendUuid : onlineFriends) {
            if (slot >= FRIEND_SLOTS.length) break;
            Player onlineFriend = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid);
            inventory.setItemStack(FRIEND_SLOTS[slot++], buildFriendHead(onlineFriend, true));
        }

        // 오프라인 친구
        for (UUID friendUuid : friends) {
            if (slot >= FRIEND_SLOTS.length) break;
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid) != null) continue;
            inventory.setItemStack(FRIEND_SLOTS[slot++], buildOfflineFriendHead());
        }

        // 친구 요청 (row 4, cols 1~7)
        int requestSlot = REQUEST_ROW_START;
        for (UUID requesterUuid : pending) {
            if (requestSlot > REQUEST_ROW_END) break;
            Player requester = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(requesterUuid);
            String requesterName = requester != null ? requester.getUsername() : "오프라인";
            inventory.setItemStack(requestSlot++, buildRequestItem(requesterName));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
        inventory.setItemStack(SLOT_ADD, GuiLayoutUtils.namedButton(
                Material.EMERALD,
                GuiLayoutUtils.gradientBold("친구 추가", "#A5D6A7", "#2E7D32"),
                List.of(
                        GuiLayoutUtils.line("플레이어의 이름을 입력하여", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("친구를 추가합니다.", NamedTextColor.GRAY))));

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack buildFriendHead(Player onlineFriend, boolean online) {
        return ItemStack.builder(Material.PLAYER_HEAD)
                .set(DataComponents.CUSTOM_NAME, Component.text(onlineFriend.getUsername(), NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("상태: " + (online ? "온라인" : "오프라인"), NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("좌클릭: 파티 초대", NamedTextColor.YELLOW),
                        GuiLayoutUtils.line("우클릭: 친구 삭제", NamedTextColor.RED)))
                .build();
    }

    private ItemStack buildOfflineFriendHead() {
        return ItemStack.builder(Material.PLAYER_HEAD)
                .set(DataComponents.CUSTOM_NAME, Component.text("오프라인 친구", NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("상태: 오프라인", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("우클릭: 친구 삭제", NamedTextColor.RED)))
                .build();
    }

    private ItemStack buildRequestItem(String requesterName) {
        return ItemStack.builder(Material.PAPER)
                .set(DataComponents.CUSTOM_NAME, Component.text("친구 요청", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line(requesterName + " 님이 친구 요청을 보냈습니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("좌클릭: 수락", NamedTextColor.GREEN),
                        GuiLayoutUtils.line("우클릭: 거절", NamedTextColor.RED)))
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
                    player, "친구 추가", "플레이어명", "friend add %input%");
            return;
        }

        Set<UUID> friends = friendManager.getFriends(player.getUuid());
        Set<UUID> pending = friendManager.getIncomingRequests(player.getUuid());

        // 친구 슬롯 매칭
        List<UUID> friendList = new ArrayList<>();
        for (UUID uuid : friends) {
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid) != null) friendList.add(uuid);
        }
        for (UUID uuid : friends) {
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid) == null) friendList.add(uuid);
        }

        int friendIdx = indexOf(FRIEND_SLOTS, slot);
        if (friendIdx >= 0 && friendIdx < friendList.size()) {
            UUID targetUuid = friendList.get(friendIdx);
            if (rightClick) {
                friendManager.removeFriend(player.getUuid(), targetUuid);
                GuiLayoutUtils.playBack(player);
                player.sendMessage(Component.text("친구를 삭제했습니다.", NamedTextColor.RED));
                open(player);
            } else {
                Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
                if (target != null) {
                    GuiLayoutUtils.playClick(player);
                    net.minestom.server.MinecraftServer.getCommandManager().execute(player, "party invite " + target.getUsername());
                    open(player);
                } else {
                    GuiLayoutUtils.playDeny(player);
                    player.sendMessage(Component.text("오프라인 플레이어는 파티에 초대할 수 없습니다.", NamedTextColor.RED));
                }
            }
            return;
        }

        // 친구 요청 슬롯 (row 4, cols 1~7)
        if (slot >= REQUEST_ROW_START && slot <= REQUEST_ROW_END) {
            int requestIdx = slot - REQUEST_ROW_START;
            List<UUID> pendingList = new ArrayList<>(pending);
            if (requestIdx < pendingList.size()) {
                UUID requesterUuid = pendingList.get(requestIdx);
                if (rightClick) friendManager.denyRequest(player, requesterUuid);
                else {
                    GuiLayoutUtils.playSuccess(player);
                    friendManager.acceptRequest(player, requesterUuid);
                }
                open(player);
            }
        }
    }

    private static int indexOf(int[] arr, int v) {
        for (int i = 0; i < arr.length; i++) if (arr[i] == v) return i;
        return -1;
    }
}
