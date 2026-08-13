package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;
import net.kyori.adventure.sound.Sound;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.NameTagManager;

import java.util.List;

public class CrystalSubKitGUI {

    public static final String TITLE_FFA = "FFA: CRYSTAL 서브 선택";
    public static final String TITLE_DUEL = "DUEL: CRYSTAL 서브 선택";
    public static final String TITLE_DUEL_INVITE = "INVITE: CRYSTAL 서브 선택";

    private static final int SLOT_CRYSTAL = 11;
    private static final int SLOT_VANILLA = 15;
    private static final int SLOT_BACK = 22;

    public static void openForFFA(Player player) {
        Inventory inv = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title(TITLE_FFA));
        setup(inv);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inv);
    }

    public static void openForDuel(Player player) {
        Inventory inv = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title(TITLE_DUEL));
        setup(inv);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inv);
    }

    public static void openForDuelInvite(Player player, String targetName, int winningScore) {
        // 제목에 타겟 이름과 승리 점수를 숨겨서 넘김 (간단한 상태 전달)
        Inventory inv = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title(TITLE_DUEL_INVITE + " " + winningScore + " " + targetName));
        setup(inv);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inv);
    }

    private static void setup(Inventory inv) {
        GuiLayoutUtils.applyChrome(inv);

        // CRYSTAL 킷 버튼
        inv.setItemStack(SLOT_CRYSTAL, PVPKit.CRYSTAL.getDisplayItemBuilder()
                .set(DataComponents.CUSTOM_NAME, Component.text("기본 Crystal 킷", NamedTextColor.LIGHT_PURPLE, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.divider(),
                        GuiLayoutUtils.line("기존 방식의 강력한 크리스탈 PVP 세팅입니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("[클릭] ", NamedTextColor.GREEN)
                                .append(Component.text("이 킷으로 입장", NamedTextColor.WHITE)),
                        GuiLayoutUtils.divider()
                ))
                .build());

        // VANILLA 킷 버튼
        inv.setItemStack(SLOT_VANILLA, PVPKit.VANILLA.getDisplayItemBuilder()
                .set(DataComponents.CUSTOM_NAME, Component.text("Vanilla 룰 킷", NamedTextColor.AQUA, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.divider(),
                        GuiLayoutUtils.line("MCTiers 바닐라 룰에 맞춘 킷입니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("(킷 커스터마이징 메뉴에서 배치 변경 가능)", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("[클릭] ", NamedTextColor.GREEN)
                                .append(Component.text("이 킷으로 입장", NamedTextColor.WHITE)),
                        GuiLayoutUtils.divider()
                ))
                .build());

        inv.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
    }

    public static void handleFFAClick(Player player, int slot, KitSelectorGUI parentGUI) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            parentGUI.open(player);
            return;
        }

        PVPKit selected = null;
        if (slot == SLOT_CRYSTAL) selected = PVPKit.CRYSTAL;
        else if (slot == SLOT_VANILLA) selected = PVPKit.VANILLA;

        if (selected != null) {
            parentGUI.applyKit(player, selected);
        }
    }

    public static void handleDuelClick(Player player, int slot, DuelManager duelManager, MainMenuGUI parentGUI) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            parentGUI.openDuelKitGrid(player);
            return;
        }

        PVPKit selected = null;
        if (slot == SLOT_CRYSTAL) selected = PVPKit.CRYSTAL;
        else if (slot == SLOT_VANILLA) selected = PVPKit.VANILLA;

        if (selected != null) {
            duelManager.joinQueue(player, selected);
        }
    }

    public static void handleDuelInviteClick(Player player, int slot, String title, DuelManager duelManager) {
        // title format: "INVITE: CRYSTAL 서브 선택 <score> <targetName>"
        String[] parts = title.split(" ");
        if (parts.length < 5) return;
        
        int winningScore;
        try {
            winningScore = Integer.parseInt(parts[3]);
        } catch (NumberFormatException e) {
            winningScore = 1;
        }
        String targetName = parts[4];
        Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);

        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (target != null) {
                DuelInviteGUI.open(player, target, PVPKit.CRYSTAL, winningScore); // Fallback to crystal on back
            } else {
                player.closeInventory();
            }
            return;
        }

        PVPKit selected = null;
        if (slot == SLOT_CRYSTAL) selected = PVPKit.CRYSTAL;
        else if (slot == SLOT_VANILLA) selected = PVPKit.VANILLA;

        if (selected != null && target != null) {
            GuiLayoutUtils.playClick(player);
            DuelInviteGUI.open(player, target, selected, winningScore);
        }
    }
}
