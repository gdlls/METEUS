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
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.DuelManager;
import net.minestom.server.sound.SoundEvent;
import net.kyori.adventure.sound.Sound;

import java.util.List;

public class DuelQueueGUI {
    private MainMenuGUI mainMenuGUI;
    private final DuelManager duelManager;

    public DuelQueueGUI(DuelManager duelManager) {
        this.duelManager = duelManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW,
                Component.text("§8[ §l듀얼 메뉴 §8]"));

        setupMenu(inventory);
        player.playSound(Sound.sound(SoundEvent.BLOCK_CHEST_OPEN, Sound.Source.MASTER, 1f, 1f));
        player.openInventory(inventory);
    }

    private void setupMenu(Inventory inventory) {
        inventory.clear();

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
            PVPKit kit = kits[i];
            int playingCount = duelManager.getPlayingCount(kit);
            int queueCount = duelManager.getQueueCount(kit);

            ItemStack item = kit.getDisplayItemBuilder()
                    .amount(Math.max(1, Math.min(64, playingCount + queueCount)))
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(kit.getDisplayName() + " §f(" + (playingCount + queueCount) + "명)", NamedTextColor.AQUA, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("§8§m                       "),
                            Component.text("클릭하여 " + kit.getDisplayName() + " 듀얼에 참가하세요.", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("현재 플레이 중: " + playingCount + "명", NamedTextColor.GREEN).decoration(TextDecoration.ITALIC, false),
                            Component.text("현재 대기 중: " + queueCount + "명", NamedTextColor.YELLOW).decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§a[클릭] §f듀얼 큐 참가", NamedTextColor.YELLOW).decoration(TextDecoration.ITALIC, false),
                            Component.text("§8§m                       ")))
                    .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, queueCount > 0 ? true : null)
                    .build();
            
            inventory.setItemStack(slots[i], item);
        }

        // Back (slot 40)
        inventory.setItemStack(40, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        // Private Duel (1v1) (slot 42)
        inventory.setItemStack(42, ItemStack.builder(Material.DIAMOND_SWORD)
                .set(DataComponents.CUSTOM_NAME, Component.text("1대1 듀얼 신청", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("특정 플레이어에게 듀얼을 신청합니다.", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false),
                        Component.empty().decoration(TextDecoration.ITALIC, false),
                        Component.text("§e[클릭] §f상대 이름 입력", NamedTextColor.YELLOW).decoration(TextDecoration.ITALIC, false)))
                .build());
    }

    public void handleClick(Player player, int slot) {
        if (slot == 40) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        if (slot == 42) {
            org.qoneq.minestom.util.AnvilInputGUI.open(player, "상대 이름 입력", "플레이어명", (targetName) -> {
                Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);
                if (target == null) {
                    player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                    return;
                }
                DuelInviteGUI.open(player, target);
            });
            return;
        }

        PVPKit[] kits = PVPKit.values();
        int[] slots = GuiLayoutUtils.getCenteredSlots(kits.length, 5);
        for (int i = 0; i < kits.length && i < slots.length; i++) {
            if (slot == slots[i]) {
                PVPKit kit = kits[i];
                duelManager.joinQueue(player, kit);
                open(player); // Refresh
                break;
            }
        }
    }
}
