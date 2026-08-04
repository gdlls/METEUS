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
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.List;

public class MainMenuGUI {
        private final PlayerDataManager dataManager;
        private final RankingGUI rankingGUI;
        private final FriendGUI friendGUI;
        private final PartyGUI partyGUI;
        private final CosmeticMenuGUI cosmeticMenuGUI;
        private final GuildGUI guildGUI;
        private final TokenExchangeGUI tokenExchangeGUI;
        private StatsGUI statsGUI;
        private final RankShopGUI rankShopGUI;
        private final SettingsGUI settingsGUI;
        private final KitCustomizationSelectionGUI kitSelectionGUI;
        private final DuelManager duelManager;

        public MainMenuGUI(PlayerDataManager dataManager, RankingGUI rankingGUI, FriendGUI friendGUI, PartyGUI partyGUI,
                        CosmeticMenuGUI cosmeticMenuGUI, GuildGUI guildGUI, TokenExchangeGUI tokenExchangeGUI,
                        RankShopGUI rankShopGUI, SettingsGUI settingsGUI,
                        KitCustomizationSelectionGUI kitSelectionGUI, DuelManager duelManager) {
                this.dataManager = dataManager;
                this.rankingGUI = rankingGUI;
                this.friendGUI = friendGUI;
                this.partyGUI = partyGUI;
                this.cosmeticMenuGUI = cosmeticMenuGUI;
                this.guildGUI = guildGUI;
                this.tokenExchangeGUI = tokenExchangeGUI;
                this.rankShopGUI = rankShopGUI;
                this.settingsGUI = settingsGUI;
                this.kitSelectionGUI = kitSelectionGUI;
                this.duelManager = duelManager;
                // statsGUI 는 Main 에서 setStatsGUI() 로 연결됩니다 (버튼 배선 포함).
        }

        public void setStatsGUI(StatsGUI statsGUI) {
                this.statsGUI = statsGUI;
        }

        // ── 메인 메뉴 슬롯 (6행) ────────────────────────────────────────
        // 상단 헤더
        private static final int SLOT_PROFILE = 4;
        // 메인 액션 (행 2, 가운데 5슬롯)
        private static final int SLOT_RANKING = 20;
        private static final int SLOT_COSMETIC = 21;
        private static final int SLOT_RANK_SHOP = 22;
        private static final int SLOT_TOKEN_EXCHANGE = 23;
        private static final int SLOT_KIT_CUSTOM = 24;
        // 소셜 액션 (행 3, 가운데 3슬롯)
        private static final int SLOT_FRIEND = 30;
        private static final int SLOT_GUILD = 31;
        private static final int SLOT_PARTY = 32;
        // 하단 컨트롤 (행 5, 좌우 대칭 페어)
        private static final int SLOT_SETTINGS = GuiLayoutUtils.BOTTOM_LEFT;  // 47
        private static final int SLOT_CLOSE = GuiLayoutUtils.BOTTOM_RIGHT;    // 51

        // ── 듀얼 킷 그리드 슬롯 (6행) ──────────────────────────────────
        private static final int DUEL_TITLE = 4;
        private static final int DUEL_BACK = GuiLayoutUtils.BOTTOM_LEFT;   // 47 (col 2)
        private static final int DUEL_INVITE = GuiLayoutUtils.BOTTOM_RIGHT; // 51 (col 6)
        private static final int[] DUEL_KIT_SLOTS = {
                19, 20, 21, 22, 23, 24, 25, // row 2 cols 1-7
                28, 29, 30, 31, 32, 33, 34  // row 3 cols 1-7
        };

        public void open(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("메인 메뉴"));
                GuiLayoutUtils.applyChrome(inventory);

                PlayerStats stats = dataManager.getStats(player.getUuid());
                if (stats == null)
                        return;

                inventory.setItemStack(SLOT_PROFILE, buildProfileHead(player, stats));

                inventory.setItemStack(SLOT_RANKING,
                                buildMenuItem(Material.GOLD_BLOCK, "랭킹 보드", "서버 최고의 실력자들을 확인하세요."));
                inventory.setItemStack(SLOT_COSMETIC,
                                buildMenuItem(Material.SUNFLOWER, "치장품 메뉴", "나만의 특별한 효과를 설정하세요."));
                inventory.setItemStack(SLOT_RANK_SHOP,
                                buildMenuItem(Material.NETHER_STAR, "랭크 상점", "토큰으로 특별한 랭크를 구매하세요."));
                inventory.setItemStack(SLOT_TOKEN_EXCHANGE,
                                buildMenuItem(Material.EMERALD, "토큰 교환소", "코인을 토큰으로 교환하세요."));
                inventory.setItemStack(SLOT_KIT_CUSTOM,
                                buildMenuItem(Material.CHEST, "킷 커스터마이징", "킷의 아이템 위치를 변경하세요."));

