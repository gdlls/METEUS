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
import org.qoneq.minestom.rank.Rank;

import java.util.List;

public class RankPurchaseConfirmationGUI {
    private final PlayerDataManager dataManager;
    private final RankShopGUI rankShopGUI;
    private final Rank targetRank;
    private final org.qoneq.minestom.manager.RankManager rankManager;

    public RankPurchaseConfirmationGUI(PlayerDataManager dataManager, RankShopGUI rankShopGUI, Rank targetRank,
            org.qoneq.minestom.manager.RankManager rankManager) {
        this.dataManager = dataManager;
        this.rankShopGUI = rankShopGUI;
        this.targetRank = targetRank;
        this.rankManager = rankManager;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("랭크 구매 확인: " + targetRank.name(), NamedTextColor.BLACK));

        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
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

        // Confirm Button (11)
        inventory.setItemStack(11, ItemStack.builder(Material.LIME_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("[구매 확정]", NamedTextColor.GREEN, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("정말로 구매하시겠습니까?", NamedTextColor.GRAY),
                        Component.text("가격: ", NamedTextColor.GRAY)
                                .append(Component.text(targetRank.getTokenPrice() + " 토큰", NamedTextColor.YELLOW)),
                        Component.empty(),
                        Component.text("클릭하여 구매 진행", NamedTextColor.YELLOW)))
                .build());

        // Cancel Button (15)
        inventory.setItemStack(15, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("구매를 취소하고 돌아갑니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("클릭하여 뒤로 가기", NamedTextColor.YELLOW)))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == 15) {
            rankShopGUI.open(player);
            return;
        }

        if (slot == 11) {
            PlayerStats stats = dataManager.getStats(player.getUuid());
            if (stats == null)
                return;

            if (stats.getTokens() >= targetRank.getTokenPrice()) {
                stats.setTokens(stats.getTokens() - targetRank.getTokenPrice());
                stats.setRank(targetRank);
                dataManager.saveImmediate(stats.getUuid());

                player.sendMessage(
                        Component.text("축하합니다! " + targetRank.name() + " 랭크를 구매했습니다.", NamedTextColor.GREEN));

                if (rankManager != null) {
                    rankManager.updatePlayerDisplay(player.getUuid());
                } else {
                    player.setDisplayName(targetRank.getPrefixComponent().append(Component.text(player.getUsername())));
                }

                rankShopGUI.open(player);
            } else {
                player.sendMessage(Component.text("토큰이 부족합니다.", NamedTextColor.RED));
                player.closeInventory();
            }
        }
    }
}
