package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.inventory.click.Click;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PlayerDataManager;

import java.util.List;

public class FFAKitMenu {
    private final Inventory inventory;
    private final PlayerDataManager playerDataManager;
    private final FFAMode ffaMode;

    public FFAKitMenu(PlayerDataManager playerDataManager, FFAMode ffaMode) {
        this.playerDataManager = playerDataManager;
        this.ffaMode = ffaMode;
        this.inventory = new Inventory(InventoryType.CHEST_5_ROW, Component.text("FFA 킷 선택", net.kyori.adventure.text.format.NamedTextColor.DARK_GRAY, net.kyori.adventure.text.format.TextDecoration.BOLD));
        setup();
    }

    private void setup() {
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, Component.text("§r"))
                .build();

        for (int i = 0; i < inventory.getSize(); i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 4 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        PVPKit[] kits = PVPKit.values();
        int[] slots = GuiLayoutUtils.getCenteredSlots(kits.length, 5);

        for (int i = 0; i < kits.length && i < slots.length; i++) {
            PVPKit kit = kits[i];
            inventory.setItemStack(slots[i], createKitItem(kit));
        }
    }

    private ItemStack createKitItem(PVPKit kit) {
        return kit.getDisplayItemBuilder()
                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, Component.text("§e§l" + kit.getDisplayName()))
                .set(net.minestom.server.component.DataComponents.LORE, List.of(
                        Component.text("§8§m                       "),
                        Component.text("§7이 킷을 선택하여 전투에 참여하세요."),
                        Component.text(""),
                        Component.text("§a[클릭] §f선택 및 입장"),
                        Component.text("§e[우클릭] §f키트 설정 (위치 변경)"),
                        Component.text("§c[Shift+우클릭] §f설정 초기화"),
                        Component.text("§8§m                       ")))
                .build();
    }

    public void handleClick(Player player, int slot, Click click) {
        PVPKit[] kits = PVPKit.values();
        int[] slots = GuiLayoutUtils.getCenteredSlots(kits.length, 5);

        for (int i = 0; i < kits.length && i < slots.length; i++) {
            if (slot == slots[i]) {
                PVPKit kit = kits[i];

                if (click instanceof Click.RightShift) {
                    // Reset Kit Customization
                    playerDataManager.getKitCustomizationManager().clearLayout(player.getUuid(), kit);
                    player.sendMessage(Component.text("§a[FFA] §f" + kit.getDisplayName() + " 킷의 설정이 초기화되었습니다."));
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_ITEM_BREAK,
                            net.kyori.adventure.sound.Sound.Source.PLAYER,
                            1.0f, 1.0f));
                    player.closeInventory();
                } else if (click instanceof Click.Right) {
                    // Open Kit Customization
                    KitCustomizationGUI.open(player, playerDataManager.getKitCustomizationManager(), kit);
                } else {
                    // Join FFA
                    ffaMode.setKit(player, kit);
                    player.sendMessage(Component.text(kit.getDisplayName() + " 킷이 선택되었습니다.", net.kyori.adventure.text.format.NamedTextColor.GREEN));
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_LEVELUP,
                            net.kyori.adventure.sound.Sound.Source.PLAYER,
                            1.0f, 2.0f));
                    player.closeInventory();
                }
                return;
            }
        }
    }

    public void open(Player player) {
        player.openInventory(inventory);
        player.playSound(net.kyori.adventure.sound.Sound.sound(
                net.minestom.server.sound.SoundEvent.BLOCK_CHEST_OPEN,
                net.kyori.adventure.sound.Sound.Source.PLAYER,
                1.0f, 1.0f));
    }
}
