package com.meteus.game;

import com.meteus.arena.ArenaService;
import com.meteus.arena.Cell;
import com.meteus.config.FFAConfig;
import com.meteus.data.MatchHistoryService;
import com.meteus.data.PlayerDataService;
import com.meteus.data.PlayerStats;
import com.meteus.kit.FoodPolicy;
import com.meteus.kit.Kit;
import com.meteus.kit.KitRegistry;
import com.meteus.ui.DisplayService;
import com.meteus.ui.HotbarItems;
import com.meteus.util.Messages;
import com.meteus.util.Players;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;

import java.time.Duration;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

public final class FFAManager {

    private final Plugin plugin;
    private final FFAConfig config;
    private final KitRegistry registry;
    private final ArenaService arena;
    private final PlayerDataService data;
    private final DisplayService displays;
    private final VisibilityService visibility;
    private final HotbarItems hotbar;
    private MatchHistoryService matchHistory;
    private com.meteus.gui.GuiServices gui;
    private com.meteus.ranked.RankedService rankedService;

    public void setRankedService(com.meteus.ranked.RankedService rankedService) {
        this.rankedService = rankedService;
    }

    public com.meteus.ranked.RankedService getRankedService() {
        return rankedService;
    }

    private final ConcurrentHashMap<UUID, Kit> kits = new ConcurrentHashMap<>();
    private final ConcurrentHashMap<UUID, FightSession> fights = new ConcurrentHashMap<>();
    /** fights.values()는 세션당 2개씩 중복되므로, 리스너용으로 중복 없는 스냅샷을 유지한다. */
    private volatile Set<FightSession> activeSessions = Set.of();
    private final Set<UUID> frozen = ConcurrentHashMap.newKeySet();
    private final Set<UUID> spectators = ConcurrentHashMap.newKeySet();
    private final ConcurrentHashMap<UUID, Location> respawnLocs = new ConcurrentHashMap<>();
    /** 허브 둘레에서 동시에 쓰는 1대1 스폰 칸. */
    private final Set<Integer> usedSpawnSlots = ConcurrentHashMap.newKeySet();
    private final ConcurrentHashMap<UUID, Integer> defaultGoals = new ConcurrentHashMap<>();
    private final ChallengeTracker challenges = new ChallengeTracker();
    // Maintains a live tally of how many players have each kit selected, so kitCount()
    // stays O(1) for the selector menu instead of scanning the player set on every open.
    private final ConcurrentHashMap<Kit, AtomicInteger> kitCounts = new ConcurrentHashMap<>();
    /** 허브 액션바 일정 간격 전송 쿨다운 (UUID → 마지막 전송 시각 ms). */
    private final ConcurrentHashMap<UUID, Long> actionBarCooldown = new ConcurrentHashMap<>();

    public int getDefaultGoal(UUID uuid) {
        if (uuid == null) return 1;
        if (data != null) {
            PlayerStats stats = data.get(uuid);
            if (stats != null) return stats.getDefaultGoal();
        }
        return defaultGoals.getOrDefault(uuid, 1);
    }

    public void setDefaultGoal(UUID uuid, int goal) {
        if (uuid == null) return;
        int clamped = Math.max(1, Math.min(goal, 10));
        defaultGoals.put(uuid, clamped);
        if (data != null) {
            PlayerStats stats = data.get(uuid);
            if (stats != null) {
                stats.setDefaultGoal(clamped);
            }
        }
    }

    private void assignKit(UUID playerId, Kit newKit) {
        // ConcurrentHashMap rejects null values, so route the "unassign" case to remove().
        Kit previous = (newKit == null) ? kits.remove(playerId) : kits.put(playerId, newKit);
        if (previous == newKit) return;
        if (previous != null) {
            kitCounts.computeIfAbsent(previous, k -> new AtomicInteger())
                    .updateAndGet(n -> Math.max(0, n - 1));
        }
        if (newKit != null) {
            kitCounts.computeIfAbsent(newKit, k -> new AtomicInteger())
                    .incrementAndGet();
        }
    }

    public FFAManager(Plugin plugin, FFAConfig config, KitRegistry registry, ArenaService arena, PlayerDataService data,
                      DisplayService displays, VisibilityService visibility, HotbarItems hotbar) {
        this.plugin = plugin;
        this.config = config;
        this.registry = registry;
        this.arena = arena;
        this.data = data;
        this.displays = displays;
        this.visibility = visibility;
        this.hotbar = hotbar;
    }

    public void setMatchHistory(MatchHistoryService matchHistory) {
        this.matchHistory = matchHistory;
    }

    public void setGui(com.meteus.gui.GuiServices gui) {
        this.gui = gui;
    }

    private org.bukkit.scheduler.BukkitTask backgroundSyncTask;
    private org.bukkit.scheduler.BukkitTask backgroundAsyncTask;

    /**
     * 백그라운드 작업 시작 (Paper 전용).
     * <ul>
     *   <li>전역 동기 타이머(10틱): 전원 void/추락/액션바 체크.</li>
     *   <li>비동기 타이머(60초): 만료 도전장 정리 (엔티티 접근 없음).</li>
     * </ul>
     */
    public void startBackgroundTasks() {
        backgroundSyncTask = Bukkit.getScheduler().runTaskTimer(plugin, this::tickAllPlayers, 10L, 10L);
        backgroundAsyncTask = Bukkit.getScheduler().runTaskTimerAsynchronously(plugin, () -> {
            try {
                challenges.purgeExpired();
            } catch (Throwable ignored) {}
        }, 1200L, 1200L);
    }

    public void shutdown() {
        if (backgroundSyncTask != null && !backgroundSyncTask.isCancelled()) {
            backgroundSyncTask.cancel();
        }
        if (backgroundAsyncTask != null && !backgroundAsyncTask.isCancelled()) {
            backgroundAsyncTask.cancel();
        }
        // 진행 중인 세션의 정리 루틴(해제/텔레포트/셀 반납)이 실행되지 않으면
        // 죽은 인스턴스가 플레이어·월드 참조를 계속 붙잡는다 → 여기서 직접 정리한다.
        try {
            for (FightSession session : Set.copyOf(activeSessions)) {
                try {
                    // 셧다운 중에는 플레이어를 건드리지 않고 상태만 정리한다.
                    clearSessionMaps(session);
                } catch (Throwable ignored) {}
            }
        } catch (Throwable ignored) {}
        fights.clear();
        activeSessions = Set.of();
        frozen.clear();
        spectators.clear();
        respawnLocs.clear();
        usedSpawnSlots.clear();
        kits.clear();
        defaultGoals.clear();
        practiceHits.clear();
        actionBarCooldown.clear();
        kitCounts.clear();
        challenges.clearAll();
    }

    private void tickAllPlayers() {
        final long now = System.currentTimeMillis();
        final Location loc = new Location(null, 0, 0, 0); // 할당 감소: 플레이어마다 재사용.
        for (Player player : Bukkit.getOnlinePlayers()) {
            if (!player.isOnline()) continue;
            if (arena == null || !arena.isArenaWorld(player.getWorld())) continue;
            player.getLocation(loc);

            // 1. 전투 중인 경우 void 임계값 및 SUMO 링아웃 체크
            FightSession session = fights.get(player.getUniqueId());
            if (session != null && session.isFighting()) {
                Kit kit = session.kit();
                if (kit != null) {
                    if (kit.id().equalsIgnoreCase("SUMO")) {
                        Cell cell = session.cell();
                        Location sumoCenter = arena != null ? arena.sumoCenter() : null;
                        double cx = cell != null ? (cell.centerX() + 0.5) : (sumoCenter != null ? sumoCenter.getX() : 500.5);
                        double cz = cell != null ? (cell.centerZ() + 0.5) : (sumoCenter != null ? sumoCenter.getZ() : 0.5);
                        double floorY = cell != null ? cell.floorY() : arena.floorY();
                        double dx = loc.getX() - cx;
                        double dz = loc.getZ() - cz;
                        double distSq = dx * dx + dz * dz;
                        // 링아웃 반경은 하드코딩하지 않고 셀의 실제 플랫폼 반경을 따른다.
                        // (킷 어드민에서 격리 반경을 바꾸면 셀은 재빌드되는데 판정만 13으로 남아
                        //  플랫폼 위에서 탈락하거나, 반경이 넓을 때 바닥을 걸어서 이탈할 수 있었다.)
                        double ring = cell != null ? Math.max(5, cell.radius()) : 13.0;
                        if (distSq > (ring * ring) || loc.getY() < (floorY - 4.0)) {
                            handleVoidElimination(player);
                            continue;
                        }
                    }
                    if (kit.isVoidEliminationEnabled()) {
                        double threshold = kit.voidY();
                        try {
                            Cell cell = session.cell();
                            if (cell != null) threshold = Math.max(threshold, cell.floorY() - 20);
                        } catch (Throwable ignored) {}
                        if (loc.getY() < threshold) {
                            handleVoidElimination(player);
                        }
                    }
                }
                continue;
            }

            // 2. 관전 중인 경우 허브 바닥 아래로 떨어지면 복귀
            if (isSpectating(player)) {
                if (loc.getY() < (arena.floorY() - 25)) {
                    returnToHub(player);
                }
                continue;
            }

            // 3. 허브 대기 중인 경우 허브 바닥 아래로 떨어지면 복귀 및 액션바 표시
            if (isWaitingInHub(player)) {
                if (loc.getY() < (arena.floorY() - 25)) {
                    returnToHub(player);
                    continue;
                }
                // 허브에서 야생으로 걸어서 벗어나면 조용히 복귀.
                // 격리셀 좌표(2048+)로 걸어가는 일을 원천 차단.
                try {
                    if (arena.isOutsideHub(loc, 30)) {
                        returnToHub(player);
                        continue;
                    }
                } catch (Throwable ignored) {}

                // 부스트(2초) 직후만 액션바 표시. 동일 내용은 1.2초 간격으로만 전송해 패킷 폭주 방지.
                if (now - com.meteus.command.FFACommands.getLastBoostTime(player.getUniqueId()) >= 2000L) {
                    Kit kit = getKit(player);
                    if (kit != null) {
                        Long last = actionBarCooldown.get(player.getUniqueId());
                        if (last == null || now - last >= 1200L) {
                            actionBarCooldown.put(player.getUniqueId(), now);
                            player.sendActionBar(kit.actionbarComponent());
                        }
                    }
                }
            }
        }
    }

