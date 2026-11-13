package com.meteus.gui;

import com.meteus.combat.CombatTagService;
import com.meteus.game.FFAManager;
import com.meteus.lobby.LobbyService;
import com.meteus.pot.POTService;
import com.meteus.ranked.RankedData;
import com.meteus.ranked.RankedService;
import com.meteus.uhc.UHCService;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;

import java.util.List;

public final class GameSelectorMenu extends Menu {

    private final LobbyService lobbyService;
    private final UHCService uhcService;
    private final POTService potService;
    private final RankedService rankedService;
    private final FFAManager ffaManager;
    private final CombatTagService combatTagService;

    public GameSelectorMenu(LobbyService lobbyService, UHCService uhcService, POTService potService,
                            RankedService rankedService, FFAManager ffaManager, CombatTagService combatTagService,
                            Player player) {
        this.lobbyService = lobbyService;
        this.uhcService = uhcService;
        this.potService = potService;
        this.rankedService = rankedService;
        this.ffaManager = ffaManager;
        this.combatTagService = combatTagService;

        this.inventory = Bukkit.createInventory(this, 27, title());
        buildMenu(player);
    }

    private void buildMenu(Player player) {
        ItemStack filler = createItem(Material.GRAY_STAINED_GLASS_PANE, " ", null);
        for (int i = 0; i < 27; i++) inventory.setItem(i, filler);

        // 난투장 모드 (구 UHC)
        int uhcMinutes = uhcService.getSecondsUntilReset() / 60;
        int uhcSeconds = uhcService.getSecondsUntilReset() % 60;
        int uhcCount = (uhcService.uhcWorld() != null) ? uhcService.uhcWorld().getPlayerCount() : 0;
        inventory.setItem(10, createItem(Material.GOLDEN_APPLE, modeTitle("<gradient:#55FF55:#00AA00><bold>난투장</bold></gradient>", " §7(오픈월드 UHC)"), List.of(
                "§7- 500x500 바닐라 자연 지형",
                "§7- 사막·악지대·정글·벚꽃·다크 포레스트 등 다양한 바이옴 + 구조물",
                "§7- 500x500 월드보더 & Y=202 고도 제한",
                "§7- 난투장 킷 자동 지급 (재생 및 체력 표시 OFF)",
                "§e- 10분마다 맵 자동 리셋 §7(남은 시간: " + String.format("%02d:%02d", uhcMinutes, uhcSeconds) + ")",
                "§b- 현재 인원: §a" + uhcCount + "명 접속 중",
                "§c- 전투 중 접속 종료 시 킬 인정/사망",
                "",
                "§e▶ 클릭하여 난투장 즉시 입장"
        )));

        // POT 모드
        int potCount = (potService.potWorld() != null) ? potService.potWorld().getPlayerCount() : 0;
        inventory.setItem(12, createItem(Material.SPLASH_POTION, modeTitle("<gradient:#FF55FF:#AA00AA><bold>POT 아레나</bold></gradient>", " §7(POT ARENA)"), List.of(
                "§7- DPOT 킷 전용 스플래시 포션 PvP (체력 표시 OFF)",
                "§7- POT 전용 맵에서 즉시 스폰",
                "§7- 사망 시 즉시 리스폰 및 킷 재지급",
                "§b- 현재 인원: §d" + potCount + "명 접속 중",
                "§c- 전투 중 접속 종료 시 킬 인정/사망",
                "",
                "§e▶ 클릭하여 POT 즉시 입장"
        )));

        // 랭크전 모드 (구 RANKED)
        RankedData rData = rankedService.getOrCreate(player);
        boolean inQueue = rankedService.isInQueue(player);
        var overall = rankedService.overallView(rData);
        // 배치 전에는 티어 줄 자체를 만들지 않는다 ("내 티어: [배치 0/5]" 중복 방지).
        String rankProgress = overall.placed()
                ? "§f내 종합: " + overall.uiLabelWithRating()
                : "§f배치: §e" + overall.placementPlayed() + "/" + overall.placementTotal();
        int rankedCount = rankedService.getInGameOrQueueCount();
        inventory.setItem(14, createItem(Material.NETHER_STAR, modeTitle("<gradient:#FFAA00:#FF5500><bold>랭크전 1v1</bold></gradient>", " §7(RANKED)"), List.of(
                "§7- Glicko-2 레이팅 & mctiers식 LT5 ~ HT1 티어",
                "§7- 활동 유저 분포로 티어 기준 매일 자동 보정",
                "§7- 강등 버퍼, 반복 대전 감쇄, 닷지 패널티",
                "§7- 레이팅 + 불확실도 기반 근접 매칭",
                "",
                rankProgress,
                "§f전적: §a" + rData.totalWins() + "승 §c" + rData.totalLosses() + "패",
                "§b랭크전 인원: §e" + rankedCount + "명",
                "",
                inQueue ? "§c▶ 클릭하여 랭크 큐 취소" : "§a▶ 클릭하여 랭크 큐 등록"
        )));

        // 1v1 연습장 (구 FFA)
        int ffaCount = 0;
        try {
            com.meteus.MeteusPlugin wp = com.meteus.MeteusPlugin.getInstance();
            if (wp != null && wp.arenaService() != null && wp.arenaService().world() != null) {
                ffaCount = wp.arenaService().world().getPlayerCount();
            }
        } catch (Throwable ignored) {}
        inventory.setItem(16, createItem(Material.DIAMOND_SWORD, modeTitle("<gradient:#55FFFF:#00AAAA><bold>1v1 연습장</bold></gradient>", " §7(PRACTICE)"), List.of(
                "§7- 다양한 킷을 선택하여 연습하는 1v1 아레나",
                "§7- 소드, 도끼, 바닐라, MACE 등 14종 지원",
                "§7- 관전 모드 및 킷 커스터마이징 지원",
                "§b- 현재 인원: §b" + ffaCount + "명 접속 중",
                "",
                "§e▶ 클릭하여 연습장 입장"
        )));

        // 로비 스폰 복귀
        inventory.setItem(22, createItem(Material.ENDER_EYE, "§e§l로비 스폰", List.of(
                "§7메인 판타지 로비 스폰 지점으로 복귀합니다."
        )));
    }

