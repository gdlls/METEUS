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

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text("친구 목록", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        Set<UUID> friends = friendManager.getFriends(player.getUuid());
        Set<UUID> pending = friendManager.getIncomingRequests(player.getUuid());

        int slot = 0;

        // Online friends first
        List<Player> onlineFriends = new ArrayList<>();
        for (UUID friendUuid : friends) {
            Player onlineFriend = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid);
            if (onlineFriend != null) {
                onlineFriends.add(onlineFriend);
            }
        }

        for (Player onlineFriend : onlineFriends) {
            if (slot >= 45)
                break;
            inventory.setItemStack(slot++, ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(onlineFriend.getUsername(), NamedTextColor.GREEN, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("상태: 온라인", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("좌클릭: 파티 초대", NamedTextColor.YELLOW),
                            Component.text("우클릭: 친구 삭제", NamedTextColor.RED)))
                    .build());
        }

        // Offline friends
        for (UUID friendUuid : friends) {
            if (slot >= 45)
                break;
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid) != null)
                continue;

            inventory.setItemStack(slot++, ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("오프라인 친구", NamedTextColor.GRAY, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("상태: 오프라인", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("우클릭: 친구 삭제", NamedTextColor.RED)))
                    .build());
        }

        // Pending requests (bottom row)
        int requestSlot = 45;
        for (UUID requesterUuid : pending) {
            if (requestSlot >= 54)
                break;
            inventory.setItemStack(requestSlot++, ItemStack.builder(Material.PAPER)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("친구 요청", NamedTextColor.YELLOW, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("누군가가 친구 요청을 보냈습니다.", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("좌클릭: 수락", NamedTextColor.GREEN),
                            Component.text("우클릭: 거절", NamedTextColor.RED)))
                    .build());
        }

        // Close button
        inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .build());

        // Add friend button
        inventory.setItemStack(53, ItemStack.builder(Material.EMERALD)
                .set(DataComponents.CUSTOM_NAME, Component.text("친구 추가", NamedTextColor.GREEN, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("플레이어의 이름을 입력하여", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("친구를 추가합니다.", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false)))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot, boolean rightClick) {
        if (slot == 49) {
            if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            } else {
                player.closeInventory();
            }
            return;
        }

        if (slot == 53) {
            player.closeInventory();
            org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                    player, "친구 추가", "플레이어명", "friend add %input%");
            return;
        }

        Set<UUID> friends = friendManager.getFriends(player.getUuid());
        Set<UUID> pending = friendManager.getIncomingRequests(player.getUuid());

        List<UUID> friendList = new ArrayList<>();
        // Online friends first (matching open() logic)
        for (UUID uuid : friends) {
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid) != null) {
                friendList.add(uuid);
            }
        }
        // Offline friends
        for (UUID uuid : friends) {
            if (MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid) == null) {
                friendList.add(uuid);
            }
        }

        if (slot < friendList.size()) {
            UUID targetUuid = friendList.get(slot);
            if (rightClick) {
                friendManager.removeFriend(player.getUuid(), targetUuid);
                player.sendMessage(Component.text("친구를 삭제했습니다.", NamedTextColor.RED));
                open(player); // Refresh
            } else {
                Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
                if (target != null) {
                    // (Optional) Invite to party
                    net.minestom.server.MinecraftServer.getCommandManager().execute(player, "party invite " + target.getUsername());
                    open(player); // Refresh
                } else {
                    player.sendMessage(Component.text("오프라인 플레이어는 파티에 초대할 수 없습니다.", NamedTextColor.RED));
                }
            }
            return;
        }

        // Pending requests (bottom row: 45-53)
        if (slot >= 45 && slot <= 53) {
            int requestIdx = slot - 45;
            List<UUID> pendingList = new ArrayList<>(pending);
            if (requestIdx < pendingList.size()) {
                UUID requesterUuid = pendingList.get(requestIdx);
                if (rightClick) {
                    friendManager.denyRequest(player, requesterUuid);
                } else {
                    friendManager.acceptRequest(player, requesterUuid);
                }
                open(player); // Refresh
            }
        }
    }
}
