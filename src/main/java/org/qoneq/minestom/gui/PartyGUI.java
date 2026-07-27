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
import org.qoneq.minestom.party.Party;
import org.qoneq.minestom.party.PartyManager;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

public class PartyGUI {
    private final PartyManager partyManager;
    private MainMenuGUI mainMenuGUI;

    public PartyGUI(PartyManager partyManager) {
        this.partyManager = partyManager;
    }

    private org.qoneq.minestom.manager.PartyBattleManager partyBattleManager;

    public void setPartyBattleManager(org.qoneq.minestom.manager.PartyBattleManager partyBattleManager) {
        this.partyBattleManager = partyBattleManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("파티 메뉴", NamedTextColor.LIGHT_PURPLE, TextDecoration.BOLD));

        // Background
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

        Party party = partyManager.getPlayerParty(player.getUuid());

        if (party == null) {
            // No Party
            inventory.setItemStack(12, ItemStack.builder(Material.EMERALD)
                    .set(DataComponents.CUSTOM_NAME, Component.text("파티 생성", NamedTextColor.GREEN, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("파티를 생성하여 친구들과", NamedTextColor.GRAY),
                            Component.text("함께 플레이하세요!", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("§e[클릭] §f파티 생성하기", NamedTextColor.YELLOW)))
                    .build());

            inventory.setItemStack(14, ItemStack.builder(Material.BOOK)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("파티 초대 수락", NamedTextColor.YELLOW, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("받은 파티 초대를 수락합니다.", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("§e[클릭] §f초대 수락하기", NamedTextColor.YELLOW)))
                    .build());
        } else {
            // Has Party
            inventory.setItemStack(10, ItemStack.builder(Material.PAPER)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("내 파티 정보", NamedTextColor.YELLOW, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("멤버: " + party.getSize() + "명", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("§e[클릭] §f상세 정보 보기 (채팅)", NamedTextColor.YELLOW)))
                    .build());

            inventory.setItemStack(12, ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.CUSTOM_NAME, Component.text("파티 초대", NamedTextColor.GREEN, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("플레이어를 파티에 초대합니다.", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("§e[클릭] §f플레이어 초대하기", NamedTextColor.YELLOW)))
                    .build());

            if (party.isLeader(player.getUuid())) {
                inventory.setItemStack(14, ItemStack.builder(Material.IRON_SWORD)
                        .set(DataComponents.CUSTOM_NAME,
                                Component.text("파티 배틀", NamedTextColor.RED, TextDecoration.BOLD))
                        .set(DataComponents.LORE, List.of(
                                Component.text("파티원과 팀전을 시작합니다.", NamedTextColor.GRAY),
                                Component.empty(),
                                Component.text("§e[클릭] §f배틀 안내 보기", NamedTextColor.YELLOW)))
                        .build());
            }

            inventory.setItemStack(16, ItemStack.builder(Material.REDSTONE_BLOCK)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(party.isLeader(player.getUuid()) ? "파티 해산" : "파티 탈퇴",
                                    NamedTextColor.RED, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.text("파티에서 나갑니다.", NamedTextColor.GRAY),
                            Component.empty(),
                            Component.text("§e[클릭] §f탈퇴 진행", NamedTextColor.YELLOW)))
                    .build());
        }

        // Back button
        inventory.setItemStack(22, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        Party party = partyManager.getPlayerParty(player.getUuid());

        if (slot == 22) {
            player.closeInventory();
            if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            }
            return;
        }

        if (party == null) {
            if (slot == 12) {
                partyManager.createParty(player);
                open(player); // Refresh
            } else if (slot == 14) {
                partyManager.acceptInvite(player);
                open(player); // Refresh
            }
        } else {
            if (slot == 10) {
                player.sendMessage(Component.text("현재 파티 멤버: " + party.getSize() + "명", NamedTextColor.YELLOW));
                for (UUID memberUuid : party.getMembers()) {
                    Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
                    String name = p != null ? p.getUsername() : "오프라인";
                    player.sendMessage(Component.text("- " + name + (party.isLeader(memberUuid) ? " (방장)" : ""),
                            NamedTextColor.WHITE));
                }
            } else if (slot == 12) {
                player.closeInventory();
                org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                        player, "초대할 플레이어 이름", "플레이어명", "party invite %input%");
            } else if (slot == 14 && party.isLeader(player.getUuid())) {
                player.sendMessage(Component.text("[파티] 배틀을 시작하려면 /party battle <kit> 을 입력하세요.", NamedTextColor.RED));
            } else if (slot == 16) {
                partyManager.leaveParty(player);
                open(player); // Refresh
            }
        }
    }
}
