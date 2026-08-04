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

    // 슬롯 (3행) — 상단 정보 + 가운데 3슬롯 교환 + 하단 컨트롤
    private static final int SLOT_INFO = 4;     // row 0 col 4 (상단 중앙)
    private static final int SLOT_SMALL = 11;   // col 2 (소량)
    private static final int SLOT_MEDIUM = 13;  // col 4 (중간, 중앙)
    private static final int SLOT_LARGE = 15;   // col 6 (대량)
    private static final int SLOT_BACK = 22;    // col 4 (하단 중앙)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                GuiLayoutUtils.title("토큰 교환소"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats == null) return;

        inventory.setItemStack(SLOT_INFO, buildInfoItem(stats));
        inventory.setItemStack(SLOT_SMALL, buildConvertItem(100, 1, Material.GOLD_NUGGET));
        inventory.setItemStack(SLOT_MEDIUM, buildConvertItem(1000, 10, Material.GOLD_INGOT));
        inventory.setItemStack(SLOT_LARGE, buildConvertItem(10000, 100, Material.GOLD_BLOCK));
        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack buildInfoItem(PlayerStats stats) {
        return ItemStack.builder(Material.SUNFLOWER)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("내 정보", NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("보유 토큰: ", NamedTextColor.GRAY)
                                .append(Component.text(stats.getTokens() + " 개", NamedTextColor.GOLD)),
                        GuiLayoutUtils.line("보유 코인: ", NamedTextColor.GRAY)
                                .append(Component.text(stats.getCoins() + " 코인", NamedTextColor.YELLOW)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("교환 비율: ", NamedTextColor.GREEN)
                                .append(Component.text("1 토큰 ", NamedTextColor.GOLD))
                                .append(Component.text("= ", NamedTextColor.WHITE))
                                .append(Component.text("100 코인", NamedTextColor.YELLOW))))
                .build();
    }

    private ItemStack buildConvertItem(int coins, int tokens, Material material) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(tokens + " 토큰 구매", NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("클릭 시 ", NamedTextColor.GRAY)
                                .append(Component.text(coins + " 코인", NamedTextColor.YELLOW))
                                .append(Component.text("을 사용하여", NamedTextColor.GRAY)),
                        Component.text(tokens + " 토큰", NamedTextColor.GOLD)
                                .append(Component.text("으로 교환합니다.", NamedTextColor.GRAY))
                                .decoration(TextDecoration.ITALIC, false)))
                .build();
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        int coinsToSpend = 0;
        int tokensToGain = 0;

        switch (slot) {
            case SLOT_SMALL -> { coinsToSpend = 100; tokensToGain = 1; }
            case SLOT_MEDIUM -> { coinsToSpend = 1000; tokensToGain = 10; }
            case SLOT_LARGE -> { coinsToSpend = 10000; tokensToGain = 100; }
            default -> { return; }
        }

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats.getCoins() >= coinsToSpend) {
            stats.setCoins(stats.getCoins() - coinsToSpend);
            stats.addTokens(tokensToGain);
            playerDataManager.save(player.getUuid());
            GuiLayoutUtils.playSuccess(player);
            player.sendMessage(Component.text("[!] ", NamedTextColor.GREEN)
                    .append(Component.text(coinsToSpend + " 코인", NamedTextColor.YELLOW))
                    .append(Component.text("을 ", NamedTextColor.WHITE))
                    .append(Component.text(tokensToGain + " 토큰", NamedTextColor.GOLD))
                    .append(Component.text("으로 교환했습니다!", NamedTextColor.WHITE)));
            open(player); // Refresh GUI
        } else {
            GuiLayoutUtils.playDeny(player);
            player.sendMessage(Component.text("[!] 코인이 부족합니다. (필요: " + coinsToSpend + ")", NamedTextColor.RED));
        }
    }
}
