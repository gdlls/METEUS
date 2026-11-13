package com.meteus.gui;

import com.meteus.MeteusPlugin;
import com.meteus.data.PlayerStats;
import com.meteus.ranked.RankedData;
import com.meteus.ranked.RankedService;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;
import org.bukkit.inventory.meta.SkullMeta;

import java.util.List;

public final class MainMenu extends Menu {

    private static final int PROFILE = 4;
    private static final int UHC = 20;
    private static final int RANKED = 22;
    private static final int POT = 24;
    private static final int FFA = 29;
    private static final int KIT_MENU = 30;
    private static final int KIT_CUSTOM = 31;
    private static final int STATS = 33;
    private static final int LOBBY_SPAWN = 45;
    private static final int CLOSE = 49;

    private final GuiServices g;
    private final Player player;

    public MainMenu(GuiServices g, Player player) {
        this.g = g;
        this.player = player;
        this.inventory = Bukkit.createInventory(this, 54, Text.mini("<dark_gray>[ <gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient> <yellow><bold>메뉴</bold></yellow> <dark_gray>]"));
        build();
    }

    private void build() {
        ItemStack border = pane(Material.BLACK_STAINED_GLASS_PANE);
        ItemStack fill = pane(Material.GRAY_STAINED_GLASS_PANE);
        for (int i = 0; i < 54; i++) {
            int row = i / 9, col = i % 9;
            inventory.setItem(i, (row == 0 || row == 5 || col == 0 || col == 8) ? border : fill);
        }

        MeteusPlugin wp = MeteusPlugin.getInstance();

        // 4번: 프로필
        inventory.setItem(PROFILE, profile(wp));

        // 20번: 난투장
        int uhcSeconds = (wp != null && wp.uhcService() != null) ? wp.uhcService().getSecondsUntilReset() : 0;
        int uhcMin = uhcSeconds / 60;
        int uhcSec = uhcSeconds % 60;
        int uhcCount = (wp != null && wp.uhcService() != null && wp.uhcService().uhcWorld() != null)
                ? wp.uhcService().uhcWorld().getPlayerCount() : 0;
        inventory.setItem(UHC, createItem(Material.GOLDEN_APPLE, modeTitle("<gradient:#55FF55:#00AA00><bold>난투장</bold></gradient>", " §7(오픈월드 UHC)"), List.of(
                "§7500x500 바닐라 오픈월드 자연 지형 난투장!",
                "§7",
                "§8▪ §f지형 환경: §7다양한 바이옴 + 구조물",
                "§8▪ §f전투 규칙: §c자연재생 OFF §7| §c체력 표시 OFF",
                "§8▪ §f맵 복구: §e변경된 블록이 있을 때만 10분마다 복구",
                "§8▪ §f남은 시간: §e" + String.format("%02d:%02d", uhcMin, uhcSec),
                "§8▪ §f현재 인원: §a" + uhcCount + "명 접속 중",
                "§7",
                "§a▶ 클릭하여 난투장 즉시 입장!"
        )));

        // 22번: 랭크전 1v1
        RankedService ranked = (wp != null) ? wp.rankedService() : null;
        RankedData rData = ranked != null ? ranked.get(player.getUniqueId()) : null;
        boolean inQueue = ranked != null && ranked.isInQueue(player);
        var overall = ranked != null ? ranked.overallView(rData) : null;
        // 배치 전에는 "내 종합" 티어 줄을 숨기고 배치 진행도만 보여준다.
        String rankProgress = overall == null ? "§7-"
                : (!overall.placed()
                    ? "§e배치 " + overall.placementPlayed() + "/" + overall.placementTotal() + "판"
                    : overall.uiLabelWithRating());
        int rWins = rData != null ? rData.totalWins() : 0;
        int rLosses = rData != null ? rData.totalLosses() : 0;
        int rankedCount = ranked != null ? ranked.getInGameOrQueueCount() : 0;
        inventory.setItem(RANKED, createItem(Material.NETHER_STAR, modeTitle("<gradient:#FFAA00:#FF5500><bold>랭크전 1v1</bold></gradient>", " §7(RANKED)"), List.of(
                "§7Glicko-2 레이팅 & mctiers식 티어!",
                "§7",
                "§8▪ §f티어 체계: §bLT5 ~ HT1 §7(종목별 배치 5경기)",
                "§8▪ §f" + (overall != null && !overall.placed() ? "배치 진행: " : "내 종합: ") + rankProgress,
                "§8▪ §f랭크 전적: §a" + rWins + "승 §c" + rLosses + "패",
                "§8▪ §f현재 상태: " + (inQueue ? "§a대기 큐 등록됨 (상대 탐색 중...)" : "§7미등록"),
                "§8▪ §f랭크전 인원: §e" + rankedCount + "명",
                "§7",
                inQueue ? "§c▶ 클릭하여 랭크 큐 취소" : "§6▶ 클릭하여 랭크전 매칭 큐 등록!"
        )));

        // 24번: POT 아레나
        int potCount = (wp != null && wp.potService() != null && wp.potService().potWorld() != null)
                ? wp.potService().potWorld().getPlayerCount() : 0;
        inventory.setItem(POT, createItem(Material.SPLASH_POTION, modeTitle("<gradient:#FF55FF:#AA00AA><bold>POT 아레나</bold></gradient>", " §7(POT ARENA)"), List.of(
                "§7DPOT 킷 전용 스플래시 포션 PvP 아레나!",
                "§7",
                "§8▪ §f특징: §d무한 리스폰 §7& §d빠른 포션 전투",
                "§8▪ §f전투 규칙: §c체력 표시 OFF",
                "§8▪ §f현재 인원: §d" + potCount + "명 접속 중",
                "§7",
                "§d▶ 클릭하여 POT 아레나 즉시 입장!"
        )));

        // 29번: 1v1 연습장
        int ffaCount = (wp != null && wp.arenaService() != null && wp.arenaService().world() != null)
                ? wp.arenaService().world().getPlayerCount() : 0;
        inventory.setItem(FFA, createItem(Material.DIAMOND_SWORD, modeTitle("<gradient:#55FFFF:#00AAAA><bold>1v1 연습장</bold></gradient>", " §7(PRACTICE)"), List.of(
                "§714종의 다양한 킷을 연습하는 1v1 아레나!",
                "§7",
                "§8▪ §f지원 킷: §7Sword, Axe, Vanilla, Mace, DPOT 등",
                "§8▪ §f전투 규칙: §f상호 동의 1v1 듀얼 & 평지 아레나",
                "§8▪ §f현재 인원: §b" + ffaCount + "명 접속 중",
                "§7",
                "§b▶ 클릭하여 1v1 연습장 입장!"
        )));

        // 30번: 킷 선택
        inventory.setItem(KIT_MENU, createItem(Material.CHEST, "§e§l킷 메뉴", List.of(
                "§7연습장에서 사용할 킷을 선택합니다.",
                "§7",
                "§e▶ 클릭하여 킷 메뉴 열기"
        )));

        // 31번: 킷 커스터마이징 (/kit · /킷)
        inventory.setItem(KIT_CUSTOM, createItem(Material.CRAFTING_TABLE, "§b§l킷 커스터마이징", List.of(
                "§7킷의 아이템 배치를 편집합니다.",
                "§7여기서 바꾼 배치는 §e서버 전체 공통§7으로 적용됩니다.",
                "§7",
                "§b▶ 클릭하여 커스터마이징 열기"
        )));

        // 33번: 내 상세 전적
        inventory.setItem(STATS, createItem(Material.BOOK, "§f§l내 전적 & 매치 기록", List.of(
                "§7POT, 난투장, 연습장 전체 전적과",
                "§7상세한 매치 히스토리를 확인합니다.",
                "§7",
                "§f▶ 클릭하여 상세 전적 메뉴 열기"
        )));

        // 45번: 로비 스폰
        inventory.setItem(LOBBY_SPAWN, createItem(Material.ENDER_EYE, "§a§l로비 스폰으로 이동", List.of(
                "§7메인 판타지 로비 스폰 지점으로 복귀합니다.",
                "§7",
                "§a▶ 클릭하여 로비로 이동"
        )));

        // 49번: 닫기
        inventory.setItem(CLOSE, createItem(Material.BARRIER, "§c§l메뉴 닫기", List.of(
                "§7메뉴 창을 닫습니다."
        )));
    }

