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
        private ShopGUI shopGUI;

        public void setQuestGUI(QuestGUI questGUI) { this.questGUI = questGUI; }
        public void setFriendGUI(FriendGUI friendGUI) { this.friendGUI = friendGUI; }
        public void setRankingGUI(RankingGUI rankingGUI) { this.rankingGUI = rankingGUI; }
        public void setShopGUI(ShopGUI shopGUI) { this.shopGUI = shopGUI; }

        public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
                this.mainMenuGUI = mainMenuGUI;
        }

        // 슬롯 (6행)
        // 상단 프로필
        private static final int SLOT_PROFILE = 13;
        // 메인 통계 (행 2, 가운데 5슬롯)
        private static final int SLOT_COMBAT = 20;
        private static final int SLOT_PLAYTIME = 21;
        private static final int SLOT_ECONOMY = 22;
        private static final int SLOT_TIER = 23;
        private static final int SLOT_RANKING = 24;
        // 보조 (행 3, 가운데 2슬롯)
        private static final int SLOT_QUESTS = 30;
        private static final int SLOT_FRIENDS = 32;
        // 하단 컨트롤
        private static final int SLOT_BACK = 49;

        public void open(Player viewer, Player target) {
                PlayerStats stats = dataManager.getStats(target.getUuid());
                if (stats == null)
                        return;

                Component title = viewer.equals(target)
                        ? GuiLayoutUtils.title("내 통계")
                        : GuiLayoutUtils.title("통계: ").append(Component.text(target.getUsername(), NamedTextColor.WHITE));

                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, title);
                GuiLayoutUtils.applyChrome(inventory);

                inventory.setItemStack(SLOT_PROFILE, buildProfileHead(target, stats));
                inventory.setItemStack(SLOT_COMBAT, buildCombatItem(stats));
                inventory.setItemStack(SLOT_PLAYTIME, buildPlayTimeItem(stats));
                inventory.setItemStack(SLOT_ECONOMY, buildEconomyItem(stats));
                inventory.setItemStack(SLOT_TIER, buildTierItem(stats));
                inventory.setItemStack(SLOT_RANKING, buildRankingItem());
                inventory.setItemStack(SLOT_QUESTS, buildQuestsItem(stats));
                inventory.setItemStack(SLOT_FRIENDS, buildFriendsItem());
                inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

                GuiLayoutUtils.playOpen(viewer);
                viewer.openInventory(inventory);
        }

        private ItemStack buildProfileHead(Player target, PlayerStats stats) {
                return ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.PROFILE,
                                                new net.minestom.server.network.player.ResolvableProfile(target.getSkin()))
                                .set(DataComponents.CUSTOM_NAME,
                                                GuiLayoutUtils.gradientBold(target.getUsername() + " 님의 프로필",
                                                                "#80DEEA", "#00838F"))
                                .set(DataComponents.LORE, List.of(
                                                GuiLayoutUtils.line("랭크: ", NamedTextColor.GRAY)
                                                                .append(org.qoneq.minestom.manager.RankManager.getRankPrefix(
                                                                                target.getUuid(),
                                                                                org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                                                                                                target.getUuid(), stats.getRank())))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                GuiLayoutUtils.line("길드: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                stats.getClan().isEmpty() ? "없음" : stats.getClan(),
                                                                                NamedTextColor.WHITE))
                                                                .decoration(TextDecoration.ITALIC, false),
                                                GuiLayoutUtils.blank(),
                                                GuiLayoutUtils.line("클릭하여 친구 목록 보기", NamedTextColor.YELLOW)))
                                .build();
        }

        private ItemStack buildCombatItem(PlayerStats stats) {
                return GuiLayoutUtils.namedButton(Material.DIAMOND_SWORD, "전투 통계", NamedTextColor.RED,
                        List.of(
                                GuiLayoutUtils.line("킬: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getKills(), NamedTextColor.GREEN)),
                                GuiLayoutUtils.line("데스: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getDeaths(), NamedTextColor.RED)),
                                GuiLayoutUtils.line("킬뎃: ", NamedTextColor.GRAY)
                                        .append(Component.text(String.format("%.2f", stats.getKDRatio()), NamedTextColor.WHITE)),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("최고 킬스트릭: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getBestKillstreak(), NamedTextColor.GOLD))));
        }

        private ItemStack buildPlayTimeItem(PlayerStats stats) {
                return GuiLayoutUtils.namedButton(Material.CLOCK, "플레이 기록", NamedTextColor.AQUA,
                        List.of(
                                GuiLayoutUtils.line("총 플레이: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getTotalPlayTimeHours() + "시간", NamedTextColor.WHITE)),
                                GuiLayoutUtils.line("이달의 플레이: ", NamedTextColor.GRAY)
                                        .append(Component.text((stats.getMonthlyPlayTime() / 3600000) + "시간", NamedTextColor.WHITE)),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("최근 접속: ", NamedTextColor.GRAY)
                                        .append(Component.text("Just now", NamedTextColor.GREEN))));
        }

        private ItemStack buildEconomyItem(PlayerStats stats) {
                return GuiLayoutUtils.namedButton(Material.EMERALD, "경제 통계", NamedTextColor.YELLOW,
                        List.of(
                                GuiLayoutUtils.line("보유 코인: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getCoins(), NamedTextColor.GOLD)),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("클릭하여 상점 열기", NamedTextColor.YELLOW)));
        }

        private ItemStack buildQuestsItem(PlayerStats stats) {
                return GuiLayoutUtils.namedButton(Material.BOOK, "퀘스트 / 업적", NamedTextColor.GREEN,
                        List.of(
                                GuiLayoutUtils.line("완료한 퀘스트: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getCompletedQuests().size(), NamedTextColor.GREEN)),
                                GuiLayoutUtils.line("완료한 주간 퀘스트: ", NamedTextColor.GRAY)
                                        .append(Component.text(stats.getCompletedPeriodicQuests().size(), NamedTextColor.YELLOW)),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("클릭하여 퀘스트 목록 보기", NamedTextColor.YELLOW)));
        }

        private ItemStack buildFriendsItem() {
                return GuiLayoutUtils.namedButton(Material.PLAYER_HEAD, "친구 목록", NamedTextColor.WHITE,
                        List.of(
                                GuiLayoutUtils.line("친구 목록과 요청을 확인합니다.", NamedTextColor.GRAY),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("클릭하여 열기", NamedTextColor.YELLOW)));
        }

        private ItemStack buildRankingItem() {
                return GuiLayoutUtils.namedButton(Material.GOLD_BLOCK, "순위표", NamedTextColor.GOLD,
                        List.of(
                                GuiLayoutUtils.line("서버 내 전체 순위를", NamedTextColor.GRAY),
                                GuiLayoutUtils.line("확인하러 이동합니다.", NamedTextColor.GRAY),
                                GuiLayoutUtils.blank(),
                                GuiLayoutUtils.line("클릭하여 이동", NamedTextColor.YELLOW)));
        }

        private ItemStack buildTierItem(PlayerStats stats) {
                List<Component> tierLore = new ArrayList<>();
                tierLore.add(GuiLayoutUtils.line("대표 티어: ", NamedTextColor.GRAY)
                                .append(stats.getTier().getPrefixComponent())
                                .append(Component.text(" (" + stats.getAverageKitElo() + " 점)", NamedTextColor.WHITE)));
                tierLore.add(GuiLayoutUtils.blank());
                tierLore.add(Component.text("--- 킷별 티어 ---", NamedTextColor.YELLOW, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false));
                for (org.qoneq.minestom.kit.PVPKit kit : org.qoneq.minestom.kit.PVPKit.values()) {
                        tierLore.add(GuiLayoutUtils.line(kit.getDisplayName() + ": ", NamedTextColor.GRAY)
                                        .append(stats.getKitTier(kit).getPrefixComponent())
                                        .append(Component.text(" (" + stats.getKitElo(kit) + " 점)", NamedTextColor.WHITE)));
                }
                return GuiLayoutUtils.namedButton(Material.DIAMOND, "티어 정보", NamedTextColor.AQUA, tierLore);
        }

        public void handleClick(Player player, int slot) {
                switch (slot) {
                        case SLOT_BACK -> {
                                GuiLayoutUtils.playBack(player);
                                if (mainMenuGUI != null) {
                                        mainMenuGUI.open(player);
                                } else {
                                        player.closeInventory();
                                }
                        }
                        case SLOT_QUESTS -> {
                                if (questGUI != null) {
                                        GuiLayoutUtils.playClick(player);
                                        questGUI.open(player);
                                }
                        }
                        case SLOT_RANKING -> {
                                if (rankingGUI != null) {
                                        GuiLayoutUtils.playClick(player);
                                        rankingGUI.open(player);
                                }
                        }
                        case SLOT_FRIENDS, SLOT_PROFILE -> {
                                if (friendGUI != null) {
                                        GuiLayoutUtils.playClick(player);
                                        friendGUI.open(player);
                                }
                        }
                        case SLOT_ECONOMY -> {
                                if (shopGUI != null) {
                                        GuiLayoutUtils.playClick(player);
                                        shopGUI.open(player);
                                } else {
                                        GuiLayoutUtils.playDeny(player);
                                }
                        }
                        default -> { /* 정보 전용 슬롯 */ }
                }
        }
}
