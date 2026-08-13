package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickEvent;
import net.kyori.adventure.text.event.HoverEvent;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class FriendManager {
    private final DatabaseManager databaseManager;
    private final PlayerDataManager playerDataManager;
    private final Map<UUID, Set<UUID>> friendCache = new ConcurrentHashMap<>();
    private final Map<UUID, Set<UUID>> incomingRequests = new ConcurrentHashMap<>();
    private final Map<UUID, Set<UUID>> sentRequests = new ConcurrentHashMap<>();
    private final BlockManager blockManager;
    private final java.util.concurrent.ExecutorService dbExecutor;

    public FriendManager(DatabaseManager databaseManager, PlayerDataManager playerDataManager,
            BlockManager blockManager) {
        this.databaseManager = databaseManager;
        this.playerDataManager = playerDataManager;
        this.blockManager = blockManager;
        this.dbExecutor = databaseManager.getExecutor();
    }

    public java.util.concurrent.CompletableFuture<Void> preloadFriends(UUID uuid) {
        return java.util.concurrent.CompletableFuture.runAsync(() -> loadPlayerData(uuid), dbExecutor);
    }

    public void loadPlayerData(UUID uuid) {
        Set<UUID> friends = ConcurrentHashMap.newKeySet();
        Set<UUID> pending = ConcurrentHashMap.newKeySet();
        Set<UUID> sent = ConcurrentHashMap.newKeySet();

        String sql = "SELECT friend_uuid, status FROM friends WHERE player_uuid = ?";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(sql)) {
            ps.setString(1, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    UUID friendUuid = UUID.fromString(rs.getString("friend_uuid"));
                    String status = rs.getString("status");
                    if ("FRIEND".equals(status)) {
                        friends.add(friendUuid);
                    } else if ("PENDING".equals(status)) {
                        sent.add(friendUuid);
                    }
                }
            }
        } catch (Exception e) {
            throw new java.util.concurrent.CompletionException(
                    new IllegalStateException("Failed to load friends for " + uuid, e));
        }

        String incomingSql = "SELECT player_uuid FROM friends WHERE friend_uuid = ? AND status = 'PENDING'";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(incomingSql)) {
            ps.setString(1, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    pending.add(UUID.fromString(rs.getString("player_uuid")));
                }
            }
        } catch (Exception e) {
            throw new java.util.concurrent.CompletionException(
                    new IllegalStateException("Failed to load incoming friend requests for " + uuid, e));
        }

        friendCache.put(uuid, friends);
        incomingRequests.put(uuid, pending);
        sentRequests.put(uuid, sent);
    }

    public void unloadPlayerData(UUID uuid) {
        friendCache.remove(uuid);
        incomingRequests.remove(uuid);
        sentRequests.remove(uuid);
    }

    public boolean areFriends(UUID uuid1, UUID uuid2) {
        Set<UUID> friends = friendCache.get(uuid1);
        return friends != null && friends.contains(uuid2);
    }

    public Set<UUID> getFriends(UUID uuid) {
        return friendCache.getOrDefault(uuid, Collections.emptySet());
    }

    public Set<UUID> getIncomingRequests(UUID uuid) {
        return incomingRequests.getOrDefault(uuid, Collections.emptySet());
    }

    public Set<UUID> getSentRequests(UUID uuid) {
        return sentRequests.getOrDefault(uuid, Collections.emptySet());
    }

    public void sendRequest(net.minestom.server.entity.Player sender, net.minestom.server.entity.Player target) {
        UUID senderUuid = sender.getUuid();
        UUID targetUuid = target.getUuid();

        if (areFriends(senderUuid, targetUuid)) {
            sender.sendMessage(Component.text("이미 친구 상태입니다.", NamedTextColor.RED));
            return;
        }

        if (sentRequests.getOrDefault(senderUuid, Collections.emptySet()).contains(targetUuid)) {
            sender.sendMessage(Component.text("이미 친구 요청을 보냈습니다.", NamedTextColor.RED));
            return;
        }

        // 랭크별 친구 제한 확인 (닉네임 사용 중에는 선택 랭크 기준)
        PlayerStats stats = playerDataManager.getStats(senderUuid);
        Rank rank = NickManager.getEffectiveRank(senderUuid, stats.getRank());
        if (getFriends(senderUuid).size() >= rank.getMaxFriends()) {
            sender.sendMessage(
                    Component.text("친구 목록이 가득 찼습니다! (최대: " + rank.getMaxFriends() + ")", NamedTextColor.RED));
            return;
        }

        // 상대방이 이미 나에게 요청을 보낸 경우 즉시 수락
        if (incomingRequests.getOrDefault(senderUuid, Collections.emptySet()).contains(targetUuid)) {
            acceptRequest(sender, targetUuid);
            return;
        }

        databaseManager.getExecutor().execute(() -> {
            String sql = "INSERT OR IGNORE INTO friends (player_uuid, friend_uuid, status) VALUES (?, ?, 'PENDING')";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, senderUuid.toString());
                ps.setString(2, targetUuid.toString());
                ps.executeUpdate();

                sentRequests.computeIfAbsent(senderUuid, k -> ConcurrentHashMap.newKeySet()).add(targetUuid);
                incomingRequests.computeIfAbsent(targetUuid, k -> ConcurrentHashMap.newKeySet()).add(senderUuid);

                sender.sendMessage(Component.text(target.getUsername() + " 님에게 친구 요청을 보냈습니다.", NamedTextColor.GREEN));

                // 상대방에게 알림 발송
                target.sendMessage(Component.text(""));
                target.sendMessage(Component.text("[친구 요청]", NamedTextColor.AQUA));
                target.sendMessage(Component.text(sender.getUsername() + " 님이 친구 요청을 보냈습니다.", NamedTextColor.WHITE));

                Component acceptBtn = Component.text("[수락] ", NamedTextColor.GREEN)
                        .clickEvent(ClickEvent.runCommand("/friend accept " + sender.getUsername()))
                        .hoverEvent(HoverEvent.showText(Component.text("클릭하여 수락")));

                Component denyBtn = Component.text("[거절]", NamedTextColor.RED)
                        .clickEvent(ClickEvent.runCommand("/friend deny " + sender.getUsername()))
                        .hoverEvent(HoverEvent.showText(Component.text("클릭하여 거절")));

                target.sendMessage(acceptBtn.append(denyBtn));
                target.sendMessage(Component.text(""));
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void acceptRequest(net.minestom.server.entity.Player accepter, UUID requesterUuid) {
        UUID accepterUuid = accepter.getUuid();

        PlayerStats accepterStats = playerDataManager.getStats(accepterUuid);
        if (getFriends(accepterUuid).size() >= NickManager.getEffectiveRank(
                accepterUuid, accepterStats.getRank()).getMaxFriends()) {
            accepter.sendMessage(Component.text("친구 목록이 가득 찼습니다!", NamedTextColor.RED));
            return;
        }

        PlayerStats requesterStats = playerDataManager.getStats(requesterUuid);
        if (requesterStats != null && getFriends(requesterUuid).size() >= NickManager.getEffectiveRank(
                requesterUuid, requesterStats.getRank()).getMaxFriends()) {
            accepter.sendMessage(Component.text("상대방의 친구 목록이 가득 찼습니다!", NamedTextColor.RED));
            return;
        }

        Player requester = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(requesterUuid);
        
        databaseManager.getExecutor().execute(() -> {
            String sql1 = "UPDATE friends SET status = 'FRIEND' WHERE player_uuid = ? AND friend_uuid = ?";
            String sql2 = "INSERT OR REPLACE INTO friends (player_uuid, friend_uuid, status) VALUES (?, ?, 'FRIEND')";

            try (Connection conn = databaseManager.getConnection()) {
                conn.setAutoCommit(false);
                try (PreparedStatement ps1 = conn.prepareStatement(sql1);
                        PreparedStatement ps2 = conn.prepareStatement(sql2)) {

                    ps1.setString(1, requesterUuid.toString());
                    ps1.setString(2, accepterUuid.toString());
                    ps1.executeUpdate();

                    ps2.setString(1, accepterUuid.toString());
                    ps2.setString(2, requesterUuid.toString());
                    ps2.executeUpdate();

                    conn.commit();

                    friendCache.computeIfAbsent(accepterUuid, k -> ConcurrentHashMap.newKeySet()).add(requesterUuid);
                    friendCache.computeIfAbsent(requesterUuid, k -> ConcurrentHashMap.newKeySet()).add(accepterUuid);

                    incomingRequests.getOrDefault(accepterUuid, Collections.emptySet()).remove(requesterUuid);
                    sentRequests.getOrDefault(requesterUuid, Collections.emptySet()).remove(accepterUuid);

                    accepter.sendMessage(Component.text("친구 요청을 수락했습니다.", NamedTextColor.GREEN));
                    if (requester != null) {
                        requester.sendMessage(
                                Component.text(accepter.getUsername() + " 님과 친구가 되었습니다!", NamedTextColor.GREEN));
                    }
                } catch (Exception e) {
                    conn.rollback();
                    throw e;
                }
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void removeFriend(UUID player, UUID friend) {
        databaseManager.getExecutor().execute(() -> {
            String sql = "DELETE FROM friends WHERE (player_uuid = ? AND friend_uuid = ?) OR (player_uuid = ? AND friend_uuid = ?)";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, player.toString());
                ps.setString(2, friend.toString());
                ps.setString(3, friend.toString());
                ps.setString(4, player.toString());
                ps.executeUpdate();

                Set<UUID> f1 = friendCache.get(player);
                if (f1 != null) f1.remove(friend);
                Set<UUID> f2 = friendCache.get(friend);
                if (f2 != null) f2.remove(player);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void denyRequest(net.minestom.server.entity.Player denier, UUID requesterUuid) {
        UUID denierUuid = denier.getUuid();
        databaseManager.getExecutor().execute(() -> {
            String sql = "DELETE FROM friends WHERE player_uuid = ? AND friend_uuid = ? AND status = 'PENDING'";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, requesterUuid.toString());
                ps.setString(2, denierUuid.toString());
                ps.executeUpdate();

                incomingRequests.getOrDefault(denierUuid, Collections.emptySet()).remove(requesterUuid);
                sentRequests.getOrDefault(requesterUuid, Collections.emptySet()).remove(denierUuid);

                denier.sendMessage(Component.text("친구 요청을 거절했습니다.", NamedTextColor.YELLOW));
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public BlockManager getBlockManager() {
        return blockManager;
    }
}