    /**
     * 플레이어가 void 임계값 아래로 떨어져 탈락.
     * 일반 death와 동일하게 처리: 상대가 winner, 본인이 loser.
     */
    private void trackFight(FightSession session) {
        fights.put(session.p1(), session);
        fights.put(session.p2(), session);
        activeSessions = Set.copyOf(fights.values());
    }

    private void untrackFight(FightSession session) {
        fights.remove(session.p1(), session);
        fights.remove(session.p2(), session);
        activeSessions = Set.copyOf(fights.values());
    }

    public void handleVoidElimination(Player victim) {
        FightSession session = fights.get(victim.getUniqueId());
        if (session == null || session.isEnded() || !session.isFighting()) return;
        Player winner = Bukkit.getPlayer(session.opponentOf(victim.getUniqueId()));
        if (winner != null && winner.isOnline()) {
            handleRoundDefeat(victim, winner);
        } else if (claim(session)) {
            // 상대가 오프라인인 채로 보이드 탈락하면 handleDeath 는 사망 이벤트를 기다린다.
            // 하지만 보이드 탈락자는 아직 살아 있으므로, 셀만 반납하면 허브로 돌아오지 못한 채
            // 이미 재사용된 셀에 남을 수 있다. 즉시 세션을 정리하고 허브 상태로 복귀시킨다.
            clearSessionMaps(session);
            cancelRankedState(session.p1(), session.p2());
            statsOf(victim).addDeath();
            if (victim.isOnline()) {
                victim.setInvulnerable(false);
                // 상대가 없는 경기는 여기서 끝난다. 연습장 허브에 남겨 두면 다른 모드와 섞인다.
                sendToLobby(victim);
            }
            Cell cell = session.cell();
            Bukkit.getScheduler().runTaskLater(plugin, () -> arena.releaseCell(cell), 4L);
        }
    }

    public void onJoin(Player player) {
        onJoin(player, true);
    }

    public void onJoin(Player player, boolean teleportToFfaHub) {
        Kit defaultKit = registry.getKit(config.defaultKitId());
        if (defaultKit == null && !registry.getKits().isEmpty()) {
            defaultKit = registry.getKits().iterator().next();
        }
        if (defaultKit != null) {
            assignKit(player.getUniqueId(), defaultKit);
        }
        // 입장+킷 네임태그 원자 처리.
        displays.add(player, defaultKit);
        // 로비 입장 직후에는 킷 네임태그를 붙이지 않는다 (연습장에서 고른 킷이 로비까지 따라오는 버그 방지).
        if (!teleportToFfaHub) displays.clearKitTag(player);
        if (teleportToFfaHub) {
            returnTo(player, practiceCluster());
            // 관전 중 퇴장했던 플레이어는 다른 뷰어들에게 숨김 상태가 남아 있으므로 다시 드러낸다.
            revealWaiter(player);
        } else {
            spectators.remove(player.getUniqueId());
            frozen.remove(player.getUniqueId());
            visibility.showAll(player);
            refreshDisplays(player);
            revealWaiter(player);
        }
        // fights.keySet() 는 세션당 2개로 중복이고, revealWaiter 가 이미 같은 숨김을 적용하므로 생략.
        for (UUID specId : spectators) {
            Player spec = Bukkit.getPlayer(specId);
            if (spec != null) visibility.hide(player, spec);
        }
        if (arena != null) {
            arena.adjustDynamicPools();
        }
    }

    public void onQuit(Player player) {
        UUID uuid = player.getUniqueId();
        challenges.clear(uuid);
        practiceHits.remove(uuid);
        frozen.remove(uuid);
        spectators.remove(uuid);
        respawnLocs.remove(uuid);
        defaultGoals.remove(uuid);
        actionBarCooldown.remove(uuid);
        com.meteus.command.FFACommands.clearCooldown(uuid);
        // 퇴장자에 대한 숨김 엣지를 양방향으로 정리한다(온라인 뷰어의 Bukkit 숨김까지 해제).
        // "보는 쪽"만 지우면 관전 중 퇴장한 플레이어의 UUID 가 모든 뷰어 집합에 계속 쌓인다.
        visibility.releasePlayer(player);

        FightSession session = fights.get(uuid);
        if (session != null) {
            applyFightLeave(player, session);
        }

        assignKit(uuid, null);
        displays.remove(player);
        data.unload(uuid);
        if (arena != null) {
            arena.adjustDynamicPools();
        }
    }

    public void selectKit(Player player, Kit kit) {
        if (kit == null || isInFight(player) || isSpectating(player)) return;
        assignKit(player.getUniqueId(), kit);
        // 킷 네임태그는 연습장 아레나에서만 표시한다. 로비에서 /킷메뉴로 고른 킷이
        // 로비 머리 위에 따라붙던 문제를 선택 시점에서도 막는다.
        if (arena != null && arena.isArenaWorld(player.getWorld())) {
            displays.updateKit(player, kit);
        } else {
            displays.clearKitTag(player);
        }
        player.sendMessage(Messages.kitSelected(kit.displayName()));
        player.playSound(player.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 2f);
        // 연습장에서 대기 중이면 고른 킷을 바로 들게 한다.
        if (arena != null && isWaitingInHub(player)) {
            Players.reset(player);
            equipHubKit(player);
            FoodPolicy.lock(player);
        }
        refreshDisplays(player);
        if (arena != null && kit != null && kit.requiresIsolation()) {
            arena.adjustDynamicPools();
        }
    }

    public Kit getKit(Player player) {
        return kits.get(player.getUniqueId());
    }

    public int kitCount(Kit kit) {
        if (kit == null) return 0;
        var counter = kitCounts.get(kit);
        return counter == null ? 0 : counter.get();
    }

    public void handleChallengeHit(Player attacker, Player victim) {
        if (attacker.equals(victim) || isInFight(attacker) || isInFight(victim)) return;
        if (isSpectating(attacker) || isSpectating(victim)) return;

        // 상대가 나에게 보낸 대결 신청이 있다면 즉시 수락하여 대결 시작
        // (단, 신청된 킷과 내 선택 킷이 다르면 일반 경로의 동일킷 규칙을 그대로 적용)
        if (attacker.getUniqueId().equals(challenges.targetOf(victim.getUniqueId()))) {
            ChallengeTracker.Challenge incoming = challenges.getChallenge(victim.getUniqueId());
            Kit challengedKit = incoming != null ? incoming.kit() : null;
            Kit attackerKit = kits.get(attacker.getUniqueId());
            if (challengedKit != null && attackerKit != null && !challengedKit.equals(attackerKit)) {
                attacker.sendMessage(Messages.kitSameOnly());
                return;
            }
            acceptDuel(attacker, victim);
            return;
        }

        // Shift-타격 시 상세 규칙/판수 설정 GUI 오픈 (정식 대결 신청은 이 경로 또는 /duel).
        if (!attacker.isOnline()) return;
        if (attacker.isSneaking() && gui != null) {
            new com.meteus.gui.DuelSettingsMenu(gui, attacker, victim).open(attacker);
            return;
        }

        // 연습장: 대결 신청 없이, 서로가 서로를 때리면 전투가 걸린다.
        handlePracticeHit(attacker, victim);
    }

    /** 연습장 전투: 상대가 이 시간 안에 맞받아치면 전투가 시작된다. */
    private static final long PRACTICE_HIT_WINDOW_MS = 10_000L;

