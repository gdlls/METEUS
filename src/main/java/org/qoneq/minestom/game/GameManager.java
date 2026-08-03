package org.qoneq.minestom.game;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.NameTagManager;
import org.qoneq.minestom.manager.StealthManager;
import org.qoneq.minestom.manager.BlockManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;

public class GameManager {
    private final PlayerDataManager dataManager;
    private final org.qoneq.minestom.manager.WorldManager worldManager;
    private final org.qoneq.minestom.manager.KitCustomizationManager kitCustomizationManager;
    private final NameTagManager nameTagManager;
    private final org.qoneq.minestom.manager.DuelManager duelManager;
    private final Map<UUID, AbstractGameMode> playerGames = new ConcurrentHashMap<>();
    private final Map<UUID, UUID> combatPlayers = new ConcurrentHashMap<>();
    private final Set<UUID> pendingVisibilityRefreshes = ConcurrentHashMap.newKeySet();
    private final AtomicBoolean visibilityRefreshScheduled = new AtomicBoolean(false);
    
    // Instance-based visibility refresh: only update visibility within each instance
    private final Map<Instance, Set<UUID>> instanceRefreshes = new ConcurrentHashMap<>();

    private StealthManager stealthManager;
    private BlockManager blockManager;
    private final FFAMode ffaMode;

    public GameManager(PlayerDataManager dataManager, org.qoneq.minestom.manager.WorldManager worldManager,
            org.qoneq.minestom.manager.KitCustomizationManager kitCustomizationManager, NameTagManager nameTagManager,
            org.qoneq.minestom.manager.DuelManager duelManager) {
        this.dataManager = dataManager;
        this.worldManager = worldManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.nameTagManager = nameTagManager;
        this.duelManager = duelManager;
        this.ffaMode = new FFAMode(dataManager, worldManager, kitCustomizationManager, nameTagManager, duelManager);
    }

    public org.qoneq.minestom.manager.WorldManager getWorldManager() {
        return worldManager;
    }

    public void setStealthManager(StealthManager stealthManager) {
        this.stealthManager = stealthManager;
    }

    public void setBlockManager(BlockManager blockManager) {
        this.blockManager = blockManager;
    }

    public AbstractGameMode getGameMode(String name) {
        if (name.equalsIgnoreCase("ffa")) {
            return ffaMode;
        }
        return null;
    }

    public AbstractGameMode getPlayerGame(Player player) {
        return playerGames.get(player.getUuid());
    }

    public org.qoneq.minestom.manager.DuelManager getDuelManager() {
        return duelManager;
    }

    public void setPlayerGame(Player player, AbstractGameMode mode) {
        if (mode == null) {
            playerGames.remove(player.getUuid());
        } else {
            playerGames.put(player.getUuid(), mode);
        }
        nameTagManager.updateNameTag(player);
        refreshVisibility(player);
    }

    public boolean isInGame(Player player) {
        return playerGames.containsKey(player.getUuid());
    }

    public void leaveGame(Player player) {
        AbstractGameMode mode = getPlayerGame(player);
        if (mode != null) {
            mode.leaveGame(player);
        }
        playerGames.remove(player.getUuid());
        nameTagManager.updateNameTag(player);
        refreshVisibility(player);
    }

    // === Combat Tracking ===

    public boolean isInCombat(Player player) {
        return combatPlayers.containsKey(player.getUuid());
    }

    public Player getCombatOpponent(Player player) {
        UUID opponentId = combatPlayers.get(player.getUuid());
        return opponentId != null ? MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(opponentId) : null;
    }

    public void startCombat(Player attacker, Player victim) {
        combatPlayers.put(attacker.getUuid(), victim.getUuid());
        combatPlayers.put(victim.getUuid(), attacker.getUuid());
        refreshVisibility(attacker);
        refreshVisibility(victim);
    }

    public void endCombat(Player p1, Player p2) {
        if (p1 != null) {
            combatPlayers.remove(p1.getUuid());
            refreshVisibility(p1);
        }
        if (p2 != null) {
            combatPlayers.remove(p2.getUuid());
            refreshVisibility(p2);
        }
    }

    public boolean isWaitingInFFA(Player player) {
        AbstractGameMode mode = getPlayerGame(player);
        return mode instanceof FFAMode ffa && !ffa.isInCombat(player);
    }

