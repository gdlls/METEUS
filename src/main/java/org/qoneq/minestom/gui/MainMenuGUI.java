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
import org.qoneq.minestom.rank.Rank;

import java.util.List;

public class MainMenuGUI {
        private final PlayerDataManager dataManager;
        private final RankingGUI rankingGUI;
        private final FriendGUI friendGUI;
        private final PartyGUI partyGUI;
        private final CosmeticMenuGUI cosmeticMenuGUI;
        private final GuildGUI guildGUI;
        private final TokenExchangeGUI tokenExchangeGUI;
        private final StatsGUI statsGUI;
        private final RankShopGUI rankShopGUI;
        private final SettingsGUI settingsGUI;
        private final DuelQueueGUI duelQueueGUI;
        private final KitCustomizationSelectionGUI kitSelectionGUI;
        private final DuelManager duelManager;

        public MainMenuGUI(PlayerDataManager dataManager, RankingGUI rankingGUI, FriendGUI friendGUI, PartyGUI partyGUI,
                        CosmeticMenuGUI cosmeticMenuGUI, GuildGUI guildGUI, TokenExchangeGUI tokenExchangeGUI,
                        RankShopGUI rankShopGUI, SettingsGUI settingsGUI, DuelQueueGUI duelQueueGUI,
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
                this.duelQueueGUI = duelQueueGUI;
                this.kitSelectionGUI = kitSelectionGUI;
                this.duelManager = duelManager;
                this.statsGUI = new StatsGUI(dataManager, this);
        }

        public void setStatsGUI(StatsGUI statsGUI) {
                // This replaces the one created in constructor if needed, or we just use this setter
        }

        public void open(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                                Component.text("§8§l✦ 메인 메뉴 ✦", NamedTextColor.GOLD, TextDecoration.BOLD));

