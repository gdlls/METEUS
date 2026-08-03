package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.KitCustomizationManager;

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
        // Legacy Title: §8[ §lFFA 킷 선택 §8]
        this.inventory = new Inventory(InventoryType.CHEST_5_ROW, Component.text("§8[ §lFFA 킷 선택 §8]"));
        setup();
    }

    private void setup() {
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();
        ItemStack lightFiller = ItemStack.builder(Material.LIGHT_GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();

        for (int i = 0; i < inventory.getSize(); i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 4 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else if (row == 1 || row == 3) {
                inventory.setItemStack(i, lightFiller);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        PVPKit[] kits = PVPKit.values();
        int[] slots = GuiLayoutUtils.getCenteredSlots(kits.length, 5);

        for (int i = 0; i < kits.length && i < slots.length; i++) {
            inventory.setItemStack(slots[i], createKitItem(kits[i]));
        }

        // Close / Back (slot 40)
        inventory.setItemStack(40, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("닫기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());
    }

    public void handleClick(Player player, int slot, boolean isRightClick, boolean isShiftClick) {
        if (slot == 40) {
            player.closeInventory();
            return;
        }
        PVPKit[] kits = PVPKit.values();
        int[] slots = GuiLayoutUtils.getCenteredSlots(kits.length, 5);

        for (int i = 0; i < kits.length && i < slots.length; i++) {
            if (slot == slots[i]) {
                PVPKit kit = kits[i];
                if (isShiftClick && isRightClick) {
                    // Reset Kit Customization
                    kitCustomizationManager.clearLayout(player.getUuid(), kit);
                    player.sendMessage(Component.text("§a[FFA] §f" + kit.getDisplayName() + " 킷의 설정이 초기화되었습니다."));
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_ITEM_BREAK,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1f, 1f));
                    open(player); // Refresh
                } else if (isRightClick) {
                    // Open Kit Customization
                    KitCustomizationGUI.open(player, kitCustomizationManager, kit, this);
                } else {
                    // Select kit (kit will be given when combat starts)
                    org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
                    org.qoneq.minestom.game.FFAMode ffa = (org.qoneq.minestom.game.FFAMode) gameManager
                            .getGameMode("ffa");
                    if (ffa != null) {
                        ffa.setKit(player, kit);
                    }
                    nameTagManager.updateNameTag(player);
                    player.sendMessage(Component.text("§a[FFA] §f" + kit.getDisplayName() + " 킷을 선택했습니다."));
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_LEVELUP,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1f, 2f));
                    player.closeInventory();
                }
                break;
            }
        }
    }

    private ItemStack createKitItem(PVPKit kit) {
        int ffaCount = 0;
        
        org.qoneq.minestom.game.FFAMode ffa = (org.qoneq.minestom.game.FFAMode) gameManager.getGameMode("ffa");
        if (ffa != null) {
            ffaCount = ffa.getFFAPlayerCount(kit);
        }

        ItemStack item = kit.getDisplayItemBuilder()
                .amount(Math.max(1, Math.min(64, ffaCount)))
                .set(DataComponents.CUSTOM_NAME, Component.text("§e§l" + kit.getDisplayName() + " §f(" + ffaCount + "명)"))
                .set(DataComponents.LORE, List.of(
                        Component.text("§8§m                       "),
                        Component.text("§7현재 §d" + ffaCount + "명§7 플레이 중"),
                        Component.empty(),
                        Component.text("§7이 킷을 선택하여 전투에 참여하세요."),
                        Component.text(""),
                        Component.text("§a[클릭] §f선택 및 입장"),
                        Component.text("§e[우클릭] §f키트 설정 (위치 변경)"),
                        Component.text("§c[Shift+우클릭] §f설정 초기화"),
                        Component.text("§8§m                       ")))
                .build();
        
        return item;
    }

    public void open(Player player) {
        setup(); // Refresh counts
        player.playSound(net.kyori.adventure.sound.Sound.sound(
                net.minestom.server.sound.SoundEvent.BLOCK_CHEST_OPEN,
                net.kyori.adventure.sound.Sound.Source.MASTER, 1f, 1f));
        player.openInventory(inventory);
    }
}
