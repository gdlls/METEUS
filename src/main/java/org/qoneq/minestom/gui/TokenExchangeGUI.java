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
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.ArrayList;
import java.util.List;

public class TokenExchangeGUI {
    private final PlayerDataManager playerDataManager;
    private MainMenuGUI mainMenuGUI;

    public TokenExchangeGUI(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("토큰 교환소", NamedTextColor.BLACK, TextDecoration.BOLD));

        PlayerStats stats = playerDataManager.getStats(player.getUuid());

        // Background
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        for (int i = 0; i < 27; i++) {
            inventory.setItemStack(i, filler);
        }

        // Info item
        inventory.setItemStack(4, ItemStack.builder(Material.SUNFLOWER)
                .set(DataComponents.CUSTOM_NAME, Component.text("내 정보", NamedTextColor.YELLOW, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("보유 토큰: ", NamedTextColor.GRAY)
                                .append(Component.text(stats.getTokens() + " 개", NamedTextColor.GOLD)),
                        Component.text("보유 코인: ", NamedTextColor.GRAY)
                                .append(Component.text(stats.getCoins() + " 코인", NamedTextColor.YELLOW)),
                        Component.empty(),
                        Component.text("교환 비율: ", NamedTextColor.GREEN)
                                .append(Component.text("1 토큰 ", NamedTextColor.GOLD))
                                .append(Component.text("= ", NamedTextColor.WHITE))
                                .append(Component.text("100 코인", NamedTextColor.YELLOW))))
                .build());

        // Convert options
        inventory.setItemStack(11, createConvertItem(100, 1, Material.GOLD_NUGGET));
        inventory.setItemStack(13, createConvertItem(1000, 10, Material.GOLD_INGOT));
        inventory.setItemStack(15, createConvertItem(10000, 100, Material.GOLD_BLOCK));

        // Close/Back
        inventory.setItemStack(22, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    private ItemStack createConvertItem(int coins, int tokens, Material material) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(tokens + " 토큰 구매", NamedTextColor.GREEN, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("클릭 시 ", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false)
                                .append(Component.text(coins + " 코인", NamedTextColor.YELLOW))
                                .append(Component.text("을 사용하여", NamedTextColor.GRAY)),
                        Component.text(tokens + " 토큰", NamedTextColor.GOLD).decoration(TextDecoration.ITALIC, false)
                                .append(Component.text("으로 교환합니다.", NamedTextColor.GRAY))))
                .build();
    }

    public void handleClick(Player player, int slot) {
        if (slot == 22) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        int coinsToSpend = 0;
        int tokensToGain = 0;

        if (slot == 11) {
            coinsToSpend = 100;
            tokensToGain = 1;
        } else if (slot == 13) {
            coinsToSpend = 1000;
            tokensToGain = 10;
        } else if (slot == 15) {
            coinsToSpend = 10000;
            tokensToGain = 100;
        }

        if (coinsToSpend > 0) {
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats.getCoins() >= coinsToSpend) {
                stats.setCoins(stats.getCoins() - coinsToSpend);
                stats.addTokens(tokensToGain);
                playerDataManager.save(player.getUuid());
                player.sendMessage(Component.text("[!] ", NamedTextColor.GREEN)
                        .append(Component.text(coinsToSpend + " 코인", NamedTextColor.YELLOW))
                        .append(Component.text("을 ", NamedTextColor.WHITE))
                        .append(Component.text(tokensToGain + " 토큰", NamedTextColor.GOLD))
                        .append(Component.text("으로 교환했습니다!", NamedTextColor.WHITE)));
                open(player); // Refresh GUI
            } else {
                player.sendMessage(Component.text("[!] 코인이 부족합니다. (필요: " + coinsToSpend + ")", NamedTextColor.RED));
                player.playSound(net.kyori.adventure.sound.Sound.sound(
                        net.minestom.server.sound.SoundEvent.ENTITY_VILLAGER_NO,
                        net.kyori.adventure.sound.Sound.Source.MASTER,
                        1f, 1f));
            }
        }
    }
}
