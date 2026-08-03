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

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW,
                Component.text("랭크 상점", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 45; i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 4 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null)
            return;

        Rank currentRank = stats.getRank();

        // Current Rank
        inventory.setItemStack(13, ItemStack.builder(Material.EMERALD)
                .set(DataComponents.CUSTOM_NAME, Component.text("현재 내 랭크", NamedTextColor.GREEN))
                .set(DataComponents.LORE, List.of(
                        currentRank.getPrefixComponent().decoration(TextDecoration.ITALIC, false),
                        Component.empty(),
                        Component.text("보유 토큰: ", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false)
                                .append(Component.text(stats.getTokens(), NamedTextColor.YELLOW)
                                        .decoration(TextDecoration.ITALIC, false))))
                .build());

        List<Rank> purchasableRanks = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getTokenPrice() != -1 && r.ordinal() > currentRank.ordinal()) {
                purchasableRanks.add(r);
            }
        }

        if (!purchasableRanks.isEmpty()) {
            int startCol = (9 - purchasableRanks.size()) / 2;
            int slot = 18 + Math.max(1, startCol);

            for (Rank r : purchasableRanks) {
                List<Component> lore = new ArrayList<>();
                lore.add(r.getPrefixComponent());
                lore.add(Component.empty());
                lore.add(Component.text("가격: ", NamedTextColor.GRAY)
                        .append(Component.text(r.getTokenPrice() + " 토큰", NamedTextColor.YELLOW)));
                lore.add(Component.empty());
                lore.add(Component.text("[랭크 혜택]", NamedTextColor.GREEN));
                lore.add(Component.text("- 길드원 제한: ", NamedTextColor.WHITE)
                        .append(Component.text(r.getMaxGuildMembers() + "명", NamedTextColor.YELLOW)));
                lore.add(Component.text("- 친구 제한: ", NamedTextColor.WHITE)
                        .append(Component.text(r.getMaxFriends() + "명", NamedTextColor.YELLOW)));
                if (r.getShopDiscount() > 0)
                    lore.add(Component.text("- 상점 할인: ", NamedTextColor.WHITE)
                            .append(Component.text(r.getShopDiscount() + "%", NamedTextColor.YELLOW)));

                // Show cumulative benefit line
                Rank[] allRanks = Rank.values();
                if (r.ordinal() > 0) {
                    Rank prevRank = allRanks[r.ordinal() - 1];
                    if (prevRank != Rank.DEFAULT) {
                        lore.add(Component.text("- ", NamedTextColor.WHITE)
                                .append(Component.text(prevRank.name() + " 등급의 모든 혜택 포함", NamedTextColor.GREEN)));
                    }
                }

                // Show new benefits introduced at this rank
                if (r == Rank.VIP) {
                    lore.add(Component.text("- ", NamedTextColor.WHITE)
                            .append(Component.text("채팅 쿨타임 무제한", NamedTextColor.AQUA)));
                    lore.add(Component.text("- ", NamedTextColor.WHITE)
                            .append(Component.text("닉네임 변경 가능", NamedTextColor.LIGHT_PURPLE)));
                } else if (r == Rank.MVP) {
                    lore.add(Component.text("- ", NamedTextColor.WHITE)
                            .append(Component.text("닉네임 색상 변경 가능", NamedTextColor.LIGHT_PURPLE)));
                } else if (r == Rank.DIAMOND) {
                    lore.add(Component.text("- ", NamedTextColor.WHITE)
                            .append(Component.text("길드 색상 변경 가능", NamedTextColor.GOLD)));
                } else if (r == Rank.ELITE) {
                    lore.add(Component.text("- ", NamedTextColor.WHITE)
                            .append(Component.text("전용 킬 메시지 사용 가능", NamedTextColor.RED)));
                }

                lore.add(Component.empty());

                if (stats.getTokens() >= r.getTokenPrice()) {
                    lore.add(Component.text("클릭하여 구매 진행", NamedTextColor.GREEN).decoration(TextDecoration.ITALIC,
                            false));
                } else {
                    lore.add(Component.text("토큰이 부족합니다", NamedTextColor.RED).decoration(TextDecoration.ITALIC, false));
                }

                inventory.setItemStack(slot++, ItemStack.builder(Material.NETHER_STAR)
                        .set(DataComponents.CUSTOM_NAME, Component.text(r.name() + " 랭크 구매", NamedTextColor.GOLD))
                        .set(DataComponents.LORE, lore)
                        .build());
            }
        } else {
            inventory.setItemStack(22, ItemStack.builder(Material.DRAGON_HEAD)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("최고 랭크 달성!", NamedTextColor.GOLD, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(Component.text("당신은 이미 최고의 명예를 누리고 있습니다.", NamedTextColor.GRAY)))
                    .build());
        }

        // Back button
        inventory.setItemStack(40, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    public void handlePurchase(Player player, int slot) {
        if (slot == 40) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null)
            return;

        Rank currentRank = stats.getRank();
        List<Rank> purchasableRanks = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getTokenPrice() != -1 && r.ordinal() > currentRank.ordinal()) {
                purchasableRanks.add(r);
            }
        }

        int startCol = (9 - purchasableRanks.size()) / 2;
        int firstRankSlot = 18 + Math.max(1, startCol);
        int rankIdx = slot - firstRankSlot;

        if (rankIdx >= 0 && rankIdx < purchasableRanks.size()) {
            Rank targetRank = purchasableRanks.get(rankIdx);
            new RankPurchaseConfirmationGUI(dataManager, this, targetRank, rankManager).open(player);
        }
    }
}