    private record PracticeHit(UUID target, long at) {}

    /** 마지막으로 때린 대상. 서로 때린 순간 전투를 건다. */
    private final ConcurrentHashMap<UUID, PracticeHit> practiceHits = new ConcurrentHashMap<>();

    private void handlePracticeHit(Player attacker, Player victim) {
        if (committedElsewhere(attacker) || committedElsewhere(victim)) return;
        UUID aId = attacker.getUniqueId();
        UUID vId = victim.getUniqueId();
        long now = System.currentTimeMillis();

        PracticeHit back = practiceHits.get(vId);
        boolean mutual = back != null && aId.equals(back.target()) && now - back.at() <= PRACTICE_HIT_WINDOW_MS;
        if (!mutual) {
            practiceHits.put(aId, new PracticeHit(vId, now));
            attacker.sendActionBar(com.meteus.util.Text.mini("<gray>" + com.meteus.util.Text.escape(victim.getName())
                    + "님이 맞받아치면 전투가 시작됩니다</gray>"));
            victim.sendActionBar(com.meteus.util.Text.mini("<yellow>" + com.meteus.util.Text.escape(attacker.getName())
                    + "님이 공격했습니다 — 맞받아치면 전투 시작</yellow>"));
            return;
        }

        Kit attackerKit = kits.get(aId);
        Kit victimKit = kits.get(vId);
        if (attackerKit == null || victimKit == null || !attackerKit.equals(victimKit)) {
            attacker.sendMessage(Messages.kitSameOnly());
            victim.sendMessage(Messages.kitSameOnly());
            return;
        }
        practiceHits.remove(aId);
        practiceHits.remove(vId);
        startPracticeFight(attacker, victim, attackerKit);
    }

    /**
     * 연습장 전투 시작. 듀얼과 달리 카운트다운/동결/텔레포트/결과 타이틀이 없다.
     * 허브에서 이미 킷을 들고 있으므로 그 자리에서 바로 싸운다. 서로의 모습만 보이고(격리), 관전자는 전부 본다.
     * 격리 셀이 필요한 킷과 스모는 전용 공간이 있어야 해서 기존 아레나 시작 경로를 쓴다.
     */
    private void startPracticeFight(Player p1, Player p2, Kit kit) {
        DuelSettings settings = DuelSettings.fromKit(kit, 1);
        if (kit.requiresIsolation() || kit.id().equalsIgnoreCase("SUMO")) {
            challenges.removeOutgoing(p1.getUniqueId());
            challenges.removeOutgoing(p2.getUniqueId());
            // 칸이 필요해서 듀얼과 같은 시작 경로를 빌리지만, 세션은 연습장으로 남긴다.
            startFightWithLocations(p1, p2, settings, p1.getLocation(), p2.getLocation(), true);
            return;
        }
        if (blockedByExistingFight(p1, p2)) return;
        challenges.removeOutgoing(p1.getUniqueId());
        challenges.removeOutgoing(p2.getUniqueId());

        Location loc1 = p1.getLocation();
        Location loc2 = p2.getLocation();
        FightSession session = new FightSession(p1.getUniqueId(), p2.getUniqueId(), kit, null, settings);
        session.setPractice(true);
        session.setLocations(loc1, loc2);
        session.setRoundSpawns(loc1.clone(), loc2.clone());
        session.setState(FightSession.State.FIGHTING);
        trackFight(session);

        // 서로만 보이게 격리 (관전자는 영향 없음: isolate 는 싸우는 사람의 시야만 바꾼다).
        visibility.isolate(p1, p2);
        visibility.isolate(p2, p1);
        for (Player p : new Player[]{p1, p2}) {
            Players.heal(p);
            p.setFireTicks(0);
            applyComboAttributes(p, kit);
        }
        for (Player p : new Player[]{p1, p2}) {
            p.sendActionBar(Messages.fightTitle());
            p.playSound(p.getLocation(), Sound.ENTITY_PLAYER_ATTACK_SWEEP, 1f, 1f);
            refreshDisplays(p);
        }
    }

    private void applyComboAttributes(Player player, Kit kit) {
        if (!kit.id().equalsIgnoreCase("COMBO")) return;
        try {
            var attr = player.getAttribute(org.bukkit.attribute.Attribute.ATTACK_SPEED);
            if (attr != null) attr.setBaseValue(1024.0);
        } catch (Throwable ignored) {}
        player.setMaximumNoDamageTicks(0);
        player.setNoDamageTicks(0);
    }

    public boolean sendDuelRequest(Player sender, Player target, DuelSettings settings) {
        if (sender == null || !sender.isOnline()) return false;
        if (target == null || !target.isOnline()) {
            sender.sendMessage(com.meteus.util.Text.mini("<red>대상이 온라인 상태가 아닙니다.</red>"));
            return false;
        }
        if (sender.equals(target)) {
            sender.sendMessage(Messages.cannotDuelSelf());
            return false;
        }
        if (committedElsewhere(sender) || committedElsewhere(target)) {
            sender.sendMessage(Messages.playerBusy());
            return false;
        }
        if (isInFight(sender) || isSpectating(sender)) {
            sender.sendMessage(com.meteus.util.Text.mini("<red>전투 중이거나 관전 중에는 대결을 신청할 수 없습니다.</red>"));
            return false;
        }
        if (isInFight(target) || isSpectating(target) || !isWaitingInHub(target)) {
            sender.sendMessage(Messages.playerBusy());
            return false;
        }
        if (settings == null || settings.kit() == null) {
            sender.sendMessage(Messages.kitRequired());
            return false;
        }
        // 이미 다른 대상에게 보낸 신청이 있으면 덮어쓰지 않고 거부 (조용한 분실 방지).
        UUID existingTarget = challenges.targetOf(sender.getUniqueId());
        if (existingTarget != null && !existingTarget.equals(target.getUniqueId())) {
            sender.sendMessage(com.meteus.util.Text.mini("<red>이미 다른 플레이어에게 보낸 대결 신청이 있습니다. 잠시 후 다시 시도하세요.</red>"));
            return false;
        }

        challenges.record(sender.getUniqueId(), target.getUniqueId(), settings, config.challengeTimeoutTicks() * 50L);
        sender.sendMessage(Messages.duelSent(target.getName(), settings.kit().displayName(), settings.targetWins()));

        sender.playSound(sender.getLocation(), Sound.BLOCK_NOTE_BLOCK_HAT, 1f, 1.5f);

        if (target.isOnline()) {
            target.sendMessage(Messages.duelInteractiveInvite(sender.getName(), settings));
            target.playSound(target.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 1.2f);
        }

        return true;
    }

    public boolean sendDuelRequest(Player sender, Player target, Kit kit) {
        return sendDuelRequest(sender, target, DuelSettings.fromKit(kit, getDefaultGoal(sender.getUniqueId())));
    }

    public boolean acceptDuel(Player target, Player challenger) {
        if (isInFight(target) || isSpectating(target)) {
            target.sendMessage(com.meteus.util.Text.mini("<red>현재 상태에서는 대결을 수락할 수 없습니다.</red>"));
            return false;
        }
        if (committedElsewhere(target) || committedElsewhere(challenger)) {
            target.sendMessage(Messages.playerBusy());
            return false;
        }
        if (challenger == null || !challenger.isOnline() || isInFight(challenger) || isSpectating(challenger) || !isWaitingInHub(challenger)) {
            target.sendMessage(com.meteus.util.Text.mini("<red>상대방이 오프라인이거나 현재 대결할 수 없는 상태입니다.</red>"));
            challenges.removeOutgoing(target.getUniqueId());
            if (challenger != null) challenges.removeOutgoing(challenger.getUniqueId());
            return false;
        }

        ChallengeTracker.Challenge challenge = challenges.getIncomingChallenge(target.getUniqueId(), challenger.getUniqueId());
        if (challenge == null) {
            target.sendMessage(Messages.noPendingDuel());
            return false;
        }

        DuelSettings duelSettings = challenge.settings();
        if (duelSettings == null) {
            Kit k = challenge.kit() != null ? challenge.kit() : kits.get(challenger.getUniqueId());
            if (k == null) k = registry.getKit(config.defaultKitId());
            duelSettings = DuelSettings.fromKit(k, getDefaultGoal(challenger.getUniqueId()));
        }

        DuelSettings finalSettings = duelSettings;
        if (!challenger.isOnline()) return true;
        Location loc1 = challenger.getLocation();
        if (!target.isOnline()) return true;
        Location loc2 = target.getLocation();
        // 양쪽 온라인 확인 후에만 신청 정리 (오프라인이면 신청 유지 + 다음 시도 가능).
        challenges.removeOutgoing(challenger.getUniqueId());
        challenges.removeOutgoing(target.getUniqueId());
        startFightWithLocations(challenger, target, finalSettings, loc1, loc2, false);
        return true;
    }

