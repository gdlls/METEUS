package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.game.GameManager;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class BlockManager {
    private final DatabaseManager db;
    private final Map<UUID, Set<UUID>> blockLists = new ConcurrentHashMap<>();
    private final java.util.concurrent.ExecutorService dbExecutor;
    private GameManager gameManager;

    public BlockManager(DatabaseManager db) {
        this.db = db;
        this.dbExecutor = db.getExecutor();
    }

    public void setGameManager(GameManager gameManager) {
        this.gameManager = gameManager;
    }

    public java.util.concurrent.CompletableFuture<Void> preloadBlocks(UUID uuid) {
        return java.util.concurrent.CompletableFuture.runAsync(() -> loadPlayerData(uuid), dbExecutor);
    }

    public void loadPlayerData(UUID uuid) {
        Set<UUID> blocked = ConcurrentHashMap.newKeySet();
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT blocked_uuid FROM blocks WHERE blocker_uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            while (rs.next()) {
                blocked.add(UUID.fromString(rs.getString("blocked_uuid")));
            }
        } catch (SQLException e) {
            throw new java.util.concurrent.CompletionException(
                    new IllegalStateException("Failed to load block list for " + uuid, e));
        }
        blockLists.put(uuid, blocked);
    }

    public void unloadPlayerData(UUID uuid) {
        blockLists.remove(uuid);
    }

    public boolean block(Player blocker, Player target) {
        if (target == null) return false;
        return block(blocker, target.getUuid());
    }

    public boolean block(Player blocker, UUID targetUuid) {
        if (blocker.getUuid().equals(targetUuid)) return false;

        Set<UUID> list = blockLists.computeIfAbsent(blocker.getUuid(), k -> ConcurrentHashMap.newKeySet());
        if (list.add(targetUuid)) {
            dbExecutor.execute(() -> {
                try (Connection conn = db.getConnection();
                        PreparedStatement ps = conn.prepareStatement("INSERT OR IGNORE INTO blocks (blocker_uuid, blocked_uuid) VALUES (?, ?)")) {
                    ps.setString(1, blocker.getUuid().toString());
                    ps.setString(2, targetUuid.toString());
                    ps.executeUpdate();
                } catch (SQLException e) {
                    org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
                }
            });
            
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
            updateVisibility(blocker, target);
            return true;
        }
        return false;
    }

    public boolean unblock(Player blocker, UUID targetUuid) {
        Set<UUID> list = blockLists.get(blocker.getUuid());
        if (list != null && list.remove(targetUuid)) {
            dbExecutor.execute(() -> {
                try (Connection conn = db.getConnection();
                        PreparedStatement ps = conn.prepareStatement("DELETE FROM blocks WHERE blocker_uuid = ? AND blocked_uuid = ?")) {
                    ps.setString(1, blocker.getUuid().toString());
                    ps.setString(2, targetUuid.toString());
                    ps.executeUpdate();
                } catch (SQLException e) {
                    org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
                }
            });
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
            updateVisibility(blocker, target);
            return true;
        }
        return false;
    }

    public boolean isBlocked(UUID blocker, UUID target) {
        Set<UUID> list = blockLists.get(blocker);
        return list != null && list.contains(target);
    }

    public boolean isBlockedMutual(UUID p1, UUID p2) {
        return isBlocked(p1, p2) || isBlocked(p2, p1);
    }

    public Set<UUID> getBlockedUuids(UUID blocker) {
        return blockLists.getOrDefault(blocker, Collections.emptySet());
    }

    private void updateVisibility(Player p1, Player p2) {
        if (gameManager != null) {
            gameManager.refreshVisibility(p1);
            if (p2 != null) gameManager.refreshVisibility(p2);
        }
    }
}
