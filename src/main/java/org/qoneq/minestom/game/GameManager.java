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
        // refreshVisibility is no longer needed because combatants are isolated in a private SharedInstance
    }

    public void endCombat(Player p1, Player p2) {
        if (p1 != null) combatPlayers.remove(p1.getUuid());
        if (p2 != null) combatPlayers.remove(p2.getUuid());
        // refreshVisibility is no longer needed because combatants are moved back to the waiting SharedInstance
    }

    public boolean isWaitingInFFA(Player player) {
        AbstractGameMode mode = getPlayerGame(player);
        return mode instanceof FFAMode ffa && !ffa.isInCombat(player);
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

            // Apply visibility rules to ONLY the players whose state changed (O(1) per player)
            for (UUID uuid : refreshBatch) {
                Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
                if (player != null && player.isOnline()) {
                    applyVisibilityRule(player);
                }
            }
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

            // 킷 분리 및 전투 격리는 이제 물리적인 SharedInstance 분리로 처리되어 가시성 필터링 불필요
            return true;
        });

        // 2. 내가 남을 어떻게 보는가 (ViewerRule) - 전투 인스턴스 분리로 불필요
        player.updateViewerRule(target -> true);
    }

    public void endCombatWithWinner(Player winner, Player loser) {
        endCombat(winner, loser);
    }

    public void shutdownAllGames() {
        playerGames.clear();
    }
}