    public boolean denyDuel(Player target, Player challenger) {
        ChallengeTracker.Challenge challenge = (challenger != null)
                ? challenges.getIncomingChallenge(target.getUniqueId(), challenger.getUniqueId())
                : challenges.getLatestIncoming(target.getUniqueId());

        if (challenge == null) {
            target.sendMessage(Messages.noPendingDuel());
            return false;
        }

        challenges.removeOutgoing(challenge.challenger());
        String targetName = target.getName();
        Player c = Bukkit.getPlayer(challenge.challenger());
        // /duel deny 처럼 신청자 인자가 생략된 경우에도 실제 신청자 이름을 보여준다.
        String challengerName = c != null ? c.getName()
                : (challenger != null ? challenger.getName() : "상대방");
        target.sendMessage(Messages.duelDeclinedTarget(challengerName));
        if (c != null && c.isOnline()) {
            c.sendMessage(Messages.duelDeclinedSender(targetName));
            c.playSound(c.getLocation(), Sound.BLOCK_NOTE_BLOCK_BASS, 1f, 0.8f);
        }
        return true;
    }

    public ChallengeTracker getChallenges() {
        return challenges;
    }

    public void startFight(Player p1, Player p2, Kit kit) {
        int goal = getDefaultGoal(p1.getUniqueId());
        startFight(p1, p2, DuelSettings.fromKit(kit, goal));
    }

    public void startFight(Player p1, Player p2, DuelSettings settings) {
        if (!p1.isOnline() || !p2.isOnline()) {
            cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
            return;
        }
        Location loc1 = p1.getLocation();
        Location loc2 = p2.getLocation();
        startFightWithLocations(p1, p2, settings, loc1, loc2, false);
    }

    private void startFightWithLocations(Player p1, Player p2, DuelSettings settings, Location loc1, Location loc2, boolean practice) {
        // 동시 수락/어드민 강제시작 등으로 세션이 덮어씌워져 셀·세션이 유실되는 것을 방지.
        // 같은 페어의 세션이 이미 있으면 그 종료가 랭크 결과를 기록하므로 매핑은 남긴다.
        if (blockedByExistingFight(p1, p2)) return;
        Kit kit = settings.kit();
        if (kit == null) kit = registry.getKit(config.defaultKitId());
        if (kit == null && !registry.getKits().isEmpty()) kit = registry.getKits().iterator().next();
        if (kit == null) {
            cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
            return;
        }

        final Kit finalKit = kit;
        final DuelSettings finalSettings = settings.kit() == kit ? settings : settings.withKit(kit);

        if (finalKit.requiresIsolation()) {
            Cell cell = arena.acquireCell(finalKit);
            if (cell == null) {
                scheduleStartFightRetry(p1, p2, finalSettings, 0, loc1, loc2, practice);
                return;
            }
            proceedWithIsolatedFight(p1, p2, finalSettings, cell, loc1, loc2, practice);
        } else {
            // 비격리 킷. 스모는 전용 링에서 마주 보고, 듀얼·랭크전은 개인전 중심을 비운 둘레에서 마주 본다.
            // 돌아가기 좌표는 이동 전 위치 그대로 둔다.
            Location return1 = loc1 == null ? null : loc1.clone();
            Location return2 = loc2 == null ? null : loc2.clone();
            Location fight1 = loc1;
            Location fight2 = loc2;
            int slot = -1;
            if (finalKit.id().equalsIgnoreCase("SUMO") && arena != null && arena.world() != null) {
                Location s1 = arena.sumoSpawn1();
                Location s2 = arena.sumoSpawn2();
                boolean ok1 = p1.teleport(s1);
                boolean ok2 = p2.teleport(s2);
                if (!ok1 || !ok2) {
                    if (ok1) p1.teleport(loc1);
                    if (ok2) p2.teleport(loc2);
                    cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
                    if (p1.isOnline()) p1.sendMessage(Messages.arenaPreparing());
                    if (p2.isOnline()) p2.sendMessage(Messages.arenaPreparing());
                    return;
                }
                fight1 = s1;
                fight2 = s2;
            } else if (!practice && arena != null && arena.world() != null) {
                Location hub = arena.hubSpawn();
                slot = claimSpawnSlot();
                double radius = Math.max(12.0, Math.min(40.0, config.platformRadius() * 0.45));
                Location[] pair = MatchSpawns.facingPair(hub.getWorld(), hub.getX(), hub.getY(), hub.getZ(), slot, radius);
                boolean ok1 = p1.teleport(pair[0]);
                boolean ok2 = p2.teleport(pair[1]);
                if (!ok1 || !ok2) {
                    releaseSpawnSlot(slot);
                    if (ok1) p1.teleport(loc1);
                    if (ok2) p2.teleport(loc2);
                    cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
                    if (p1.isOnline()) p1.sendMessage(Messages.arenaPreparing());
                    if (p2.isOnline()) p2.sendMessage(Messages.arenaPreparing());
                    return;
                }
                fight1 = pair[0];
                fight2 = pair[1];
            }
            int countdown = config.countdownSeconds();
            FightSession session = new FightSession(p1.getUniqueId(), p2.getUniqueId(), finalKit, null, finalSettings);
            session.setPractice(practice);
            if (slot >= 0) session.setSpawnSlot(slot);
            session.setLocations(return1, return2);
            session.setRoundSpawns(fight1 == null ? null : fight1.clone(), fight2 == null ? null : fight2.clone());
            trackFight(session);

            boolean spec1 = false;
            boolean spec2 = false;
            if (p1.isOnline() && fights.get(p1.getUniqueId()) == session) {
                spec1 = isSpectating(p1);
                prepareFighter(p1, finalKit, countdown);
                visibility.isolate(p1, p2);
                p1.sendMessage(Messages.fightStart(p2.getName()));
                refreshDisplays(p1);
            }

            if (p2.isOnline() && fights.get(p2.getUniqueId()) == session) {
                spec2 = isSpectating(p2);
                prepareFighter(p2, finalKit, countdown);
                visibility.isolate(p2, p1);
                p2.sendMessage(Messages.fightStart(p1.getName()));
                refreshDisplays(p2);
            }
            // isolate 가 끝난 뒤에 해야 상대 시야가 다시 가려지지 않는다.
            if (spec1) revealExSpectator(p1, p2);
            if (spec2) revealExSpectator(p2, p1);

            startCountdown(p1, p2, session, countdown);
        }
    }

    private void scheduleStartFightRetry(Player p1, Player p2, DuelSettings settings, int attempt, Location loc1, Location loc2, boolean practice) {
        if (attempt == 0) {
            if (p1.isOnline()) p1.sendMessage(Messages.arenaPreparing());
            if (p2.isOnline()) p2.sendMessage(Messages.arenaPreparing());
        }
        if (attempt >= 10) {
            if (p1.isOnline()) p1.sendMessage(Messages.arenaFull());
            if (p2.isOnline()) p2.sendMessage(Messages.arenaFull());
            cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
            challenges.removeOutgoing(p1.getUniqueId());
            challenges.removeOutgoing(p2.getUniqueId());
            return;
        }
        Bukkit.getScheduler().runTaskLater(plugin, () -> resumeStartFight(p1, p2, settings, attempt, loc1, loc2, practice), 10L);
    }

    private void resumeStartFight(Player p1, Player p2, DuelSettings settings, int attempt, Location loc1, Location loc2, boolean practice) {
        if (!p1.isOnline() || !p2.isOnline()) {
            cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
            challenges.removeOutgoing(p1.getUniqueId());
            challenges.removeOutgoing(p2.getUniqueId());
            return;
        }
        if (blockedByExistingFight(p1, p2)) {
            challenges.removeOutgoing(p1.getUniqueId());
            challenges.removeOutgoing(p2.getUniqueId());
            return;
        }
        Cell cell = arena.acquireCell(settings.kit());
        if (cell == null) {
            scheduleStartFightRetry(p1, p2, settings, attempt + 1, loc1, loc2, practice);
            return;
        }
        proceedWithIsolatedFight(p1, p2, settings, cell, loc1, loc2, practice);
    }

    /**
     * 이 대결을 지금 시작하면 안 되면 true.
     * 같은 두 사람의 세션이 이미 있으면 랭크 매핑을 지우지 않는다. 늦는 셀 재시도가
     * 방금 시작된 랭크 경기의 activeRankedMatches 를 지우고 결과 저장을 건너뛰게 하던 경로다.
     * 다른 상대와의 전투이거나 파티 배틀에 들어가 이 대결이 시작되지 못할 때만 매핑을 정리한다.
     */
    private boolean blockedByExistingFight(Player p1, Player p2) {
        boolean busy = isInFight(p1) || isInFight(p2) || inPartyBattle(p1) || inPartyBattle(p2);
        if (!busy) return false;
        FightSession left = fights.get(p1.getUniqueId());
        FightSession right = fights.get(p2.getUniqueId());
        if (left == null || left != right) {
            cancelRankedState(p1.getUniqueId(), p2.getUniqueId());
        }
        return true;
    }

