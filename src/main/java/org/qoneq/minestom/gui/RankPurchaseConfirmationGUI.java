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

    // 슬롯 (3행) — 좌우 대칭 페어
    private static final int SLOT_CONFIRM = 11; // col 2 (좌)
    private static final int SLOT_CANCEL = 15;  // col 6 (우)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                GuiLayoutUtils.title("랭크 구매 확인: " + targetRank.name()));
        GuiLayoutUtils.applyChrome(inventory);

        inventory.setItemStack(SLOT_CONFIRM, ItemStack.builder(Material.LIME_CONCRETE)
                .set(DataComponents.CUSTOM_NAME, Component.text("[구매 확정]", NamedTextColor.GREEN, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("정말로 구매하시겠습니까?", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("가격: ", NamedTextColor.GRAY)
                                .append(Component.text(targetRank.getTokenPrice() + " 토큰", NamedTextColor.YELLOW)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 구매 진행", NamedTextColor.YELLOW)))
                .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, true)
                .build());

        inventory.setItemStack(SLOT_CANCEL, GuiLayoutUtils.namedButton(
                Material.BARRIER, "뒤로가기", NamedTextColor.WHITE,
                List.of(
                        GuiLayoutUtils.line("구매를 취소하고 돌아갑니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 뒤로 가기", NamedTextColor.YELLOW))));

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_CANCEL) {
            GuiLayoutUtils.playBack(player);
            rankShopGUI.open(player);
            return;
        }

        if (slot == SLOT_CONFIRM) {
            PlayerStats stats = dataManager.getStats(player.getUuid());
            if (stats == null)
                return;

            if (stats.getTokens() >= targetRank.getTokenPrice()) {
                stats.setTokens(stats.getTokens() - targetRank.getTokenPrice());
                stats.setRank(targetRank);
                dataManager.saveImmediate(stats.getUuid());

                GuiLayoutUtils.playSuccess(player);
                player.sendMessage(
                        Component.text("축하합니다! " + targetRank.name() + " 랭크를 구매했습니다.", NamedTextColor.GREEN));

                if (rankManager != null) {
                    rankManager.updatePlayerDisplay(player.getUuid());
                } else {
                    player.setDisplayName(targetRank.getPrefixComponent().append(Component.text(player.getUsername())));
                }

                rankShopGUI.open(player);
            } else {
                GuiLayoutUtils.playDeny(player);
                player.sendMessage(Component.text("토큰이 부족합니다.", NamedTextColor.RED));
                player.closeInventory();
            }
        }
    }
}
