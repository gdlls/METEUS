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

public class StatsGUI {
        private final PlayerDataManager dataManager;
        private MainMenuGUI mainMenuGUI;

        public StatsGUI(PlayerDataManager dataManager, MainMenuGUI mainMenuGUI) {
                this.dataManager = dataManager;
                this.mainMenuGUI = mainMenuGUI;
        }

        private QuestGUI questGUI;
        private FriendGUI friendGUI;
        private RankingGUI rankingGUI;

        public void setQuestGUI(QuestGUI questGUI) { this.questGUI = questGUI; }
        public void setFriendGUI(FriendGUI friendGUI) { this.friendGUI = friendGUI; }
        public void setRankingGUI(RankingGUI rankingGUI) { this.rankingGUI = rankingGUI; }

        public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
                this.mainMenuGUI = mainMenuGUI;
        }

        public void open(Player viewer, Player target) {
                PlayerStats stats = dataManager.getStats(target.getUuid());
                if (stats == null)
                        return;

                Component title = viewer.equals(target) ? 
                        Component.text("내 통계", NamedTextColor.DARK_GRAY, TextDecoration.BOLD) :
                        Component.text("통계: ", NamedTextColor.DARK_GRAY, TextDecoration.BOLD)
                                .append(Component.text(target.getUsername(), NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, title);

                ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.empty().decoration(TextDecoration.ITALIC, false))
                                .build();
                ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.empty().decoration(TextDecoration.ITALIC, false))
                                .build();

                for (int i = 0; i < 54; i++) {
                        int row = i / 9;
                        int col = i % 9;
                        if (row == 0 || row == 5 || col == 0 || col == 8) {
                                inventory.setItemStack(i, border);
                        } else {
                                inventory.setItemStack(i, filler);
                        }
                }

                // Profile Head (13)
                inventory.setItemStack(13, ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.PROFILE, new net.minestom.server.network.player.ResolvableProfile(target.getSkin()))
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text(target.getUsername(), NamedTextColor.AQUA,
                                                                TextDecoration.BOLD)
                                                                 .append(Component.text("님의 프로필",
                                                                                 NamedTextColor.WHITE))
                                                                 .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("랭크: ", NamedTextColor.GRAY)
                                                                .append(stats.getRank().getPrefixComponent())
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("길드: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                stats.getClan().isEmpty() ? "없음"
                                                                                                : stats.getClan(),
                                                                                NamedTextColor.WHITE))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                                Component.text("클릭하여 친구 목록 보기", NamedTextColor.YELLOW)
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Combat Stats (20)
                inventory.setItemStack(20, ItemStack.builder(Material.DIAMOND_SWORD)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("전투 통계", NamedTextColor.RED, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("킬: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getKills(),
                                                                                NamedTextColor.GREEN))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("데스: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getDeaths(),
                                                                                NamedTextColor.RED))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("킬뎃: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                String.format("%.2f",
                                                                                                stats.getKDRatio()),
                                                                                NamedTextColor.WHITE))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                                Component.text("최고 킬스트릭: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getBestKillstreak(), NamedTextColor.GOLD))
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Economy Stats (22)
                inventory.setItemStack(22, ItemStack.builder(Material.EMERALD)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("경제 통계", NamedTextColor.YELLOW, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("보유 코인: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getCoins(),
                                                                                NamedTextColor.GOLD))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("보유 토큰: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getTokens(),
                                                                                NamedTextColor.YELLOW))
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Achievements (23) - Placeholder
                inventory.setItemStack(23, ItemStack.builder(Material.BOOK)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("업적 시스템", NamedTextColor.GREEN, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("완료한 퀘스트: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getCompletedQuests().size(), NamedTextColor.GREEN))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("완료한 주간 퀘스트: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getCompletedPeriodicQuests().size(), NamedTextColor.YELLOW))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                                Component.text("전체 업적을 보려면 클릭", NamedTextColor.YELLOW)
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Ranking Board (24)
                inventory.setItemStack(24, ItemStack.builder(Material.GOLD_BLOCK)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("랭킹 보드", NamedTextColor.GOLD, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("서버 내 전체 랭킹을", NamedTextColor.GRAY)
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("확인하러 이동합니다.", NamedTextColor.GRAY)
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                                Component.text("클릭하여 이동", NamedTextColor.YELLOW)
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Play Time (21)
                inventory.setItemStack(21, ItemStack.builder(Material.CLOCK)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("플레이 기록", NamedTextColor.AQUA, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.text("총 플레이: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                stats.getTotalPlayTimeHours() + "시간",
                                                                                NamedTextColor.WHITE))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.text("이달의 플레이: ", NamedTextColor.GRAY)
                                                                .append(Component.text((stats.getMonthlyPlayTime() / 3600000) + "시간", NamedTextColor.WHITE))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                                Component.text("최근 접속: ", NamedTextColor.GRAY)
                                                                .append(Component.text("Just now", NamedTextColor.GREEN))
                                                                .decoration(TextDecoration.ITALIC, false)))
                                .build());

                // Tier & ELO (31)
                List<Component> tierLore = new java.util.ArrayList<>();
                tierLore.add(Component.text("대표 티어: ", NamedTextColor.GRAY)
                                .append(stats.getTier().getPrefixComponent())
                                .append(Component.text(" (" + stats.getAverageKitElo() + " 점)", NamedTextColor.WHITE))
                                .decoration(TextDecoration.ITALIC, false));
                tierLore.add(Component.empty().decoration(TextDecoration.ITALIC, false));
                tierLore.add(Component.text("--- 킷별 티어 ---", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false));
                for (org.qoneq.minestom.kit.PVPKit kit : org.qoneq.minestom.kit.PVPKit.values()) {
                        tierLore.add(Component.text(kit.getDisplayName() + ": ", NamedTextColor.GRAY)
                                        .append(stats.getKitTier(kit).getPrefixComponent())
                                        .append(Component.text(" (" + stats.getKitElo(kit) + " 점)", NamedTextColor.WHITE))
                                        .decoration(TextDecoration.ITALIC, false));
                }

                inventory.setItemStack(31, ItemStack.builder(Material.DIAMOND)
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("티어 정보", NamedTextColor.AQUA, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, tierLore)
                                .build());

                // Back Button (49)
                inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .build());

                viewer.openInventory(inventory);
        }

        public void handleClick(Player player, int slot) {
                if (slot == 49) {
                        if (mainMenuGUI != null) {
                                mainMenuGUI.open(player);
                        } else {
                                player.closeInventory();
                        }
                }
        }
}