    /** 랭크 매치가 잡혀 있거나 파티 배틀 명단에 있으면 1v1 을 새로 열지 않는다. */
    private boolean committedElsewhere(Player player) {
        if (player == null) return false;
        if (rankedService != null && rankedService.isRankedMatch(player.getUniqueId())) return true;
        return inPartyBattle(player);
    }

    private boolean inPartyBattle(Player player) {
        if (player == null || !(plugin instanceof com.meteus.MeteusPlugin hub)) return false;
        com.meteus.social.SocialServices social = hub.socialServices();
        return social != null && social.battle() != null && social.battle().isInBattle(player);
    }

    private void proceedWithIsolatedFight(Player p1, Player p2, DuelSettings settings, Cell cell, Location loc1, Location loc2, boolean practice) {
        Kit kit = settings.kit();
        Location s1 = cell.spawn1();
        Location s2 = cell.spawn2();
        int countdown = config.isolatedCountdownSeconds();

        FightSession session = new FightSession(p1.getUniqueId(), p2.getUniqueId(), kit, cell, settings);
        session.setPractice(practice);
        session.setLocations(loc1, loc2);
        session.setRoundSpawns(s1.clone(), s2.clone());
        trackFight(session);

        boolean ok1 = p1.teleport(s1);
        boolean ok2 = p2.teleport(s2);
        if (!ok1 || !ok2) {
            plugin.getLogger().warning("[Duel] 격리 셀 이동 실패 — 전투 중단.");
            abortFight(session);
            return;
        }
        boolean spec1 = false;
        boolean spec2 = false;
        if (p1.isOnline() && fights.get(p1.getUniqueId()) == session) {
            spec1 = isSpectating(p1);
            prepareFighter(p1, kit, countdown);
            visibility.isolate(p1, p2);
            p1.sendMessage(Messages.fightStart(p2.getName()));
            refreshDisplays(p1);
        }

        if (p2.isOnline() && fights.get(p2.getUniqueId()) == session) {
            spec2 = isSpectating(p2);
            prepareFighter(p2, kit, countdown);
            visibility.isolate(p2, p1);
            p2.sendMessage(Messages.fightStart(p1.getName()));
            refreshDisplays(p2);
        }
        if (spec1) revealExSpectator(p1, p2);
        if (spec2) revealExSpectator(p2, p1);

        if (fights.get(p1.getUniqueId()) == session && fights.get(p2.getUniqueId()) == session
                && !session.isEnded()) {
            startCountdown(p1, p2, session, countdown);
        } else {
            abortFight(session);
        }
    }

    private void prepareFighter(Player player, Kit kit, int countdown) {
        // 관전 상태로 큐/대결에 들어온 경우 전투 상태로 완전히 전환한다.
        if (spectators.remove(player.getUniqueId())) {
            // 모두에게 다시 보이면 다른 경기의 파이터에게도 노출된다.
            // 허브 공개와 상대 공개는 양쪽 isolate 가 끝난 뒤 revealExSpectator 가 한다.
            player.setCollidable(true);
            player.setAllowFlight(false);
            player.setFlying(false);
        }
        Players.reset(player);
        player.setGameMode(GameMode.SURVIVAL);
        com.meteus.data.CustomKitData custom = statsOf(player).getActiveCustomKit(kit.id());
        if (custom != null) {
            custom.applyTo(player, kit);
        } else {
            // 배치는 이제 개인 설정이 아니라 킷에 저장된 서버 전체 공통값이다.
            kit.apply(player);
        }
        applyComboAttributes(player, kit);
        player.setInvulnerable(true);
        frozen.add(player.getUniqueId());
    }

    private void unfreeze(Player player) {
        frozen.remove(player.getUniqueId());
        // 불사(Undying) 킷이라도 서버 무적(invulnerable)을 켜지 않는다.
        // 서버 무적이면 피격 모션/넉백/사운드가 전혀 안 나오므로,
        // 데미지 무효는 CombatListener에서 damage=0 으로 처리한다.
        // → "저항 효과" 처럼 맞긴 맞는 느낌으로 동작.
        if (player.isOnline()) {
            player.setInvulnerable(false);
            Kit kit = getKit(player);
            if (kit != null && kit.id().equalsIgnoreCase("COMBO")) {
                player.setMaximumNoDamageTicks(0);
                player.setNoDamageTicks(0);
            }
        }
    }

    private void startCountdown(Player p1, Player p2, FightSession session, int countdown) {
        java.util.concurrent.atomic.AtomicInteger n = new java.util.concurrent.atomic.AtomicInteger(countdown);
        // Paper 동기 타이머: 정확히 매 1초마다 카운트다운.
        Bukkit.getScheduler().runTaskTimer(plugin, task -> {
            Player a = Bukkit.getPlayer(p1.getUniqueId());
            Player b = Bukkit.getPlayer(p2.getUniqueId());
            if (a == null || b == null || session.isEnded()
                    || fights.get(a.getUniqueId()) != session || fights.get(b.getUniqueId()) != session) {
                abortFight(session);
                task.cancel();
                return;
            }
            int current = n.getAndDecrement();
            if (current > 0) {
                Title.Times times = Title.Times.times(Duration.ZERO, Duration.ofMillis(900), Duration.ofMillis(100));
                Title title = Title.title(Messages.countdownNumber(current), Messages.countdownFreeze(), times);
                if (a.isOnline()) {
                    a.showTitle(title);
                    a.playSound(a.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 2f);
                }
                if (b.isOnline()) {
                    b.showTitle(title);
                    b.playSound(b.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 2f);
                }
            } else {
                Title.Times times = Title.Times.times(Duration.ZERO, Duration.ofSeconds(1), Duration.ofMillis(500));
                Title title = Title.title(Messages.fightTitle(), Component.empty(), times);
                if (a.isOnline()) {
                    a.showTitle(title);
                    a.playSound(a.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 1.5f);
                }
                if (b.isOnline()) {
                    b.showTitle(title);
                    b.playSound(b.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 1.5f);
                }

                int grace = config.postCountdownGraceTicks();
                if (grace > 0) {
                    Bukkit.getScheduler().runTaskLater(plugin, () -> {
                        // 유예 시간 동안 세션이 끝나고 새 대결이 시작됐다면, 그 새 세션의 카운트다운 동결을
                        // 풀어버리지 않도록 아직 이 세션에 속한 플레이어만 해제한다.
                        // (종료된 세션의 동결 해제는 abortFight/endFight가 이미 처리한다.)
                        if (session.isEnded()) return;
                        Player aa = Bukkit.getPlayer(p1.getUniqueId());
                        Player bb = Bukkit.getPlayer(p2.getUniqueId());
                        boolean aIn = aa != null && fights.get(aa.getUniqueId()) == session;
                        boolean bIn = bb != null && fights.get(bb.getUniqueId()) == session;
                        if (aIn) unfreeze(aa);
                        if (bIn) unfreeze(bb);
                        if (aIn || bIn) session.setState(FightSession.State.FIGHTING);
                    }, grace);
                } else {
                    unfreeze(a);
                    unfreeze(b);
                    session.setState(FightSession.State.FIGHTING);
                }
                task.cancel();
            }
        }, 1L, 20L);
    }

