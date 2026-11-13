package com.meteus.game;

import com.meteus.arena.ArenaService;
import com.meteus.battle.PartyBattleService;
import com.meteus.kit.Kit;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.player.PlayerChangedWorldEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitTask;

/**
 * 크리퍼 킷을 "실제로 플레이하는 동안"에만 Creper 플러그인의 킷 전용 태그({@value #TAG})를 붙인다.
 *
 * <p>Creper 는 이 태그가 있는 플레이어의 TNT 설치와 크리퍼 알만 자동 점화한다. 태그는 엔티티
 * NBT 에 저장되므로(플레이어 데이터에 그대로 남는다) 이벤트에서 "붙이고 지우기"만 하면 접속
 * 종료·서버 크래시·킷 교체·다른 게임 이동 때 지워지지 않은 채 남아 UHC/POT/로비의 TNT까지
 * 자동 점화시킬 수 있다. 그래서 상태에서 매번 도출한다.</p>
 *
 * <ul>
 *   <li>아레나 월드 안이고, 관전 중이 아니며, 생존/모험 모드이고,</li>
 *   <li>유효 킷(진행 중 대결·파티 배틀의 킷, 없으면 선택한 킷)이 {@code CREEPER} 일 때만 태그를 가진다.</li>
 *   <li>접속/퇴장/월드 이동/사망/리스폰/플러그인 종료 때 즉시 동기화하고, 0.25초마다 한 번 더 보정한다.</li>
 * </ul>
 */
public final class CreeperKitTag implements Listener {

    /** Creper 플러그인과 cpvp 데이터팩이 쓰는 태그. */
    public static final String TAG = "cpvp_kit";
    public static final String KIT_ID = "CREEPER";

    private final Plugin plugin;
    private final FFAManager ffa;
    private final PartyBattleService battle;
    private BukkitTask task;

    public CreeperKitTag(Plugin plugin, FFAManager ffa, PartyBattleService battle) {
        this.plugin = plugin;
        this.ffa = ffa;
        this.battle = battle;
    }

    public void start() {
        // 재시작/리로드 직후: 이전 세션이 남긴 태그를 모두 정리하고 현재 상태로 다시 맞춘다.
        for (Player online : Bukkit.getOnlinePlayers()) sync(online);
        task = Bukkit.getScheduler().runTaskTimer(plugin, () -> {
            for (Player online : Bukkit.getOnlinePlayers()) sync(online);
        }, 5L, 5L);
    }

    public void shutdown() {
        if (task != null && !task.isCancelled()) task.cancel();
        task = null;
        for (Player online : Bukkit.getOnlinePlayers()) clear(online);
    }

    /** 현재 상태에 맞게 태그를 붙이거나 뗀다. 이미 맞으면 아무것도 하지 않는다. */
    public void sync(Player player) {
        if (player == null) return;
        boolean want = shouldHaveTag(player);
        boolean has = player.getScoreboardTags().contains(TAG);
        if (want && !has) player.addScoreboardTag(TAG);
        else if (!want && has) player.removeScoreboardTag(TAG);
    }

    public static void clear(Player player) {
        if (player != null) player.removeScoreboardTag(TAG);
    }

    boolean shouldHaveTag(Player player) {
        if (!player.isOnline() || player.isDead()) return false;
        GameMode mode = player.getGameMode();
        if (mode == GameMode.SPECTATOR || mode == GameMode.CREATIVE) return false;
        ArenaService arena = ffa.arena();
        if (arena == null || !arena.isArenaWorld(player.getWorld())) return false;
        if (ffa.isSpectating(player)) return false;
        return isCreeper(effectiveKit(player));
    }

    private Kit effectiveKit(Player player) {
        if (battle != null && battle.isInBattle(player)) return battle.kitOf(player);
        FightSession session = ffa.getFight(player);
        if (session != null && session.kit() != null) return session.kit();
        return ffa.getKit(player);
    }

    public static boolean isCreeper(Kit kit) {
        return kit != null && KIT_ID.equalsIgnoreCase(kit.id());
    }

    // ---- 즉시 동기화: 접속/퇴장은 지우는 쪽으로 확정한다(NBT 에 남지 않도록) ----

    @EventHandler(priority = EventPriority.LOWEST)
    public void onJoin(PlayerJoinEvent event) {
        // 지난 접속이 남긴 태그는 상태가 확정되기 전까지 무효다.
        clear(event.getPlayer());
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onQuit(PlayerQuitEvent event) {
        clear(event.getPlayer());
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onDeath(PlayerDeathEvent event) {
        clear(event.getPlayer());
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onRespawn(PlayerRespawnEvent event) {
        Player player = event.getPlayer();
        clear(player);
        Bukkit.getScheduler().runTask(plugin, () -> sync(player));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onWorldChange(PlayerChangedWorldEvent event) {
        sync(event.getPlayer());
    }
}