    private ItemStack profile(MeteusPlugin wp) {
        PlayerStats s = g.data().get(player.getUniqueId());
        RankedService ranked = (wp != null) ? wp.rankedService() : null;
        RankedData rData = ranked != null ? ranked.get(player.getUniqueId()) : null;

        final int finalWins = (rData != null) ? rData.totalWins() : 0;
        final int finalLosses = (rData != null) ? rData.totalLosses() : 0;
        var overall = ranked != null ? ranked.overallView(rData) : null;
        final String finalTierStr = overall == null ? "§7-"
                : (!overall.placed()
                    ? "§e배치 " + overall.placementPlayed() + "/" + overall.placementTotal() + "판 진행 중"
                    : overall.uiLabelWithRating());
        int totalRanked = finalWins + finalLosses;
        final String winrate = totalRanked > 0 ? String.format("%.1f", (finalWins * 100.0) / totalRanked) : "0.0";

        ItemStack head = ItemStack.of(Material.PLAYER_HEAD);
        head.editMeta(SkullMeta.class, meta -> {
            // 본인 스킨 프로필을 직접 넣어 Steve/Alex 로 보이지 않게 한다.
            try {
                var profile = player.getPlayerProfile();
                if (profile != null && profile.getProperties() != null && !profile.getProperties().isEmpty()) {
                    meta.setPlayerProfile(profile);
                } else {
                    meta.setOwningPlayer(player);
                }
            } catch (Throwable ignored) {
                meta.setOwningPlayer(player);
            }
            meta.displayName(com.meteus.util.Text.item("<gold><bold>내 프로필</bold></gold> <gray>·</gray> <white>"
                    + player.getName() + "</white>"));
            meta.lore(java.util.List.of(
                    com.meteus.util.Text.mini("<gray>종합 티어 </gray>")
                            .append(com.meteus.util.Text.legacy(finalTierStr)),
                    com.meteus.util.Text.item("<gray>랭크전 전적 <green>" + finalWins + "승</green> <red>"
                            + finalLosses + "패</red> <dark_gray>·</dark_gray> 승률 <white>" + winrate + "%</white>"),
                    com.meteus.util.Text.item(MenuStyle.SEP),
                    com.meteus.util.Text.item("<gray>전체 킬 <white>" + s.getKills() + "</white> <dark_gray>·</dark_gray> 데스 <white>"
                            + s.getDeaths() + "</white> <dark_gray>·</dark_gray> 승률 <green>"
                            + String.format(java.util.Locale.ROOT, "%.1f%%", s.winRate()) + "</green>"),
                    com.meteus.util.Text.item("<gray>현재 연킬 <yellow>" + s.getCurrentKillstreak()
                            + "</yellow> <dark_gray>·</dark_gray> 최고 연킬 <yellow>" + s.getBestKillstreak() + "</yellow>"),
                    com.meteus.util.Text.item("<dark_gray>클릭하여 상세 전적 보기</dark_gray>")
            ));
            MenuStyle.applyHideFlags(meta);
        });
        return head;
    }