    /**
     * 코스메틱 trail 가시성 정책.
     *
     * 이전 로직은 CosmeticListener 안에서 인스턴스/매치 상태를 직접 보지 않고
     * "한 블록 이내면 skip" 으로 처리해서, 같은 블록 내 걸음에서는 trail이
     * 안 보이는 모순적인 UX가 됐었음. 이 메서드는 GameManager의 일관된 컨텍스트
     * (로비 / FFA 대기 / FFA 전투 / 듀얼 / 파티배틀) 를 trail 정책으로 매핑.
     *
     * 기본값: lobby / duel / party battle / FFA combat 모두 표시.
     * FFA 대기실에서 (queue 돌고 있을 때)만 비활성.
     */
    public boolean shouldShowTrail(Player player) {
        if (player == null) return false;
        // FFA 대기실 (queue 도는 중, 전투는 아닌 상태) — 다른 사람 시야에서 시각 노이즈.
        if (isWaitingInFFA(player)) return false;
        // 카운트다운 중도 끄기
        if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(player.getUuid())) return false;
        return true;
    }

    /**
     * 중앙 집중식 플레이어 가시성 갱신 (old pvpcore 방식 기반)
     * Instance-based optimization: only update visibility within player's instance
     */
    public void refreshVisibility(Player player) {
        if (player == null || !player.isOnline()) {
            return;
        }

        pendingVisibilityRefreshes.add(player.getUuid());
        
        // Track which instance needs refresh for optimization
        Instance playerInstance = player.getInstance();
        if (playerInstance != null) {
            instanceRefreshes.computeIfAbsent(playerInstance, k -> ConcurrentHashMap.newKeySet()).add(player.getUuid());
        }
        
        scheduleVisibilityRefresh();
    }

    private void scheduleVisibilityRefresh() {
        if (!visibilityRefreshScheduled.compareAndSet(false, true)) {
            return;
        }

        // Visibility changes often come in bursts during combat and kit swaps.
        // Coalescing them into a single tick prevents repeated full online-player passes.
        MinecraftServer.getSchedulerManager().buildTask(this::processPendingVisibilityRefreshes)
                .delay(net.minestom.server.timer.TaskSchedule.tick(1))
                .schedule();
    }

    private void processPendingVisibilityRefreshes() {
        try {
            if (pendingVisibilityRefreshes.isEmpty()) {
                return;
            }

            Set<UUID> refreshBatch = Set.copyOf(pendingVisibilityRefreshes);
            pendingVisibilityRefreshes.removeAll(refreshBatch);

            MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                for (UUID uuid : refreshBatch) {
                    Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
                    if (player != null && player.isOnline()) {
                        applyVisibilityRule(player);
                    }
                }
            });
        } finally {
            visibilityRefreshScheduled.set(false);
            if (!pendingVisibilityRefreshes.isEmpty()) {
                scheduleVisibilityRefresh();
            }
            // Clear instance tracking
            instanceRefreshes.clear();
        }
    }

    private void applyVisibilityRule(Player player) {
        // [Optimization] Cache states outside the predicate
        final boolean isStealthed = stealthManager != null && stealthManager.isStealthed(player);
        final UUID playerUuid = player.getUuid();
        
        // 1. 내가 남에게 어떻게 보이는가 (ViewableRule)
        player.updateViewableRule(viewer -> {
            if (!(viewer instanceof Player other)) return true;

            // 은신 체크 (캐싱된 상태 사용 O(1))
            if (isStealthed) return false;

            // 차단 시스템: 상호간에 보이지 않음
            if (blockManager != null) {
                UUID otherUuid = other.getUuid();
                if (blockManager.isBlocked(playerUuid, otherUuid) || 
                    blockManager.isBlocked(otherUuid, playerUuid)) {
                    return false;
                }
            }

            return true;
        });

        // 2. 내가 남을 어떻게 보는가 (ViewerRule)
        AbstractGameMode myMode = getPlayerGame(player);
        final boolean inFfaCombat = (myMode instanceof FFAMode ffa) && ffa.isInCombat(player);
        final Player opponent = inFfaCombat ? getCombatOpponent(player) : null;

        player.updateViewerRule(target -> {
            if (!(target instanceof Player other)) return true;
            if (inFfaCombat) {
                // 내가 전투 중이면, 오직 내 상대방만 보임 (완벽한 격리 체감 유지)
                return opponent != null && opponent.equals(other);
            }
            // 내가 비전투(대기/관전) 중이면, 전투 중인 사람들을 포함해 모두 보임
            return true;
        });
    }

    public void endCombatWithWinner(Player winner, Player loser) {
        endCombat(winner, loser);
    }

    public void shutdownAllGames() {
        playerGames.clear();
    }
}