                // 디자인 아이템
                ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                ItemStack lightFiller = ItemStack.builder(Material.LIGHT_GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();

                // 테두리 및 배경 설정
                for (int i = 0; i < 54; i++) {
                        int row = i / 9;
                        int col = i % 9;
                        if (row == 0 || row == 5 || col == 0 || col == 8) {
                                inventory.setItemStack(i, border);
                        } else if (row == 1 || row == 4) {
                                inventory.setItemStack(i, lightFiller);
                        } else {
                                inventory.setItemStack(i, filler);
                        }
                }

                PlayerStats stats = dataManager.getStats(player.getUuid());
                if (stats == null)
                        return;

                // === 플레이어 프로필 (상단 중앙) ===
                ItemStack profile = ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.PROFILE, new net.minestom.server.network.player.ResolvableProfile(player.getSkin()))
                                .set(DataComponents.CUSTOM_NAME,
                                                Component.text("§a§l" + player.getUsername() + " §7님의 정보", NamedTextColor.GREEN, TextDecoration.BOLD)
                                                                .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                                Component.empty(),
                                                Component.text(" §7랭크: ", NamedTextColor.GRAY).append(Component.text(stats.getRank().getDisplayName(), stats.getRank().getColor())),
                                                Component.text(" §7토큰: §e" + stats.getTokens() + " 개", NamedTextColor.GRAY),
                                                Component.text(" §7킬뎃: §f" + String.format("%.2f", stats.getKDRatio()), NamedTextColor.GRAY),
                                                Component.empty(),
                                                Component.text("§e클릭하여 상세 통계 보기", NamedTextColor.YELLOW)))
                                .build();
                inventory.setItemStack(4, profile);

                // === 중앙 주요 기능 (행 3, 4 정렬) ===
                // [랭킹] [상점] [교환] [치장품] [커스텀] [친구] [길드]
                
                // 랭킹 (20)
                inventory.setItemStack(20, ItemStack.builder(Material.GOLD_BLOCK)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§6§l랭킹 보드", NamedTextColor.GOLD, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7서버 최고의 실력자들을 확인하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 치장품 (21)
                inventory.setItemStack(21, ItemStack.builder(Material.SUNFLOWER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§b§l치장품 메뉴", NamedTextColor.AQUA, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7나만의 특별한 효과를 설정하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 랭크 상점 (22)
                inventory.setItemStack(22, ItemStack.builder(Material.NETHER_STAR)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§a§l랭크 상점", NamedTextColor.GREEN, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7토큰으로 특별한 랭크를 구매하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 토큰 교환 (23)
                inventory.setItemStack(23, ItemStack.builder(Material.EMERALD)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§e§l토큰 교환소", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7코인을 토큰으로 교환하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 킷 커스텀 (24)
                inventory.setItemStack(24, ItemStack.builder(Material.CHEST)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§9§l킷 커스터마이징", NamedTextColor.BLUE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7킷의 아이템 위치를 변경하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 친구 (30)
                inventory.setItemStack(30, ItemStack.builder(Material.PLAYER_HEAD)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§d§l친구 관리", NamedTextColor.LIGHT_PURPLE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7친구 목록과 요청을 확인하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 길드 (31)
                inventory.setItemStack(31, ItemStack.builder(Material.WHITE_BANNER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§6§l길드 시스템", NamedTextColor.GOLD, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7길드원들과 협력하고 성장하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 파티 (32)
                inventory.setItemStack(32, ItemStack.builder(Material.RED_BED)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§c§l파티 메뉴", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7친구들과 파티를 맺고 플레이하세요.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // === 하단 컨트롤 ===
                
                // 설정 (48)
                inventory.setItemStack(48, ItemStack.builder(Material.REPEATER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§7§l환경 설정", NamedTextColor.GRAY, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7게임 설정을 변경합니다.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());

                // 닫기 (49)
                inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§c§l닫기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .build());

                player.openInventory(inventory);
        }

        /**
         * Get total duel players (queue + playing)
         */
        private int getTotalDuelPlayers() {
                int total = 0;
                for (PVPKit kit : PVPKit.values()) {
                        total += duelManager.getPlayingCount(kit);
                        total += duelManager.getQueueCount(kit);
                }
                return total;
        }

        public void handleClick(Player player, int slot) {
                switch (slot) {
                        case 4:
                                // 프로필 클릭 - 상세 통계
                                statsGUI.open(player, player);
                                break;
                        case 20:
                                // 랭킹 보드
                                rankingGUI.open(player);
                                break;
                        case 21:
                                // 치장품
                                cosmeticMenuGUI.open(player);
                                break;
                        case 22:
                                // 랭크 상점
                                rankShopGUI.open(player);
                                break;
                        case 23:
                                // 토큰 교환소
                                tokenExchangeGUI.open(player);
                                break;
                        case 24:
                                // 킷 커스터마이징
                                kitSelectionGUI.open(player);
                                break;
                        case 30:
                                // 친구 관리
                                friendGUI.open(player);
                                break;
                        case 31:
                                // 길드 시스템
                                guildGUI.open(player);
                                break;
                        case 32:
                                // 파티 시스템
                                partyGUI.open(player);
                                break;
                        case 48:
                                // 설정
                                settingsGUI.open(player);
                                break;
                        case 49:
                                // 닫기
                                player.closeInventory();
                                break;
                }
        }
        
        /**
         * Open grid-based kit selection GUI for duels.
         * Clean 6-row layout with centered kit grid.
         */
        public void openDuelKitGrid(Player player) {
                Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                                Component.text("§8§l⚔ 듀얼 킷 선택 ⚔", NamedTextColor.GOLD, TextDecoration.BOLD));
                
                // 배경 디자인
                ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                ItemStack lightFiller = ItemStack.builder(Material.LIGHT_GRAY_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.empty())
                                .build();
                
                // 전체 배경 설정
                for (int i = 0; i < 54; i++) {
                        int row = i / 9;
                        int col = i % 9;
                        if (row == 0 || row == 5 || col == 0 || col == 8) {
                                inventory.setItemStack(i, border);
                        } else if (row == 1 || row == 4) {
                                inventory.setItemStack(i, lightFiller);
                        } else {
                                inventory.setItemStack(i, filler);
                        }
                }
                
                // === 상단: 타이틀 섹션 ===
                inventory.setItemStack(4, ItemStack.builder(Material.GOLD_BLOCK)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§6§l⚔ 듀얼 매치 ⚔", NamedTextColor.GOLD, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7원하는 킷을 선택하여 대기열에 참가하세요.", NamedTextColor.GRAY)))
                                .build());
                
                // === 중앙: 킷 그리드 (15 slots) ===
                PVPKit[] kits = PVPKit.values();
                int[] kitSlots = {
                        19, 20, 21, 22, 23, 24, 25, // Row 3
                        28, 29, 30, 31, 32, 33, 34  // Row 4
                };
                
                for (int i = 0; i < kits.length && i < kitSlots.length; i++) {
                        PVPKit kit = kits[i];
                        int slot = kitSlots[i];
                        int playingCount = duelManager.getPlayingCount(kit);
                        int queueCount = duelManager.getQueueCount(kit);
                        int dailyStreak = getDailyStreak(player, kit);
                        
                        List<String> topStreaks = getTopStreaks(kit, 3);
                        
                        List<Component> lore = new java.util.ArrayList<>();
                        lore.add(Component.empty());
                        lore.add(Component.text(" §7현재 플레이: §f" + playingCount + "명", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
                        lore.add(Component.text(" §7대기 중: §b" + queueCount + "명", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
                        lore.add(Component.empty());
                        lore.add(Component.text(" §7내 오늘 연승: §e" + dailyStreak + "승", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
                        
                        if (!topStreaks.isEmpty()) {
                                lore.add(Component.empty());
                                lore.add(Component.text(" §6§l상위 연승자", NamedTextColor.GOLD).decoration(TextDecoration.ITALIC, false));
                                for (int j = 0; j < topStreaks.size(); j++) {
                                        String[] parts = topStreaks.get(j).split(":");
                                        String rankColor = j == 0 ? "§e" : j == 1 ? "§f" : "§6";
                                        lore.add(Component.text(" " + rankColor + (j + 1) + ". §7" + parts[0] + " (§d" + parts[1] + "§7)").decoration(TextDecoration.ITALIC, false));
                                }
                        }
                        
                        lore.add(Component.empty());
                        lore.add(Component.text("§e클릭하여 참가!", NamedTextColor.YELLOW).decoration(TextDecoration.ITALIC, false));
                        
                        inventory.setItemStack(slot, ItemStack.builder(kit.getIcon())
                                        .amount(Math.max(1, Math.min(64, playingCount + queueCount)))
                                        .set(DataComponents.CUSTOM_NAME, Component.text("§e§l" + kit.getDisplayName() + " §f(" + (playingCount + queueCount) + "명)", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                        .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, queueCount > 0 ? true : null)
                                        .set(DataComponents.LORE, lore)
                                        .build());
                }
                
                // === 하단 컨트롤 ===
                
                // 뒤로가기 (49)
                inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§c§l뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .build());
                
                // 1대1 듀얼 (53)
                inventory.setItemStack(53, ItemStack.builder(Material.DIAMOND_SWORD)
                                .set(DataComponents.CUSTOM_NAME, Component.text("§e§l1대1 듀얼 초대", NamedTextColor.YELLOW, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(Component.text("§7특정 플레이어에게 듀얼을 신청합니다.", NamedTextColor.GRAY), Component.empty(), Component.text("§e클릭하여 열기", NamedTextColor.YELLOW)))
                                .build());
                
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
                if (slot == 49) {
                        open(player);
                        return;
                }
                
                if (slot == 53) {
                        org.qoneq.minestom.util.AnvilInputGUI.open(player, "상대 이름 입력", "플레이어명", (targetName) -> {
                                Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);
                                if (target == null) {
                                        player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                                        return;
                                }
                                DuelInviteGUI.open(player, target);
                        });
                        return;
                }
                
                int[] kitSlots = {
                        19, 20, 21, 22, 23, 24, 25,
                        28, 29, 30, 31, 32, 33, 34
                };
                
                for (int i = 0; i < kitSlots.length; i++) {
                        if (kitSlots[i] == slot) {
                                PVPKit[] kits = PVPKit.values();
                                if (i < kits.length) {
                                        duelManager.joinQueue(player, kits[i]);
                                        openDuelKitGrid(player); // Refresh
                                }
                                break;
                        }
                }
        }
}
