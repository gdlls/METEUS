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

        // 현재 내 랭크 (보유 혜택 전체 표기)
        List<Component> currentLore = new ArrayList<>();
        currentLore.add(currentRank.getPrefixComponent().decoration(TextDecoration.ITALIC, false));
        currentLore.add(GuiLayoutUtils.blank());
        currentLore.add(GuiLayoutUtils.line("보유 코인: ", NamedTextColor.GRAY)
                .append(Component.text(stats.getCoins(), NamedTextColor.YELLOW)));
        if (currentRank != Rank.DEFAULT) {
            currentLore.add(GuiLayoutUtils.blank());
            currentLore.add(GuiLayoutUtils.line("[보유 혜택]", NamedTextColor.GREEN));
            addRankBenefits(currentLore, currentRank);
        }
        inventory.setItemStack(SLOT_CURRENT, ItemStack.builder(Material.EMERALD)
                .set(DataComponents.CUSTOM_NAME, GuiLayoutUtils.gradientBold("현재 내 랭크", "#A5D6A7", "#2E7D32"))
                .set(DataComponents.LORE, currentLore)
                .build());

        List<Rank> purchasableRanks = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getCost() != -1 && r.getPrecedence() > currentRank.getPrecedence()) {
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
                        .append(Component.text(r.getCost() + " 코인", NamedTextColor.YELLOW)));
                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line("[혜택] (이전 랭크 포함)", NamedTextColor.GREEN));
                addRankBenefits(lore, r);
                if (r.getPrecedence() > Rank.VIP.getPrecedence()) {
                    lore.add(GuiLayoutUtils.line("(이전 랭크의 모든 혜택 포함)", NamedTextColor.GRAY));
                }

                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line(
                        stats.getCoins() >= r.getCost() ? "클릭하여 구매 진행" : "코인이 부족합니다",
                        stats.getCoins() >= r.getCost() ? NamedTextColor.GREEN : NamedTextColor.RED));

                inventory.setItemStack(slot++, ItemStack.builder(Material.NETHER_STAR)
                        .set(DataComponents.CUSTOM_NAME, Component.text(r.name() + " 랭크 구매", r.getColor(), TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                        .set(DataComponents.LORE, lore)
                        .build());
            }
        } else {
            inventory.setItemStack(22, ItemStack.builder(Material.DRAGON_HEAD)
                    .set(DataComponents.CUSTOM_NAME, GuiLayoutUtils.gradientBold("최고 랭크 달성!", "#FFD54F", "#F57F17"))
                    .set(DataComponents.LORE, List.of(GuiLayoutUtils.line(
                            "당신은 이미 최고의 명예를 누리고 있습니다.", NamedTextColor.GRAY)))
                    .build());
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        player.openInventory(inventory);
    }

    /**
     * 랭크의 전체 누적 혜택을 lore 에 추가한다. 상위 랭크는 하위 랭크 혜택을
     * 모두 포함하므로, 해당 랭크에서 실제 적용되는 혜택만 중복 없이 나열한다.
     */
    private void addRankBenefits(List<Component> lore, Rank rank) {
        lore.add(GuiLayoutUtils.line("- 파티 최대 인원: ", NamedTextColor.WHITE)
                .append(Component.text(rank.getMaxPartyMembers() + "명", NamedTextColor.YELLOW)));
        lore.add(GuiLayoutUtils.line("- 길드원 제한: ", NamedTextColor.WHITE)
                .append(Component.text(rank.getMaxGuildMembers() + "명", NamedTextColor.YELLOW)));
        lore.add(GuiLayoutUtils.line("- 친구 제한: ", NamedTextColor.WHITE)
                .append(Component.text(rank.getMaxFriends() + "명", NamedTextColor.YELLOW)));
        if (rank.getShopDiscount() > 0) {
            lore.add(GuiLayoutUtils.line("- 상점 할인: ", NamedTextColor.WHITE)
                    .append(Component.text(rank.getShopDiscount() + "%", NamedTextColor.YELLOW)));
        }
        // ── VIP+ 누적 혜택 (채팅 쿨타임 무제한은 ChatManager 의 VIP+ 하드코딩과 동일) ──
        if (rank.isAtLeast(Rank.VIP)) {
            lore.add(GuiLayoutUtils.line("- 채팅 쿨타임 무제한", NamedTextColor.AQUA));
        }
        if (rank.canNickname()) {
            lore.add(GuiLayoutUtils.line("- 닉네임 변경 가능", NamedTextColor.AQUA));
        }
        if (rank.canFly()) {
            lore.add(GuiLayoutUtils.line("- 로비 비행 기능", NamedTextColor.AQUA));
        }
        if (rank.canGuildColor()) {
            lore.add(GuiLayoutUtils.line("- 길드 색상 변경 가능", NamedTextColor.GOLD));
        }
        if (rank.isAtLeast(Rank.ELITE)) {
            lore.add(GuiLayoutUtils.line("- 전용 킬 메시지 사용 가능", NamedTextColor.RED));
        }
        if (rank.canRankColor()) {
            lore.add(GuiLayoutUtils.line("- 전용 랭크 색상 사용 가능", NamedTextColor.DARK_PURPLE));
        }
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
            if (r.getCost() != -1 && r.getPrecedence() > currentRank.getPrecedence()) {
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
