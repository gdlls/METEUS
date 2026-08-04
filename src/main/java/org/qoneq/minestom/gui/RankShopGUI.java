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

import java.util.ArrayList;
import java.util.List;

public class RankShopGUI {
    private final PlayerDataManager dataManager;
    private final org.qoneq.minestom.manager.RankManager rankManager;
    private MainMenuGUI mainMenuGUI;

    public RankShopGUI(PlayerDataManager dataManager, org.qoneq.minestom.manager.RankManager rankManager) {
        this.dataManager = dataManager;
        this.rankManager = rankManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    // 슬롯 (5행)
    private static final int SLOT_CURRENT = 13; // row 1 col 4 (상단 중앙)
    private static final int SLOT_BACK = 40;    // row 4 col 4 (하단 중앙)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW, GuiLayoutUtils.title("랭크 상점"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;

        Rank currentRank = stats.getRank();

        // 현재 내 랭크
        inventory.setItemStack(SLOT_CURRENT, ItemStack.builder(Material.EMERALD)
                .set(DataComponents.CUSTOM_NAME, Component.text("현재 내 랭크", NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        currentRank.getPrefixComponent().decoration(TextDecoration.ITALIC, false),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("보유 토큰: ", NamedTextColor.GRAY)
                                .append(Component.text(stats.getTokens(), NamedTextColor.YELLOW))))
                .build());

        List<Rank> purchasableRanks = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getTokenPrice() != -1 && r.ordinal() > currentRank.ordinal()) {
                purchasableRanks.add(r);
            }
        }

        if (!purchasableRanks.isEmpty()) {
            int startCol = GuiLayoutUtils.centeredStartCol(purchasableRanks.size());
            int slot = 18 + Math.max(1, startCol);

            for (Rank r : purchasableRanks) {
                List<Component> lore = new ArrayList<>();
                lore.add(r.getPrefixComponent());
                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line("가격: ", NamedTextColor.GRAY)
                        .append(Component.text(r.getTokenPrice() + " 토큰", NamedTextColor.YELLOW)));
                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line("[랭크 혜택]", NamedTextColor.GREEN));
                lore.add(GuiLayoutUtils.line("- 길드원 제한: ", NamedTextColor.WHITE)
                        .append(Component.text(r.getMaxGuildMembers() + "명", NamedTextColor.YELLOW)));
                lore.add(GuiLayoutUtils.line("- 친구 제한: ", NamedTextColor.WHITE)
                        .append(Component.text(r.getMaxFriends() + "명", NamedTextColor.YELLOW)));
                if (r.getShopDiscount() > 0) {
                    lore.add(GuiLayoutUtils.line("- 상점 할인: ", NamedTextColor.WHITE)
                            .append(Component.text(r.getShopDiscount() + "%", NamedTextColor.YELLOW)));
                }

                // 누적 혜택
                Rank[] allRanks = Rank.values();
                if (r.ordinal() > 0) {
                    Rank prevRank = allRanks[r.ordinal() - 1];
                    if (prevRank != Rank.DEFAULT) {
                        lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                                .append(Component.text(prevRank.name() + " 등급의 모든 혜택 포함", NamedTextColor.GREEN)));
                    }
                }

                // 랭크별 신규 혜택
                if (r == Rank.VIP) {
                    lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                            .append(Component.text("채팅 쿨타임 무제한", NamedTextColor.AQUA)));
                    lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                            .append(Component.text("닉네임 변경 가능", NamedTextColor.LIGHT_PURPLE)));
                } else if (r == Rank.MVP) {
                    lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                            .append(Component.text("닉네임 색상 변경 가능", NamedTextColor.LIGHT_PURPLE)));
                } else if (r == Rank.DIAMOND) {
                    lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                            .append(Component.text("길드 색상 변경 가능", NamedTextColor.GOLD)));
                } else if (r == Rank.ELITE) {
                    lore.add(GuiLayoutUtils.line("- ", NamedTextColor.WHITE)
                            .append(Component.text("전용 킬 메시지 사용 가능", NamedTextColor.RED)));
                }

                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line(
                        stats.getTokens() >= r.getTokenPrice() ? "클릭하여 구매 진행" : "토큰이 부족합니다",
                        stats.getTokens() >= r.getTokenPrice() ? NamedTextColor.GREEN : NamedTextColor.RED));

                inventory.setItemStack(slot++, ItemStack.builder(Material.NETHER_STAR)
                        .set(DataComponents.CUSTOM_NAME, Component.text(r.name() + " 랭크 구매", NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                        .set(DataComponents.LORE, lore)
                        .build());
            }
        } else {
            inventory.setItemStack(22, ItemStack.builder(Material.DRAGON_HEAD)
                    .set(DataComponents.CUSTOM_NAME, Component.text("최고 랭크 달성!", NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(GuiLayoutUtils.line(
                            "당신은 이미 최고의 명예를 누리고 있습니다.", NamedTextColor.GRAY)))
                    .build());
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        player.openInventory(inventory);
    }

    public void handlePurchase(Player player, int slot) {
        if (slot == SLOT_BACK) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;

        Rank currentRank = stats.getRank();
        List<Rank> purchasableRanks = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getTokenPrice() != -1 && r.ordinal() > currentRank.ordinal()) {
                purchasableRanks.add(r);
            }
        }

        int startCol = GuiLayoutUtils.centeredStartCol(purchasableRanks.size());
        int firstRankSlot = 18 + Math.max(1, startCol);
        int rankIdx = slot - firstRankSlot;

        if (rankIdx >= 0 && rankIdx < purchasableRanks.size()) {
            Rank targetRank = purchasableRanks.get(rankIdx);
            new RankPurchaseConfirmationGUI(dataManager, this, targetRank, rankManager).open(player);
        }
    }
}
