package com.meteus.platform;

import com.meteus.data.Database;
import com.meteus.social.FriendService;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Timestamp;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.BiConsumer;
import java.util.logging.Logger;

/**
 * METEUS: the friend service's storage on the network. Friends, requests and blocks live in the
 * shared tables {@code friend}, {@code friend_request} and {@code block} (the proxy's /friend and
 * every server use the same rows); names come from {@code player}. Each write announces the change
 * so the proxy and the other servers re-read both players.
 */
public final class NetworkFriends {
    private NetworkFriends() {
    }

    private static final String MS = "(EXTRACT(EPOCH FROM %s) * 1000)::bigint";

    /** The relations of one player (the plugin's load, on a database thread). */
    public static FriendService.Snapshot load(Database db, UUID me, long expireBefore,
                                              BiConsumer<UUID, UUID> deleteRequest) throws SQLException {
        Map<UUID, FriendService.Friend> friends = new ConcurrentHashMap<>();
        Map<UUID, FriendService.Request> incoming = new ConcurrentHashMap<>();
        Map<UUID, FriendService.Request> outgoing = new ConcurrentHashMap<>();
        Map<UUID, FriendService.Friend> blocks = null;
        java.util.List<UUID> expiredIn = new java.util.ArrayList<>();
        java.util.List<UUID> expiredOut = new java.util.ArrayList<>();
        try (Connection c = db.getConnection()) {
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT p.uuid, p.name, " + MS.formatted("f.since") + " FROM friend f"
                    + " JOIN player p ON p.uuid = CASE WHEN f.a = ? THEN f.b ELSE f.a END WHERE f.a = ? OR f.b = ?")) {
                ps.setObject(1, me);
                ps.setObject(2, me);
                ps.setObject(3, me);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) {
                        UUID other = rs.getObject(1, UUID.class);
                        friends.put(other, new FriendService.Friend(other, name(rs.getString(2)), rs.getLong(3)));
                    }
                }
            }
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT r.from_uuid, r.to_uuid, p.name, " + MS.formatted("r.created_at") + " FROM friend_request r"
                    + " JOIN player p ON p.uuid = CASE WHEN r.to_uuid = ? THEN r.from_uuid ELSE r.to_uuid END"
                    + " WHERE r.to_uuid = ? OR r.from_uuid = ?")) {
                ps.setObject(1, me);
                ps.setObject(2, me);
                ps.setObject(3, me);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) {
                        UUID from = rs.getObject(1, UUID.class);
                        UUID to = rs.getObject(2, UUID.class);
                        long ts = rs.getLong(4);
                        boolean in = to.equals(me);
                        UUID other = in ? from : to;
                        if (ts < expireBefore) {
                            (in ? expiredIn : expiredOut).add(other);
                            continue;
                        }
                        FriendService.Request request = new FriendService.Request(other, name(rs.getString(3)), ts);
                        (in ? incoming : outgoing).put(other, request);
                    }
                }
            }
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT b.blocked, p.name, " + MS.formatted("b.created_at") + " FROM block b"
                    + " JOIN player p ON p.uuid = b.blocked WHERE b.blocker = ?")) {
                ps.setObject(1, me);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) {
                        if (blocks == null) blocks = new ConcurrentHashMap<>();
                        UUID blocked = rs.getObject(1, UUID.class);
                        blocks.put(blocked, new FriendService.Friend(blocked, name(rs.getString(2)), rs.getLong(3)));
                    }
                }
            }
        }
        for (UUID from : expiredIn) deleteRequest.accept(from, me);
        for (UUID to : expiredOut) deleteRequest.accept(me, to);
        return new FriendService.Snapshot(friends, incoming, outgoing, blocks);
    }

    private static String name(String name) {
        return name == null ? "알 수 없음" : name;
    }

    /** True when {@code owner} blocked {@code target} (or, with {@code eitherWay}, the other way round too). */
    public static boolean blocked(Database db, UUID owner, UUID target, boolean eitherWay) {
        String sql = eitherWay
                ? "SELECT 1 FROM block WHERE (blocker = ? AND blocked = ?) OR (blocker = ? AND blocked = ?) LIMIT 1"
                : "SELECT 1 FROM block WHERE blocker = ? AND blocked = ? LIMIT 1";
        try (Connection c = db.getConnection(); PreparedStatement ps = c.prepareStatement(sql)) {
            ps.setObject(1, owner);
            ps.setObject(2, target);
            if (eitherWay) {
                ps.setObject(3, target);
                ps.setObject(4, owner);
            }
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next();
            }
        } catch (SQLException e) {
            return false;
        }
    }

    // ---- writes (on the plugin's database writer thread) -----------------------------------------

    /** The shared table keeps a pair once, the lower id first in PostgreSQL's uuid order (byte order). */
    private static boolean lowerFirst(UUID a, UUID b) {
        return a.toString().compareTo(b.toString()) < 0;
    }

    public static void insertFriend(Database db, UUID a, UUID b, long since) {
        UUID lo = lowerFirst(a, b) ? a : b;
        UUID hi = lo == a ? b : a;
        write(db, "INSERT INTO friend (a, b, since) VALUES (?, ?, ?) ON CONFLICT DO NOTHING", "friend", a, b,
                lo, hi, new Timestamp(since));
        // A friendship replaces the requests between the two.
        write(db, "DELETE FROM friend_request WHERE (from_uuid = ? AND to_uuid = ?) OR (from_uuid = ? AND to_uuid = ?)",
                "friend", a, b, a, b, b, a);
    }

    public static void deleteFriend(Database db, UUID a, UUID b) {
        UUID lo = lowerFirst(a, b) ? a : b;
        UUID hi = lo == a ? b : a;
        write(db, "DELETE FROM friend WHERE a = ? AND b = ?", "friend", a, b, lo, hi);
    }

    public static void insertRequest(Database db, UUID from, UUID to, long ts) {
        write(db, "INSERT INTO friend_request (from_uuid, to_uuid, created_at) VALUES (?, ?, ?)"
                + " ON CONFLICT (from_uuid, to_uuid) DO UPDATE SET created_at = excluded.created_at", "friend", from, to,
                from, to, new Timestamp(ts));
    }

    public static void deleteRequest(Database db, UUID from, UUID to) {
        write(db, "DELETE FROM friend_request WHERE from_uuid = ? AND to_uuid = ?", "friend", from, to, from, to);
    }

    public static void insertBlock(Database db, UUID owner, UUID target, long ts) {
        write(db, "INSERT INTO block (blocker, blocked, created_at) VALUES (?, ?, ?) ON CONFLICT DO NOTHING", "block",
                owner, target, owner, target, new Timestamp(ts));
    }

    public static void deleteBlock(Database db, UUID owner, UUID target) {
        write(db, "DELETE FROM block WHERE blocker = ? AND blocked = ?", "block", owner, target, owner, target);
    }

    private static void write(Database db, String sql, String kind, UUID a, UUID b, Object... args) {
        try (Connection c = db.getConnection(); PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            if (ps.executeUpdate() > 0) Network.invalidate(kind, a, b);
        } catch (SQLException e) {
            Logger log = com.meteus.MeteusPlugin.getInstance().getLogger();
            log.warning("[Friend] 네트워크 친구 데이터 저장 실패: " + e.getMessage());
        }
    }
}
