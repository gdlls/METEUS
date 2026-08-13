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

    // 슬롯 (3행) — 가운데 4슬롯 (cols 2~5) + 좌우 대칭 컨트롤
    private static final int SLOT_INFO = 10;     // col 1 (정보, 좌)
    private static final int SLOT_CREATE = 12;   // col 3 (생성/초대)
    private static final int SLOT_INVITE = 14;   // col 5 (수락/배틀)
    private static final int SLOT_LEAVE = 16;    // col 7 (해산/탈퇴, 우)
    private static final int SLOT_BACK = 22;     // col 4 (하단 중앙)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title("파티 메뉴"));
        GuiLayoutUtils.applyChrome(inventory);

        Party party = partyManager.getPlayerParty(player.getUuid());

        if (party == null) {
            inventory.setItemStack(SLOT_CREATE, GuiLayoutUtils.buttonWithDescription(
                    Material.EMERALD,
                    GuiLayoutUtils.gradientBold("파티 생성", "#A5D6A7", "#2E7D32"),
                    "파티를 생성하여 친구들과", "클릭하여 파티 생성하기"));
            inventory.setItemStack(SLOT_INVITE, GuiLayoutUtils.namedButton(
                    Material.BOOK,
                    GuiLayoutUtils.gradientBold("파티 초대 수락", "#80DEEA", "#00838F"),
                    List.of(
                            GuiLayoutUtils.line("받은 파티 초대를 수락합니다.", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 초대 수락하기", NamedTextColor.YELLOW))));
        } else {
            inventory.setItemStack(SLOT_INFO, GuiLayoutUtils.namedButton(
                    Material.PAPER,
                    GuiLayoutUtils.gradientBold("내 파티 정보", "#FFD54F", "#F57F17"),
                    List.of(
                            GuiLayoutUtils.line("멤버: " + party.getSize() + "명", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 상세 정보 보기 (채팅)", NamedTextColor.YELLOW))));
            inventory.setItemStack(SLOT_CREATE, GuiLayoutUtils.buttonWithDescription(
                    Material.PLAYER_HEAD,
                    GuiLayoutUtils.gradientBold("파티 초대", "#EA80FC", "#8E24AA"),
                    "플레이어를 파티에 초대합니다.", "클릭하여 플레이어 초대하기"));

            if (party.isLeader(player.getUuid())) {
                inventory.setItemStack(SLOT_INVITE, GuiLayoutUtils.buttonWithDescription(
                        Material.IRON_SWORD,
                        GuiLayoutUtils.gradientBold("파티 배틀", "#FF8A80", "#C62828"),
                        "파티원과 팀전을 시작합니다.", "클릭하여 배틀 안내 보기"));
            }

            inventory.setItemStack(SLOT_LEAVE, GuiLayoutUtils.namedButton(
                    Material.REDSTONE_BLOCK,
                    GuiLayoutUtils.gradientBold(
                            party.isLeader(player.getUuid()) ? "파티 해산" : "파티 탈퇴",
                            "#EF9A9A", "#C62828"),
                    List.of(
                            GuiLayoutUtils.line("파티에서 나갑니다.", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 탈퇴 진행", NamedTextColor.YELLOW))));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        Party party = partyManager.getPlayerParty(player.getUuid());

        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            player.closeInventory();
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            return;
        }

        if (party == null) {
            switch (slot) {
                case SLOT_CREATE -> {
                    GuiLayoutUtils.playSuccess(player);
                    partyManager.createParty(player);
                    open(player); // Refresh
                }
                case SLOT_INVITE -> {
                    GuiLayoutUtils.playClick(player);
                    partyManager.acceptInvite(player);
                    open(player); // Refresh
                }
                default -> { /* no-op */ }
            }
            return;
        }

        switch (slot) {
            case SLOT_INFO -> {
                GuiLayoutUtils.playClick(player);
                player.sendMessage(Component.text("현재 파티 멤버: " + party.getSize() + "명", NamedTextColor.YELLOW));
                for (UUID memberUuid : party.getMembers()) {
                    Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
                    String name = p != null ? p.getUsername() : "오프라인";
                    player.sendMessage(Component.text("- " + name + (party.isLeader(memberUuid) ? " (방장)" : ""),
                            NamedTextColor.WHITE));
                }
            }
            case SLOT_CREATE -> {
                GuiLayoutUtils.playClick(player);
                player.closeInventory();
                org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                        player, "초대할 플레이어 이름", "플레이어명", "party invite %input%");
            }
            case SLOT_INVITE -> {
                if (party.isLeader(player.getUuid())) {
                    GuiLayoutUtils.playClick(player);
                    player.sendMessage(Component.text(
                            "[파티] 배틀을 시작하려면 /party battle <kit> 을 입력하세요.",
                            NamedTextColor.RED));
                }
            }
            case SLOT_LEAVE -> {
                GuiLayoutUtils.playSuccess(player);
                partyManager.leaveParty(player);
                open(player); // Refresh
            }
            default -> { /* no-op */ }
        }
    }
}