    @Override
    public void onClick(InventoryClickEvent event) {
        event.setCancelled(true);
        if (event.getClickedInventory() != inventory) return;
        int slot = event.getRawSlot();

        MeteusPlugin wp = MeteusPlugin.getInstance();
        // 전투 중에는 어떤 메뉴 이동도 허용하지 않는다 (킷 에디터가 전투 인벤토리를 지우는 사고 방지).
        if (wp != null && wp.ffaManager() != null && wp.ffaManager().isInFight(player)) {
            player.sendMessage(Text.mini("<red>전투 중에는 메뉴를 사용할 수 없습니다!</red>"));
            player.closeInventory();
            return;
        }

        switch (slot) {
            case PROFILE -> StatsMenu.open(g, player);
            case UHC -> {
                if (isCombatTagged(wp)) return;
                player.closeInventory();
                if (wp != null && wp.uhcService() != null) {
                    wp.uhcService().joinUhc(player);
                    player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1f);
                }
            }
            case RANKED -> {
                if (wp != null && wp.rankedService() != null && wp.kitRegistry() != null) {
                    new RankedKitSelectorMenu(wp.rankedService(), wp.kitRegistry(), player).open(player);
                } else {
                    player.closeInventory();
                }
            }
            case POT -> {
                if (isCombatTagged(wp)) return;
                player.closeInventory();
                if (wp != null && wp.potService() != null) {
                    wp.potService().joinPot(player);
                    player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1.2f);
                }
            }
            case FFA -> {
                if (isCombatTagged(wp)) return;
                player.closeInventory();
                if (wp != null && wp.ffaManager() != null) {
                    if (wp.ffaManager().isSpectating(player)) wp.ffaManager().toggleSpectate(player);
                    wp.ffaManager().enterPractice(player);
                    player.sendMessage(Text.mini("<green>1v1 연습장 아레나에 입장하였습니다!</green>"));
                    player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1.2f);
                }
            }
            case KIT_MENU -> {
                new KitSelectorMenu(g, player).open(player);
            }
            case KIT_CUSTOM -> {
                new KitCustomizeSelectMenu(g, player).open(player);
            }
            case STATS -> {
                StatsMenu.open(g, player);
            }
            case LOBBY_SPAWN -> {
                if (isCombatTagged(wp)) return;
                player.closeInventory();
                if (wp != null && wp.lobbyService() != null) {
                    wp.lobbyService().teleportToLobby(player);
                    player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1f);
                }
            }
            case CLOSE -> player.closeInventory();
            default -> {}
        }
    }

    private boolean isCombatTagged(MeteusPlugin wp) {
        if (wp != null && wp.combatTagService() != null && wp.combatTagService().isInCombat(player)) {
            player.sendMessage(Text.mini("<red>전투 중에는 이동할 수 없습니다!</red>"));
            player.closeInventory();
            return true;
        }
        return false;
    }

    /**
     * MiniMessage 제목 뒤에 레거시 색 꼬리를 붙인다.
     * 한 문자열에 섞으면 {@code §} 가 글자로 남는다.
     */
    public static Component modeTitle(String miniHead, String legacyTail) {
        return Text.mini(miniHead).append(Text.legacy(legacyTail));
    }

    private ItemStack createItem(Material mat, Component name, List<String> lore) {
        ItemStack item = ItemStack.of(mat);
        ItemMeta meta = item.getItemMeta();
        if (meta != null) {
            meta.displayName(name == null ? Component.empty() : name);
            if (lore != null) {
                meta.lore(lore.stream().map(Text::item).toList());
            }
            // 공격력/공격 속도/인챈트 같은 vanilla 툴팁이 메뉴에 붙지 않게 한다.
            MenuStyle.applyHideFlags(meta);
            item.setItemMeta(meta);
        }
        return item;
    }

    private ItemStack createItem(Material mat, String name, List<String> lore) {
        return createItem(mat, Text.item(name), lore);
    }

    private ItemStack pane(Material mat) {
        return MenuStyle.pane(mat);
    }
}