    @Override
    public void onClick(InventoryClickEvent event) {
        event.setCancelled(true);
        if (!(event.getWhoClicked() instanceof Player player)) return;

        int slot = event.getRawSlot();
        if (slot < 0 || slot >= 27) return;

        // 전투 중 체크
        if (ffaManager != null && ffaManager.isInFight(player)) {
            player.sendMessage(fightMoveBlocked());
            player.closeInventory();
            return;
        }
        if (combatTagService != null && combatTagService.isInCombat(player)) {
            player.sendMessage(fightMoveBlocked());
            player.closeInventory();
            return;
        }

        switch (slot) {
            case 10 -> { // UHC
                player.closeInventory();
                uhcService.joinUhc(player);
                player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1f);
            }
            case 12 -> { // POT
                player.closeInventory();
                potService.joinPot(player);
                player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1.2f);
            }
            case 14 -> { // RANKED
                var wp = com.meteus.MeteusPlugin.getInstance();
                if (wp != null && wp.kitRegistry() != null) {
                    new RankedKitSelectorMenu(rankedService, wp.kitRegistry(), player).open(player);
                } else if (rankedService.isInQueue(player)) {
                    rankedService.leaveQueue(player);
                } else {
                    rankedService.joinQueue(player);
                }
            }
            case 16 -> { // FFA Arena
                player.closeInventory();
                if (ffaManager != null) {
                    ffaManager.enterPractice(player);
                }
            }
            case 22 -> { // Lobby
                player.closeInventory();
                lobbyService.teleportToLobby(player);
                player.playSound(player.getLocation(), Sound.ENTITY_ENDERMAN_TELEPORT, 1f, 1f);
            }
        }
    }

    /** 창 제목. 레거시 색 코드를 글자로 보여 주지 않는다. */
    public static Component title() {
        return Text.legacy("§8[ §6서버 게임 모드 선택 §8]");
    }

    /** 전투 중 이동 거부. 레거시 색 코드를 글자로 보여 주지 않는다. */
    public static Component fightMoveBlocked() {
        return Text.legacy("§c전투 중에는 메뉴를 통해 이동할 수 없습니다!");
    }

    /**
     * MiniMessage 제목 뒤에 레거시 색 꼬리를 붙인다.
     * 한 문자열에 섞으면 {@code §} 가 글자로 남는다.
     */
    public static Component modeTitle(String miniHead, String legacyTail) {
        return Text.mini(miniHead).append(Text.legacy(legacyTail));
    }

    private ItemStack createItem(Material mat, Component name, List<String> lore) {
        ItemStack item = new ItemStack(mat);
        ItemMeta meta = item.getItemMeta();
        if (meta != null) {
            meta.displayName(name == null ? Component.empty() : name);
            if (lore != null) {
                meta.lore(lore.stream().map(com.meteus.util.Text::item).toList());
            }
            meta.addItemFlags(org.bukkit.inventory.ItemFlag.HIDE_ATTRIBUTES);
            item.setItemMeta(meta);
        }
        return item;
    }

    private ItemStack createItem(Material mat, String name, List<String> lore) {
        return createItem(mat, Text.item(name), lore);
    }
}
