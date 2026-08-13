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
import net.minestom.server.sound.SoundEvent;
import net.kyori.adventure.sound.Sound;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.KitCustomizationManager;

import java.util.ArrayList;
import java.util.List;

public class KitSelectorGUI {
    private final PlayerDataManager playerDataManager;
    private final KitCustomizationManager kitCustomizationManager;
    private final org.qoneq.minestom.manager.NameTagManager nameTagManager;
    private final org.qoneq.minestom.game.GameManager gameManager;
    private final Inventory inventory;

    public KitSelectorGUI(PlayerDataManager playerDataManager, KitCustomizationManager kitCustomizationManager,
            org.qoneq.minestom.manager.NameTagManager nameTagManager, org.qoneq.minestom.game.GameManager gameManager) {
        this.playerDataManager = playerDataManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.nameTagManager = nameTagManager;
        this.gameManager = gameManager;
        this.inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("FFA 킷 선택"));
        setup();
    }

    private void setup() {
        GuiLayoutUtils.applyChrome(inventory);

        List<PVPKit> displayKits = new ArrayList<>();
        for (PVPKit kit : PVPKit.values()) {
            if (kit != PVPKit.VANILLA) {
                displayKits.add(kit);
            }
        }

        inventory.setItemStack(4, ItemStack.builder(Material.IRON_SWORD)
                .set(DataComponents.CUSTOM_NAME, Component
                        .text("⚔ FFA 난투장 ⚔", NamedTextColor.RED, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(GuiLayoutUtils.line(
                        "원하는 킷을 선택하여 전투에 참여하세요.", NamedTextColor.GRAY)))
                .build());

        int[] slots = GuiLayoutUtils.getCenteredSlots(displayKits.size(), 6);
        for (int i = 0; i < displayKits.size() && i < slots.length; i++) {
            inventory.setItemStack(slots[i], createKitItem(displayKits.get(i)));
        }

        // 닫기 버튼: 하단 중앙 (slot 49)
        inventory.setItemStack(49, GuiLayoutUtils.closeButton());
    }

    public void handleClick(Player player, int slot, boolean isRightClick, boolean isShiftClick) {
        if (slot == 49) {
            player.closeInventory();
            return;
        }
        List<PVPKit> displayKits = new ArrayList<>();
        for (PVPKit kit : PVPKit.values()) {
            if (kit != PVPKit.VANILLA) {
                displayKits.add(kit);
            }
        }

        int[] slots = GuiLayoutUtils.getCenteredSlots(displayKits.size(), 6);

        for (int i = 0; i < displayKits.size() && i < slots.length; i++) {
            if (slots[i] == slot) {
                PVPKit kit = displayKits.get(i);
                if (isShiftClick && isRightClick) {
                    kitCustomizationManager.clearLayout(player.getUuid(), kit);
                    player.sendMessage(Component.text("[FFA] ", NamedTextColor.GREEN)
                            .append(Component.text(kit.getDisplayName() + " 킷의 설정이 초기화되었습니다.", NamedTextColor.WHITE)));
                    player.playSound(Sound.sound(SoundEvent.ENTITY_ITEM_BREAK, Sound.Source.MASTER, 1f, 1f));
                    open(player); // Refresh
                } else if (isRightClick) {
                    KitCustomizationGUI.open(player, kitCustomizationManager, kit, this);
                } else {
                    if (kit == PVPKit.CRYSTAL) {
                        CrystalSubKitGUI.openForFFA(player);
                    } else {
                        applyKit(player, kit);
                    }
                }
                break;
            }
        }
    }

    public void applyKit(Player player, PVPKit kit) {
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        org.qoneq.minestom.game.FFAMode ffa = (org.qoneq.minestom.game.FFAMode) gameManager.getGameMode("ffa");
        if (ffa != null) ffa.setKit(player, kit);
        nameTagManager.updateNameTag(player);
        player.sendMessage(Component.text("[FFA] ", NamedTextColor.GREEN)
                .append(Component.text(kit.getDisplayName() + " 킷을 선택했습니다.", NamedTextColor.WHITE)));
        player.playSound(Sound.sound(SoundEvent.ENTITY_PLAYER_LEVELUP, Sound.Source.MASTER, 1f, 2f));
        player.closeInventory();
    }

    private ItemStack createKitItem(PVPKit kit) {
        int ffaCount = 0;
        org.qoneq.minestom.game.FFAMode ffa = (org.qoneq.minestom.game.FFAMode) gameManager.getGameMode("ffa");
        if (ffa != null) ffaCount = ffa.getFFAPlayerCount(kit);

        return kit.getDisplayItemBuilder()
                .amount(Math.max(1, Math.min(64, ffaCount)))
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(kit.getDisplayName(), NamedTextColor.YELLOW, TextDecoration.BOLD)
                                .append(Component.text(" (" + ffaCount + "명)", NamedTextColor.WHITE))
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.divider(),
                        GuiLayoutUtils.line("현재 ", NamedTextColor.GRAY)
                                .append(Component.text(ffaCount + "명", NamedTextColor.LIGHT_PURPLE))
                                .append(Component.text(" 플레이 중", NamedTextColor.GRAY)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("이 킷을 선택하여 전투에 참여하세요.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("[클릭] ", NamedTextColor.GREEN)
                                .append(Component.text("선택 및 입장", NamedTextColor.WHITE)),
                        GuiLayoutUtils.line("[우클릭] ", NamedTextColor.YELLOW)
                                .append(Component.text("킷 설정 (위치 변경)", NamedTextColor.WHITE)),
                        GuiLayoutUtils.line("[Shift+우클릭] ", NamedTextColor.RED)
                                .append(Component.text("설정 초기화", NamedTextColor.WHITE)),
                        GuiLayoutUtils.divider()))
                .build();
    }

    public void open(Player player) {
        setup(); // Refresh counts
        player.playSound(Sound.sound(SoundEvent.BLOCK_CHEST_OPEN, Sound.Source.MASTER, 1f, 1f));
        player.openInventory(inventory);
    }
}