                inventory.setItemStack(SLOT_FRIEND,
                                buildMenuItem(Material.PLAYER_HEAD, "친구 관리", "친구 목록과 요청을 확인하세요."));
                inventory.setItemStack(SLOT_GUILD,
                                buildMenuItem(Material.WHITE_BANNER, "길드 시스템", "길드원들과 협력하고 성장하세요."));
                inventory.setItemStack(SLOT_PARTY,
                                buildMenuItem(Material.RED_BED, "파티 메뉴", "친구들과 파티를 맺고 플레이하세요."));

                inventory.setItemStack(SLOT_SETTINGS,
                                buildMenuItem(Material.REPEATER, "환경 설정", "게임 설정을 변경합니다."));
                inventory.setItemStack(SLOT_CLOSE, GuiLayoutUtils.closeButton());

                GuiLayoutUtils.playOpen(player);
                player.openInventory(inventory);
        }

        private ItemStack buildProfileHead(Player player, PlayerStats stats) {
                return ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.PROFILE,
                                                new net.minestom.server.network.player.ResolvableProfile(
                                                                player.getSkin()))
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text(player.getUsername() + " 님의 정보",
                                                                NamedTextColor.WHITE, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                GuiLayoutUtils.blank(),
                                                GuiLayoutUtils.line("랭크: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getRank().getDisplayName(),
                                                                                stats.getRank().getColor())),
                                                GuiLayoutUtils.line("토큰: ", NamedTextColor.GRAY)
                                                                .append(Component.text(stats.getTokens() + " 개",
                                                                                NamedTextColor.YELLOW)),
                                                GuiLayoutUtils.line("킬뎃: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                String.format("%.2f", stats.getKDRatio()),
                                                                                NamedTextColor.WHITE)),
                                                GuiLayoutUtils.blank(),
                                                GuiLayoutUtils.line("클릭하여 상세 통계 보기", NamedTextColor.YELLOW)))
                                .build();
        }

        private ItemStack buildMenuItem(Material material, String label, String description) {
                return GuiLayoutUtils.buttonWithDescription(material, label, description, "클릭하여 열기");
        }

        public void handleClick(Player player, int slot) {
                if (slot != SLOT_CLOSE) GuiLayoutUtils.playClick(player);
                switch (slot) {
                        case SLOT_PROFILE -> statsGUI.open(player, player);
                        case SLOT_RANKING -> rankingGUI.open(player);
                        case SLOT_COSMETIC -> cosmeticMenuGUI.open(player);
                        case SLOT_RANK_SHOP -> rankShopGUI.open(player);
                        case SLOT_TOKEN_EXCHANGE -> tokenExchangeGUI.open(player);
                        case SLOT_KIT_CUSTOM -> kitSelectionGUI.open(player);
                        case SLOT_FRIEND -> friendGUI.open(player);
                        case SLOT_GUILD -> guildGUI.open(player);
                        case SLOT_PARTY -> partyGUI.open(player);
                        case SLOT_SETTINGS -> settingsGUI.open(player);
                        case SLOT_CLOSE -> player.closeInventory();
                }
        }

        /**
         * Open grid-based kit selection GUI for duels.
         * 6행 레이아웃: 상단 타이틀, 중앙 2행 x 7열의 킷 그리드, 하단 좌·우 대칭 버튼.
         */
        public void openDuelKitGrid(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("듀얼 킷 선택"));
                GuiLayoutUtils.applyChrome(inventory);

                inventory.setItemStack(DUEL_TITLE, ItemStack.builder(Material.GOLD_BLOCK)
                                .set(DataComponents.CUSTOM_NAME, Component
                                                .text("⚔ 듀얼 매치 ⚔", NamedTextColor.GOLD, TextDecoration.BOLD)
                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(GuiLayoutUtils.line(
                                                "원하는 킷을 선택하여 대기열에 참가하세요.", NamedTextColor.GRAY)))
                                .build());

                PVPKit[] kits = PVPKit.values();
                for (int i = 0; i < kits.length && i < DUEL_KIT_SLOTS.length; i++) {
                        PVPKit kit = kits[i];
                        int slot = DUEL_KIT_SLOTS[i];
                        int playingCount = duelManager.getPlayingCount(kit);
                        int queueCount = duelManager.getQueueCount(kit);
                        int dailyStreak = getDailyStreak(player, kit);

                        List<String> topStreaks = getTopStreaks(kit, 3);

                        List<Component> lore = new java.util.ArrayList<>();
                        lore.add(GuiLayoutUtils.blank());
                        lore.add(GuiLayoutUtils.line("현재 플레이: ", NamedTextColor.GRAY)
                                        .append(Component.text(playingCount + "명", NamedTextColor.WHITE)));
                        lore.add(GuiLayoutUtils.line("대기 중: ", NamedTextColor.GRAY)
                                        .append(Component.text(queueCount + "명", NamedTextColor.AQUA)));
                        lore.add(GuiLayoutUtils.blank());
                        lore.add(GuiLayoutUtils.line("내 오늘 연승: ", NamedTextColor.GRAY)
                                        .append(Component.text(dailyStreak + "승", NamedTextColor.YELLOW)));

                        if (!topStreaks.isEmpty()) {
                                lore.add(GuiLayoutUtils.blank());
                                lore.add(Component.text("상위 연승자", NamedTextColor.GOLD, TextDecoration.BOLD)
                                                .decoration(TextDecoration.ITALIC, false));
                                for (int j = 0; j < topStreaks.size(); j++) {
                                        String[] parts = topStreaks.get(j).split(":");
                                        NamedTextColor numColor = j == 1 ? NamedTextColor.WHITE : NamedTextColor.GOLD;
                                        lore.add(GuiLayoutUtils.line(" ", NamedTextColor.GRAY)
                                                        .append(Component.text((j + 1) + ". ", numColor))
                                                        .append(Component.text(parts[0], NamedTextColor.GRAY))
                                                        .append(Component.text(" (" + parts[1] + ")",
                                                                        NamedTextColor.LIGHT_PURPLE)));
                                }
                        }

                        lore.add(GuiLayoutUtils.blank());
                        lore.add(GuiLayoutUtils.line("클릭하여 참가!", NamedTextColor.YELLOW));

                        inventory.setItemStack(slot, kit.getDisplayItemBuilder()
                                        .amount(Math.max(1, Math.min(64, playingCount + queueCount)))
                                        .set(DataComponents.CUSTOM_NAME, Component
                                                        .text(kit.getDisplayName(), NamedTextColor.YELLOW,
                                                                        TextDecoration.BOLD)
                                                        .append(Component.text(" (" + (playingCount + queueCount) + "명)",
                                                                        NamedTextColor.WHITE))
                                                        .decoration(TextDecoration.ITALIC, false))
                                        .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, queueCount > 0 ? true : null)
                                        .set(DataComponents.LORE, lore)
                                        .build());
                }

                inventory.setItemStack(DUEL_BACK, GuiLayoutUtils.backButton());
                inventory.setItemStack(DUEL_INVITE, GuiLayoutUtils.buttonWithDescription(
                                Material.DIAMOND_SWORD, "1대1 듀얼 초대",
                                "특정 플레이어에게 듀얼을 신청합니다.", "클릭하여 열기"));

                GuiLayoutUtils.playOpen(player);
                player.openInventory(inventory);
        }

        /**
         * Get player's daily streak for a specific kit.
         */
        private int getDailyStreak(Player player, PVPKit kit) {
                PlayerStats stats = dataManager.getStats(player.getUuid());
                if (stats == null) return 0;
                return stats.getKitDailyStreak(kit.name());
        }

        /**
         * Get top 3 players with highest streaks for a kit.
         * Format: "username:streak"
         */
        private List<String> getTopStreaks(PVPKit kit, int limit) {
                return dataManager.getTopKitStreaks(kit.name(), limit);
        }

        /**
         * Handle clicks in the duel kit grid GUI.
         */
        public void handleDuelKitGridClick(Player player, int slot) {
                if (slot == DUEL_BACK) {
                        GuiLayoutUtils.playBack(player);
                        open(player);
                        return;
                }

                if (slot == DUEL_INVITE) {
                        GuiLayoutUtils.playClick(player);
                        org.qoneq.minestom.util.AnvilInputGUI.open(player, "상대 이름 입력", "플레이어명", (targetName) -> {
                                Player target = org.qoneq.minestom.util.PlayerUtils
                                                .getOnlinePlayerByUsername(targetName);
                                if (target == null) {
                                        player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.",
                                                        NamedTextColor.RED));
                                        return;
                                }
                                DuelInviteGUI.open(player, target);
                        });
                        return;
                }

                for (int i = 0; i < DUEL_KIT_SLOTS.length; i++) {
                        if (DUEL_KIT_SLOTS[i] == slot) {
                                PVPKit[] kits = PVPKit.values();
                                if (i < kits.length) {
                                        GuiLayoutUtils.playSuccess(player);
                                        duelManager.joinQueue(player, kits[i]);
                                        openDuelKitGrid(player); // Refresh
                                }
                                break;
                        }
                }
        }
}