    public void handleRoundDefeat(Player victim, Player killer) {
        FightSession session = fights.get(victim.getUniqueId());
        if (session == null) return;

        if (killer == null) {
            UUID oppId = session.opponentOf(victim.getUniqueId());
            killer = Bukkit.getPlayer(oppId);
        }

        if (killer == null || !killer.isOnline()) {
            abortFight(session);
            return;
        }

        // 원자적 라운드 선점: FIGHTING 상태에서만 1회 처리 (데미지+void 중복 호출 방지).
        final int killerWins;
        final int victimWins;
        final int targetWins;
        final int round;
        synchronized (session) {
            if (session.isEnded() || !session.isFighting()) return;
            session.setState(FightSession.State.COUNTDOWN);
            killerWins = session.addWin(killer.getUniqueId());
            victimWins = session.winsOf(victim.getUniqueId());
            targetWins = session.targetWins();
            round = session.currentRound();
            if (killerWins < targetWins) {
                session.nextRound();
            }
        }

        victim.getWorld().spawnParticle(org.bukkit.Particle.CLOUD, victim.getLocation().clone().add(0, 1, 0), 20, 0.3, 0.5, 0.3, 0.1);
        victim.getWorld().playSound(victim.getLocation(), Sound.ENTITY_PLAYER_DEATH, 1f, 1f);

        if (killerWins >= targetWins) {
            endFight(killer, victim);
            return;
        }

        // 마지막 라운드가 아니어도 모든 킬은 킬로그에 남긴다 (스코어 포함).
        Bukkit.broadcast(Messages.killLog(victim.getName(), killer.getName(), killerWins + " : " + victimWins));

        Title.Times times = Title.Times.times(Duration.ZERO, Duration.ofMillis(1200), Duration.ofMillis(400));

        final Player k = killer;
        final Player v = victim;
        final FightSession fs = session;
        final String killerName = killer.getName();

        if (k.isOnline()) {
            k.sendMessage(Messages.roundBroadcast(killerName, killerWins, victimWins, targetWins, round));
            k.showTitle(Title.title(Messages.roundWonTitle(), Messages.roundSubtitle(killerWins, victimWins, targetWins), times));
            k.playSound(k.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.6f);
            k.setInvulnerable(true);
            k.setFallDistance(0f);
            k.setVelocity(new org.bukkit.util.Vector(0, 0, 0));
            frozen.add(k.getUniqueId());
        }

        if (v.isOnline()) {
            v.sendMessage(Messages.roundBroadcast(killerName, killerWins, victimWins, targetWins, round));
            v.showTitle(Title.title(Messages.roundLostTitle(), Messages.roundSubtitle(victimWins, killerWins, targetWins), times));
            v.playSound(v.getLocation(), Sound.ENTITY_VILLAGER_NO, 1f, 1f);
            v.setInvulnerable(true);
            v.setFallDistance(0f);
            v.setVelocity(new org.bukkit.util.Vector(0, 0, 0));
            frozen.add(v.getUniqueId());
            Location spawnV = fs.roundSpawnOf(v.getUniqueId());
            // 셀 바닥 기준으로 판정한다(허브 바닥과 높이가 다를 수 있다).
            double rescueFloorY = fs.cell() != null ? fs.cell().floorY() : arena.floorY();
            if (spawnV != null && v.getLocation().getY() < rescueFloorY - 5) {
                v.teleport(spawnV);
            }
        }

        if (fs.cell() != null) {
            arena.cleanCellBetweenRounds(fs.cell(), () -> scheduleRoundRestart(fs, k, v));
        } else {
            scheduleRoundRestart(fs, k, v);
        }
    }

