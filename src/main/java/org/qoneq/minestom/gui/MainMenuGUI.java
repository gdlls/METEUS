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
        private StatsGUI statsGUI;
        private final RankShopGUI rankShopGUI;
        private final SettingsGUI settingsGUI;
        private final KitCustomizationSelectionGUI kitSelectionGUI;
        private final DuelManager duelManager;

        private final NickGUI nickGUI;
        private final ChatColorGUI chatColorGUI;
        private final RankColorGUI rankColorGUI;
        private final BlockGUI blockGUI;
        private final ReportGUI reportGUI;

        public MainMenuGUI(PlayerDataManager dataManager, RankingGUI rankingGUI, FriendGUI friendGUI, PartyGUI partyGUI,
                        CosmeticMenuGUI cosmeticMenuGUI, GuildGUI guildGUI,
                        RankShopGUI rankShopGUI, SettingsGUI settingsGUI,
                        KitCustomizationSelectionGUI kitSelectionGUI, DuelManager duelManager,
                        NickGUI nickGUI, ChatColorGUI chatColorGUI, RankColorGUI rankColorGUI, 
                        BlockGUI blockGUI, ReportGUI reportGUI) {
                this.dataManager = dataManager;
                this.rankingGUI = rankingGUI;
                this.friendGUI = friendGUI;
                this.partyGUI = partyGUI;
                this.cosmeticMenuGUI = cosmeticMenuGUI;
                this.guildGUI = guildGUI;
                this.rankShopGUI = rankShopGUI;
                this.settingsGUI = settingsGUI;
                this.kitSelectionGUI = kitSelectionGUI;
                this.duelManager = duelManager;
                this.nickGUI = nickGUI;
                this.chatColorGUI = chatColorGUI;
                this.rankColorGUI = rankColorGUI;
                this.blockGUI = blockGUI;
                this.reportGUI = reportGUI;
                // statsGUI 는 Main 에서 setStatsGUI() 로 연결됩니다 (버튼 배선 포함).
        }

        public void setStatsGUI(StatsGUI statsGUI) {
                this.statsGUI = statsGUI;
        }

        // ── 메인 메뉴 슬롯 (6행) ────────────────────────────────────────
        // 상단 헤더
        private static final int SLOT_PROFILE = 4;
        // 메인 메뉴 버튼 12개 (3행 4열 배치)
        // 행 1 (slots 9-17 중 10, 12, 14, 16)
        private static final int SLOT_RANKING = 10;
        private static final int SLOT_COSMETIC = 12;
        private static final int SLOT_RANK_SHOP = 14;
        private static final int SLOT_KIT_CUSTOM = 16;
        // 행 2 (slots 18-26 중 19, 21, 23, 25)
        private static final int SLOT_FRIEND = 19;
        private static final int SLOT_GUILD = 21;
        private static final int SLOT_PARTY = 23;
        private static final int SLOT_BLOCK = 25;
        // 행 3 (slots 27-35 중 28, 30, 32, 34)
        private static final int SLOT_NICK = 28;
        private static final int SLOT_CHAT_COLOR = 30;
        private static final int SLOT_RANK_COLOR = 32;
        private static final int SLOT_REPORT = 34;
        // 행 4 (slots 36-44) 는 구분선(색유리)
        // 하단 컨트롤 (행 5, 좌우 대칭 페어)
        private static final int SLOT_SETTINGS = GuiLayoutUtils.BOTTOM_LEFT;  // 47
        private static final int SLOT_CLOSE = GuiLayoutUtils.BOTTOM_RIGHT;    // 51

        // ── 듀얼 킷 그리드 슬롯 (6행) ──────────────────────────────────
        private static final int DUEL_TITLE = 4;
        private static final int DUEL_BACK = GuiLayoutUtils.BOTTOM_LEFT;   // 47 (col 2)
        private static final int DUEL_INVITE = GuiLayoutUtils.BOTTOM_RIGHT; // 51 (col 6)

        public void open(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                                GuiLayoutUtils.gradientTitle("메인 메뉴", "#FFEB84", "#FFB908"));
                GuiLayoutUtils.applyChrome(inventory);

                PlayerStats stats = dataManager.getStats(player.getUuid());
                if (stats == null)
                        return;

                inventory.setItemStack(SLOT_PROFILE, buildProfileHead(player, stats));

                inventory.setItemStack(SLOT_RANKING,
                                buildMenuItem(Material.GOLD_BLOCK,
                                                GuiLayoutUtils.gradientBold("랭킹 보드", "#FFD54F", "#F57F17"),
                                                "서버 최고의 실력자들을 확인하세요.", NamedTextColor.GOLD));
                inventory.setItemStack(SLOT_COSMETIC,
                                buildMenuItem(Material.SUNFLOWER,
                                                GuiLayoutUtils.gradientBold("치장품 메뉴", "#EA80FC", "#8E24AA"),
                                                "나만의 특별한 효과를 설정하세요.", NamedTextColor.LIGHT_PURPLE));
                inventory.setItemStack(SLOT_RANK_SHOP,
                                buildMenuItem(Material.NETHER_STAR,
                                                GuiLayoutUtils.gradientBold("랭크 상점", "#80DEEA", "#00838F"),
                                                "코인으로 특별한 랭크를 구매하세요.", NamedTextColor.AQUA));
                inventory.setItemStack(SLOT_KIT_CUSTOM,
                                buildMenuItem(Material.CHEST,
                                                GuiLayoutUtils.gradientBold("킷 커스터마이징", "#FFF176", "#F9A825"),
                                                "킷의 아이템 위치를 변경하세요.", NamedTextColor.YELLOW));

                inventory.setItemStack(SLOT_FRIEND,
                                buildMenuItem(Material.PLAYER_HEAD,
                                                GuiLayoutUtils.gradientBold("친구 관리", "#FFCC80", "#EF6C00"),
                                                "친구 목록과 요청을 확인하세요.", NamedTextColor.GOLD));
                inventory.setItemStack(SLOT_GUILD,
                                buildMenuItem(Material.WHITE_BANNER,
                                                GuiLayoutUtils.gradientBold("길드 시스템", "#EF9A9A", "#C62828"),
                                                "길드원들과 협력하고 성장하세요.", NamedTextColor.RED));
                inventory.setItemStack(SLOT_PARTY,
                                buildMenuItem(Material.RED_BED,
                                                GuiLayoutUtils.gradientBold("파티 메뉴", "#F48FB1", "#C2185B"),
                                                "친구들과 파티를 맺고 플레이하세요.", NamedTextColor.LIGHT_PURPLE));
                inventory.setItemStack(SLOT_BLOCK,
                                buildMenuItem(Material.BARRIER,
                                                GuiLayoutUtils.gradientBold("차단 관리", "#EF5350", "#B71C1C"),
                                                "차단한 플레이어 목록을 관리합니다.", NamedTextColor.RED));

                inventory.setItemStack(SLOT_NICK,
                                buildMenuItem(Material.NAME_TAG,
                                                GuiLayoutUtils.gradientBold("닉네임 설정", "#81D4FA", "#0277BD"),
                                                "자신만의 특별한 닉네임을 설정하세요.", NamedTextColor.AQUA));
                inventory.setItemStack(SLOT_CHAT_COLOR,
                                buildMenuItem(Material.CYAN_DYE,
                                                GuiLayoutUtils.gradientBold("채팅 색상", "#CE93D8", "#6A1B9A"),
                                                "채팅 메시지의 색상을 변경합니다.", NamedTextColor.LIGHT_PURPLE));
                inventory.setItemStack(SLOT_RANK_COLOR,
                                buildMenuItem(Material.MAGENTA_DYE,
                                                GuiLayoutUtils.gradientBold("랭크 색상", "#FFAB91", "#D84315"),
                                                "랭크 전용 색상을 설정합니다.", NamedTextColor.GOLD));
                inventory.setItemStack(SLOT_REPORT,
                                buildMenuItem(Material.WRITABLE_BOOK,
                                                GuiLayoutUtils.gradientBold("신고하기", "#FFCC80", "#E65100"),
                                                "비매너 유저나 핵 의심 유저를 신고합니다.", NamedTextColor.YELLOW));

                ItemStack separator = ItemStack.builder(Material.LIGHT_GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                for (int i = 36; i <= 44; i++) {
                        inventory.setItemStack(i, separator);
                }

                inventory.setItemStack(SLOT_SETTINGS,
                                buildMenuItem(Material.REPEATER,
                                                GuiLayoutUtils.gradientBold("환경 설정", "#B0BEC5", "#455A64"),
                                                "게임 설정을 변경합니다.", NamedTextColor.GRAY));
                inventory.setItemStack(SLOT_CLOSE, GuiLayoutUtils.closeButton());

                GuiLayoutUtils.playOpen(player);
                player.openInventory(inventory);
        }

        private ItemStack buildProfileHead(Player player, PlayerStats stats) {
                org.qoneq.minestom.rank.Rank displayRank =
                                org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                                                player.getUuid(), stats.getRank());
                return ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.PROFILE,
                                                new net.minestom.server.network.player.ResolvableProfile(
                                                                player.getSkin()))
                                .set(DataComponents.CUSTOM_NAME,
                                                GuiLayoutUtils.gradientBold(player.getUsername() + " 님의 정보",
                                                                "#FFEB84", "#FFB908"))
                                .set(DataComponents.LORE, List.of(
                                                GuiLayoutUtils.blank(),
                                                GuiLayoutUtils.line("랭크: ", NamedTextColor.GRAY)
                                                                .append(displayRank == org.qoneq.minestom.rank.Rank.DEFAULT
                                                                                ? Component.text("DEFAULT", NamedTextColor.GRAY)
                                                                                : org.qoneq.minestom.manager.RankManager.getRankPrefix(
                                                                                                player.getUuid(), displayRank)),
                                                GuiLayoutUtils.line("킬뎃: ", NamedTextColor.GRAY)
                                                                .append(Component.text(
                                                                                String.format("%.2f", stats.getKDRatio()),
                                                                                NamedTextColor.WHITE)),
                                                GuiLayoutUtils.blank(),
                                                GuiLayoutUtils.line("클릭하여 상세 통계 보기", NamedTextColor.YELLOW)))
                                .build();
        }

        private ItemStack buildMenuItem(Material material, Component label, String description, NamedTextColor actionColor) {
                return GuiLayoutUtils.buttonWithDescription(material, label, description, "클릭하여 열기", actionColor);
        }

        public void handleClick(Player player, int slot) {
                if (slot != SLOT_CLOSE) GuiLayoutUtils.playClick(player);
                switch (slot) {
                        case SLOT_PROFILE -> statsGUI.open(player, player);
                        case SLOT_RANKING -> rankingGUI.open(player);
                        case SLOT_COSMETIC -> cosmeticMenuGUI.open(player);
                        case SLOT_RANK_SHOP -> rankShopGUI.open(player);
                        case SLOT_KIT_CUSTOM -> kitSelectionGUI.open(player);
                        case SLOT_FRIEND -> friendGUI.open(player);
                        case SLOT_GUILD -> guildGUI.open(player);
                        case SLOT_PARTY -> partyGUI.open(player);
                        case SLOT_BLOCK -> blockGUI.open(player);
                        case SLOT_NICK -> nickGUI.open(player);
                        case SLOT_CHAT_COLOR -> chatColorGUI.open(player);
                        case SLOT_RANK_COLOR -> rankColorGUI.open(player);
                        case SLOT_REPORT -> reportGUI.open(player);
                        case SLOT_SETTINGS -> settingsGUI.open(player);
                        case SLOT_CLOSE -> player.closeInventory();
                }
        }

        /**
         * Open grid-based kit selection GUI for duels.
         * 6행 레이아웃: 상단 타이틀, 중앙 2행 x 7열의 킷 그리드, 하단 좌·우 대칭 버튼.
         */
        public void openDuelKitGrid(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                                GuiLayoutUtils.gradientTitle("듀얼 킷 선택", "#FFD54F", "#F57F17"));
                GuiLayoutUtils.applyChrome(inventory);

                inventory.setItemStack(DUEL_TITLE, ItemStack.builder(Material.GOLD_BLOCK)
                                .set(DataComponents.CUSTOM_NAME, Component
                                                .text("⚔ 듀얼 매치 ⚔", NamedTextColor.GOLD, TextDecoration.BOLD)
                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(GuiLayoutUtils.line(
                                                "원하는 킷을 선택하여 대기열에 참가하세요.", NamedTextColor.GRAY)))
                                .build());

                List<PVPKit> displayKits = new java.util.ArrayList<>();
                for (PVPKit k : PVPKit.values()) {
                        if (k != PVPKit.VANILLA) {
                                displayKits.add(k);
                        }
                }
                int[] slots = GuiLayoutUtils.getCenteredSlots(displayKits.size(), 6);
                for (int i = 0; i < displayKits.size() && i < slots.length; i++) {
                        PVPKit kit = displayKits.get(i);
                        int slot = slots[i];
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

                List<PVPKit> displayKits = new java.util.ArrayList<>();
                for (PVPKit k : PVPKit.values()) {
                        if (k != PVPKit.VANILLA) {
                                displayKits.add(k);
                        }
                }
                int[] slots = GuiLayoutUtils.getCenteredSlots(displayKits.size(), 6);
                for (int i = 0; i < slots.length; i++) {
                        if (slots[i] == slot) {
                                if (i < displayKits.size()) {
                                        PVPKit kit = displayKits.get(i);
                                        if (kit == PVPKit.CRYSTAL) {
                                                GuiLayoutUtils.playClick(player);
                                                CrystalSubKitGUI.openForDuel(player);
                                        } else {
                                                GuiLayoutUtils.playSuccess(player);
                                                duelManager.joinQueue(player, kit);
                                                openDuelKitGrid(player); // Refresh
                                        }
                                }
                                break;
                        }
                }
        }
}