    /** 라운드 재시작: 셀 롤백 완료 후에만 텔레포트+카운트다운 (용암/물 복원 레이스 제거). */
    private void scheduleRoundRestart(FightSession fs, Player k, Player v) {
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            UUID kid = k.getUniqueId();
            UUID vid = v.getUniqueId();
            Player kk = Bukkit.getPlayer(kid);
            Player vv = Bukkit.getPlayer(vid);
            // 한쪽이라도 오프라인/세션 종료면 생존자를 고립시키지 말고 중단.
            if (fs.isEnded() || kk == null || vv == null
                    || fights.get(kid) != fs || fights.get(vid) != fs) {
                abortFight(fs);
                return;
            }

            Location spawnK = fs.roundSpawnOf(kid);
            Location spawnV = fs.roundSpawnOf(vid);
            int countdown = config.countdownSeconds();

            boolean okK = (spawnK == null) || kk.teleport(spawnK);
            boolean okV = (spawnV == null) || vv.teleport(spawnV);
            if (!okK || !okV || fs.isEnded() || fights.get(kid) != fs || fights.get(vid) != fs) {
                abortFight(fs);
                return;
            }
            if (fs.isEnded() || !kk.isOnline()) return;
            prepareFighter(kk, fs.kit(), countdown);
            refreshDisplays(kk);

            if (fs.isEnded() || !vv.isOnline()) return;
            prepareFighter(vv, fs.kit(), countdown);
            refreshDisplays(vv);

            startCountdown(kk, vv, fs, countdown);
        }, 20L);
    }

    public void endFight(Player winner, Player loser) {
        FightSession s = fights.get(winner.getUniqueId());
        if (s == null) s = fights.get(loser.getUniqueId());
        if (!claim(s)) return;
        final FightSession session = s;
        clearSessionMaps(session);

        PlayerStats ws = statsOf(winner);
        PlayerStats ls = statsOf(loser);
        ws.addKill();
        ls.addDeath();

        if (matchHistory != null) {
            matchHistory.record(winner.getUniqueId(), winner.getName(), loser.getUniqueId(), loser.getName(),
                    session.kit(), ws.getCurrentKillstreak());
        }

        int wWins = session.winsOf(winner.getUniqueId());
        int lWins = session.winsOf(loser.getUniqueId());
        int targetWins = session.targetWins();

        // 랭크전 여부는 handleMatchEnd가 activeRankedMatches를 제거하기 전에 판정해야 한다.
        boolean rankedMatch = rankedService != null && rankedService.isRankedMatch(winner.getUniqueId());
        if (rankedService != null) {
            rankedService.handleMatchEnd(winner, loser, wWins, lWins, session);
        }
        // 단판이든 다판이든 마지막 킬도 같은 킬로그 형식으로 남긴다 (다판은 최종 스코어, 단판은 남은 하트).
        if (targetWins > 1) {
            Bukkit.broadcast(Messages.killLog(loser.getName(), winner.getName(), wWins + " : " + lWins));
        } else {
            double hp = winner.isOnline() ? winner.getHealth() : 0.0;
            String hearts = String.format(java.util.Locale.ROOT, "%.2f", hp / 2.0);
            Bukkit.broadcast(Messages.killBroadcast(loser.getName(), winner.getName(), hearts));
        }

        boolean practiceFight = session.isPractice();
        // 리스폰 위치는 동기적으로 확정 (DO_IMMEDIATE_RESPAWN이면 이벤트가 스케줄보다 먼저 돈다).
        // 경기가 끝나면 진 사람은 로비로 간다. 다음 라운드가 남은 경우는 endFight 까지 오지 않는다.
        if (loser.isDead()) rememberLobbyRespawn(loser);
        if (winner.isOnline()) {
            winner.setInvulnerable(false);
            // 랭크전은 RankedService가 VICTORY/RANK UP/DEFEAT 타이틀을 이미 띄운다.
            // 일반 결과 타이틀을 곧바로 덮어쓰면 승급 연출이 보이지 않으므로 생략.
            if (!rankedMatch && !practiceFight) showResultTitle(winner, true, loser.getName());
            if (practiceFight) {
                // 연습장에서 이긴 사람은 싸우기 전 자리로 돌아간다. 듀얼·랭크전 승자는 로비로 보낸다.
                returnTo(winner, session.locOf(winner.getUniqueId()));
            } else {
                sendToLobby(winner);
            }
            refreshDisplays(winner);
        }
        if (loser.isOnline()) {
            loser.setInvulnerable(false);
            if (!rankedMatch && !practiceFight) showResultTitle(loser, false, winner.getName());
            if (!loser.isDead()) sendToLobby(loser);
            refreshDisplays(loser);
        }

        Cell cell = session.cell();
        Bukkit.getScheduler().runTaskLater(plugin, () -> arena.releaseCell(cell), 4L);
    }

    public void handleDeath(Player victim) {
        FightSession session = fights.get(victim.getUniqueId());
        if (session == null) return;
        Player winner = Bukkit.getPlayer(session.opponentOf(victim.getUniqueId()));
        if (winner != null && winner.isOnline()) {
            handleRoundDefeat(victim, winner);
        } else if (claim(session)) {
            clearSessionMaps(session);
            cancelRankedState(session.p1(), session.p2());
            statsOf(victim).addDeath();
            if (victim.isDead()) rememberLobbyRespawn(victim);
            else sendToLobby(victim);
            Cell cell = session.cell();
            Bukkit.getScheduler().runTaskLater(plugin, () -> arena.releaseCell(cell), 4L);
        }
    }

    private void abortFight(FightSession session) {
        if (session == null || !session.tryEnd()) return;
        clearSessionMaps(session);
        cancelRankedState(session.p1(), session.p2());
        Player a = Bukkit.getPlayer(session.p1());
        Player b = Bukkit.getPlayer(session.p2());
        // 종료 직후 같은 틱에 새 세션이 시작된 경우, 그 새 세션의 상태를 덮어쓰지 않는다.
        if (a != null && fights.get(session.p1()) == null) { unfreeze(a); returnTo(a, session.locOf(session.p1())); }
        if (b != null && fights.get(session.p2()) == null) { unfreeze(b); returnTo(b, session.locOf(session.p2())); }
        Cell cell = session.cell();
        Bukkit.getScheduler().runTaskLater(plugin, () -> arena.releaseCell(cell), 4L);
    }

    /**
     * Cleans up the fight session, releasing cells and restoring participant states.
     */
    private void clearSession(FightSession session) {
        abortFight(session);
    }

    private boolean claim(FightSession session) {
        if (session == null) return false;
        return session.tryEnd();
    }

    private void clearSessionMaps(FightSession session) {
        // 새 세션을 덮어쓰지 않도록 조건부 제거 (종료→즉시 재시작 레이스 방지).
        untrackFight(session);
        releaseSpawnSlot(session.spawnSlot());
        // 이미 새 세션이 시작된 플레이어의 frozen 플래그를 옛 세션이 지워버리지 않도록 확인.
        if (fights.get(session.p1()) == null) frozen.remove(session.p1());
        if (fights.get(session.p2()) == null) frozen.remove(session.p2());
    }

    private void showResultTitle(Player player, boolean won, String other) {
        Title.Times times = Title.Times.times(Duration.ofMillis(100), Duration.ofMillis(1500), Duration.ofMillis(500));
        player.showTitle(Title.title(
                won ? Messages.wonTitle() : Messages.defeatTitle(),
                won ? Messages.wonSubtitle(other) : Messages.defeatSubtitle(other),
                times));
    }

    public boolean isSpectating(Player player) {
        return player != null && spectators.contains(player.getUniqueId());
    }

    public Set<UUID> spectators() {
        return java.util.Collections.unmodifiableSet(spectators);
    }

    public void toggleSpectate(Player player) {
        if (isInFight(player)) return;
        if (!isSpectating(player) && !arena.isArenaWorld(player.getWorld())) {
            // 관전은 아레나 허브 전용. 로비/난투장에서 켜면 그 월드에서 무한 투명 + 비행 상태가 된다.
            player.sendMessage(com.meteus.util.Text.mini("<red>관전은 연습장(아레나)에서만 사용할 수 있습니다.</red>"));
            return;
        }
        if (spectators.remove(player.getUniqueId())) {
            revealWaiter(player);
            applyHubState(player);
            player.sendMessage(Messages.spectateOff());
        } else {
            spectators.add(player.getUniqueId());
            Players.reset(player);
            player.setGameMode(GameMode.ADVENTURE);
            player.setInvulnerable(true);
            player.setAllowFlight(true);
            player.setFlying(true);
            player.setCollidable(false);
            player.addPotionEffect(new PotionEffect(PotionEffectType.INVISIBILITY, Integer.MAX_VALUE, 0, false, false, false));
            hotbar.give(player);
            for (Player other : Bukkit.getOnlinePlayers()) {
                if (!other.equals(player)) visibility.hide(other, player);
            }
            visibility.showAll(player);
            player.sendMessage(Messages.spectateOn());
            refreshDisplays(player);
        }
    }

    /**
     * 관전 중에 메뉴/명령/NPC로 아레나 밖(로비·난투장·POT)으로 나간 경우 관전 상태를 조용히 해제한다.
     * 예전에는 일부 경로(/hub)만 해제해서, 나머지 경로로 나가면 무한 투명화가 남고
     * 모든 플레이어에게 숨겨진 채로 다른 모드를 돌아다닐 수 있었다.
     */
    public void exitSpectateOnLeave(Player player) {
        if (player == null || !spectators.remove(player.getUniqueId())) return;
        // revealToAll 은 격리 중인 파이터의 hide 까지 풀어서, 허브로 나간 사람이 전투 시야에 들어온다.
        revealWaiter(player);
        player.removePotionEffect(PotionEffectType.INVISIBILITY);
        player.setCollidable(true);
        player.setInvulnerable(false);
        if (player.getGameMode() == GameMode.SURVIVAL || player.getGameMode() == GameMode.ADVENTURE) {
            player.setFlying(false);
            player.setAllowFlight(false);
        }
    }

    /**
     * 배틀처럼 FFA 흐름 밖에서 아레나로 들어온 참가자의 가시성을 복구한다.
     * (이전 1v1 관전/격리 상태가 남아 있으면 같은 팀끼리 서로 보이지 않는다.)
     */
    public void restoreVisibility(Player player) {
        if (player == null || !player.isOnline()) return;
        visibility.showAll(player);
        visibility.revealToAll(player);
    }

    private void revealWaiter(Player player) {
        for (Player other : Bukkit.getOnlinePlayers()) {
            if (other.equals(player)) continue;
            if (isInFight(other)) visibility.hide(other, player);
            else visibility.show(other, player);
        }
    }

    /**
     * 관전으로 모두에게 숨었던 참가자를 경기 시작 시점에 되돌린다.
     * 허브 플레이어에게는 보이고, 다른 경기의 파이터에게는 계속 숨긴 뒤, 이번 상대에게만 다시 보인다.
     */
    private void revealExSpectator(Player player, Player opponent) {
        revealWaiter(player);
        if (opponent != null && opponent.isOnline()) visibility.show(opponent, player);
    }

    public void returnToHub(Player player) {
        returnTo(player, arena.hubSpawn());
    }

    private int claimSpawnSlot() {
        for (int i = 0; i < MatchSpawns.PAIR_SLOTS; i++) {
            if (usedSpawnSlots.add(i)) return i;
        }
        return 0;
    }

    private void releaseSpawnSlot(int slot) {
        if (slot >= 0) usedSpawnSlots.remove(slot);
    }

    /** 로비 스폰. 플러그인/로비가 없으면 null. */
    private Location lobbySpawn() {
        try {
            com.meteus.MeteusPlugin wp = com.meteus.MeteusPlugin.getInstance();
            if (wp != null && wp.lobbyService() != null) {
                Location lobby = wp.lobbyService().lobbySpawn();
                if (lobby != null) return lobby.clone();
            }
        } catch (Throwable ignored) {}
        return null;
    }

    /** 사망 리스폰이 로비로 가도록 미리 적는다. 세션이 끝난 뒤에만 쓴다. */
    private void rememberLobbyRespawn(Player player) {
        if (player == null) return;
        Location lobby = lobbySpawn();
        Location dest = lobby != null ? lobby : (arena != null ? arena.hubSpawn() : null);
        if (dest != null) respawnLocs.put(player.getUniqueId(), dest);
    }

    /**
     * 경기가 끝난 플레이어를 로비로 보낸다.
     * 호출 전에 세션을 빼 두어야 한다. 남아 있으면 로비 이동이 탈주로 처리된다.
     * 이미 죽은 플레이어는 리스폰 좌표만 잡아 둔다.
     */
    private void sendToLobby(Player player) {
        if (player == null || !player.isOnline()) return;
        if (player.isDead()) {
            rememberLobbyRespawn(player);
            return;
        }
        com.meteus.MeteusPlugin wp = com.meteus.MeteusPlugin.getInstance();
        if (wp != null && wp.lobbyService() != null && wp.lobbyService().lobbySpawn() != null) {
            wp.lobbyService().teleportToLobby(player);
            return;
        }
        if (arena != null) returnTo(player, arena.hubSpawn());
    }

    private void returnTo(Player player, Location loc) {
        boolean wasSpectator = spectators.remove(player.getUniqueId());
        Location target = loc != null ? loc : arena.hubSpawn();
        if (!player.isOnline()) return;
        player.setVelocity(new org.bukkit.util.Vector(0, 0, 0));
        player.setFallDistance(0f);
        player.teleport(target);
        // 텔레포트 직후 새 전투가 시작됐으면 허브 상태로 덮어쓰지 않는다.
        if (player.isOnline() && !isInFight(player)) {
            applyHubState(player);
            // 관전 해제 시 다른 플레이어의 hide 엣지도 함께 풀어야 다시 보인다.
            if (wasSpectator) revealWaiter(player);
        }
    }

    /**
     * 대기 상태 적용. 플레이어가 실제로 있는 월드에 맞는 상태를 골라야 한다.
     * 예전에는 로비에서도 아레나 허브 상태(연습장 핫바/서바이벌/음식 고정)를 적용해서
     * 로비에 "킷 선택·관전" 같은 연습장 아이템이 지급됐다.
     */
    public void applyHubState(Player player) {
        if (player == null || !player.isOnline()) return;
        // 라운드 사이 사망 리스폰이 여기로 들어와도 동결·킷·격리를 허브 대기 상태로 지우면 안 된다.
        if (isInFight(player)) return;
        com.meteus.MeteusPlugin wp = com.meteus.MeteusPlugin.getInstance();
        com.meteus.lobby.LobbyService lobby = wp != null ? wp.lobbyService() : null;
        if (lobby != null && lobby.isLobbyWorld(player.getWorld())) {
            // 로비: 남은 아레나 상태(관전/투명화/동결)를 모두 풀고 로비 핫바를 지급한다.
            frozen.remove(player.getUniqueId());
            spectators.remove(player.getUniqueId());
            try {
                visibility.revealToAll(player);
            } catch (Throwable ignored) {}
            lobby.applyLobbyState(player);
            return;
        }
        frozen.remove(player.getUniqueId());
        // 관전 상태도 함께 해제한다. 남아 있으면 isSpectating() 이 true 라
        // 이후 듀얼 신청/대기 판정이 모두 거부된다.
        spectators.remove(player.getUniqueId());
        Players.reset(player);
        player.setGameMode(GameMode.SURVIVAL);
        player.setInvulnerable(false);
        player.setFlying(false);
        player.setAllowFlight(false);
        player.setCollidable(true);
        // 연습장 대기 중에는 킷 선택 핫바 없이 선택된 킷(기본 소드)을 그대로 들고 있는다.
        equipHubKit(player);
        FoodPolicy.lock(player);
        visibility.showAll(player);
        // 새로 들어온 사람이 이미 싸우는 사람들 눈에 보이지 않도록 한다 (싸우는 사람은 상대만 본다).
        revealWaiter(player);
        displays.updateKit(player, kits.get(player.getUniqueId()));
        refreshDisplays(player);
    }

    private Kit defaultKit() {
        Kit kit = registry.getKit(config.defaultKitId());
        if (kit == null && !registry.getKits().isEmpty()) {
            kit = registry.getKits().iterator().next();
        }
        return kit;
    }

    /** 허브 대기 인벤토리 = 선택한 킷(없으면 기본 킷). 호출 전에 Players.reset 이 인벤토리를 비워 둔다. */
    private void equipHubKit(Player player) {
        Kit kit = kits.get(player.getUniqueId());
        if (kit == null) {
            kit = defaultKit();
            if (kit != null) assignKit(player.getUniqueId(), kit);
        }
        if (kit == null) {
            player.getInventory().clear();
            return;
        }
        com.meteus.data.CustomKitData custom = statsOf(player).getActiveCustomKit(kit.id());
        if (custom != null) {
            custom.applyTo(player, kit);
        } else {
            kit.apply(player);
        }
    }

    /**
     * 연습장 입장. 다른 곳에서 들어오는 경우 킷을 기본 킷(소드)으로 되돌리고 바로 들고 시작한다.
     * 이미 연습장 안이면 킷은 건드리지 않는다.
     */
    public void enterPractice(Player player) {
        if (player == null || !player.isOnline()) return;
        boolean alreadyInArena = arena != null && arena.isArenaWorld(player.getWorld());
        if (!alreadyInArena && !isInFight(player)) {
            Kit def = defaultKit();
            if (def != null) assignKit(player.getUniqueId(), def);
        }
        // 개인전 연습장은 전원 중앙에 모인다. 1대1 스폰 칸은 이 원의 바깥이다.
        returnTo(player, practiceCluster());
    }

    /** 연습장 중앙 군집. 이미 서 있는 사람 수만큼 중심에서 몇 블록 안에 자리를 낸다. */
    private Location practiceCluster() {
        Location hub = arena.hubSpawn();
        int index = 0;
        try {
            if (hub.getWorld() != null) index = Math.max(0, hub.getWorld().getPlayerCount());
        } catch (Throwable ignored) {}
        return MatchSpawns.ffaCluster(hub, index);
    }

    public Location respawnLocation(Player player) {
        FightSession session = fights.get(player.getUniqueId());
        // 선승이 남아 있으면 그 라운드 스폰으로 돌아온다. 여기서 로비로 보내면
        // 월드 이동이 탈주로 잡혀 경기 전체가 몰수된다.
        if (session != null && !session.isEnded()) {
            Location round = session.roundSpawnOf(player.getUniqueId());
            if (round != null) return round.clone();
            if (arena != null) return arena.hubSpawn();
        }
        Location loc = respawnLocs.remove(player.getUniqueId());
        if (loc != null) return loc;
        Location lobby = lobbySpawn();
        if (lobby != null) return lobby;
        return arena != null ? arena.hubSpawn() : null;
    }

    public void refreshDisplays(Player player) {
        if (player == null || !player.isOnline()) return;
        PlayerStats stats = statsOf(player);
        Kit kit = kits.get(player.getUniqueId());
        FightSession session = fights.get(player.getUniqueId());
        if (session != null && !session.isPractice()) {
            Player opp = Bukkit.getPlayer(session.opponentOf(player.getUniqueId()));
            boolean rankedMatch = rankedService != null && rankedService.isRankedMatch(player.getUniqueId());
            if (rankedMatch) displays.updateRankedSidebar(player, opp, session);
            else displays.updateDuelSidebar(player, opp, session);
        } else {
            com.meteus.MeteusPlugin wp = com.meteus.MeteusPlugin.getInstance();
            // 킷 네임태그는 연습장 아레나에서만 표시한다.
            // 로비/UHC/POT 에서 이전 킷이 네임태그에 남아 있던 버그를 모든 경로에서 차단.
            boolean arenaWorld = wp != null && wp.arenaService() != null
                    && wp.arenaService().isArenaWorld(player.getWorld());
            if (arenaWorld) displays.updateKit(player, kit);
            else displays.clearKitTag(player);
            if (wp != null) {
                displays.updateAutoSidebar(player, wp);
            } else {
                displays.updateSidebar(player, kit, stats.getKills(), stats.getCurrentKillstreak());
            }
        }
    }

    /**
     * 특정 킷을 가진 모든 온라인 플레이어의 디스플레이(네임태그, HP, 사이드바)를 즉시 갱신.
     * KitAdmin에서 디스플레이에 영향을 주는 속성(showHp, displayName, color)을 변경했을 때 호출하면
     * 이미 접속 중인 플레이어의 변경 사항이 즉시 반영됨. 전투 중인 플레이어도 HP 표시가 즉시 토글됨.
     */
    public void refreshDisplaysForKit(Kit kit) {
        if (kit == null) return;
        displays.refreshKitSuffix(kit);
        for (Player player : Bukkit.getOnlinePlayers()) {
            Kit playerKit = kits.get(player.getUniqueId());
            if (playerKit == kit && player.isOnline()) {
                refreshDisplays(player);
            }
        }
    }

    public FightSession getFight(Player player) { return fights.get(player.getUniqueId()); }
    public java.util.Collection<FightSession> getActiveFights() { return activeSessions; }
    public boolean isInFight(Player player) { return fights.containsKey(player.getUniqueId()); }
    public boolean isFrozen(Player player) { return frozen.contains(player.getUniqueId()); }

    public boolean isWaitingInHub(Player player) {
        if (player == null || !player.isOnline()) return false;
        // METEUS fix: a party battle runs in an isolated cell of the same arena world. Counting its
        // players as "waiting in the hub" made the 1 s hub check pull them back to the hub ("walked
        // out of the hub"), and the battle ended at once with everyone out for leaving the arena.
        return arena.isArenaWorld(player.getWorld()) && !isInFight(player) && !isSpectating(player) && !inPartyBattle(player);
    }

    public boolean areOpponents(Player a, Player b) {
        FightSession session = fights.get(a.getUniqueId());
        return session != null && session.has(b.getUniqueId());
    }

    public ArenaService arena() { return arena; }
    public Plugin plugin() { return plugin; }

    /**
     * 첫 카운트다운만 닷지 또는 중단이다. 라운드가 시작된 뒤의 이탈은 몰수패다.
     * {@code combat-log-counts-as-loss} 는 접속 종료와 같은 규칙으로 /lobby 와 월드 이탈에도 적용한다.
     */
    public enum FightLeavePenalty { FORFEIT, DODGE, ABORT }

    public static FightLeavePenalty fightLeavePenalty(boolean combatLogIsLoss, boolean ranked, boolean fighting, int roundWins) {
        boolean pastFirstCountdown = fighting || roundWins > 0;
        if (!pastFirstCountdown) {
            return ranked ? FightLeavePenalty.DODGE : FightLeavePenalty.ABORT;
        }
        if (ranked || combatLogIsLoss) return FightLeavePenalty.FORFEIT;
        return FightLeavePenalty.ABORT;
    }

    /**
     * 전투 중인 플레이어가 아레나 월드 밖으로 나가려는 경우(명령어/월드 이동) 탈주로 처리한다.
     * 격리 셀 반납과 상대방 승리 판정이 함께 수행되어 고립된 상대/점유 셀 누수를 막는다.
     */
    public void handleFightEscape(Player player) {
        if (player == null) return;
        FightSession session = fights.get(player.getUniqueId());
        if (session == null) return;
        applyFightLeave(player, session);
    }

    private void applyFightLeave(Player player, FightSession session) {
        UUID uuid = player.getUniqueId();
        Player opponent = Bukkit.getPlayer(session.opponentOf(uuid));
        boolean ranked = rankedService != null && rankedService.isRankedMatch(uuid);
        FightLeavePenalty penalty = fightLeavePenalty(
                config.combatLogIsLoss(), ranked, session.isFighting(), session.p1Wins() + session.p2Wins());
        if (penalty == FightLeavePenalty.FORFEIT && opponent != null) {
            endFight(opponent, player);
            return;
        }
        if (penalty == FightLeavePenalty.DODGE && rankedService != null) {
            rankedService.recordDodge(uuid, session.opponentOf(uuid));
        }
        clearSession(session);
    }

    /** 랭크 매치가 실제로 시작되지 못했을 때 남은 active 상태를 정리한다(양방향 매핑일 때만). */
    public void cancelRankedState(UUID a, UUID b) {
        if (rankedService != null) rankedService.cancelActiveMatch(a, b);
    }

    private PlayerStats statsOf(Player player) {
        return data.get(player.getUniqueId());
    }
}
