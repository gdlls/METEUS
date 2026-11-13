package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Friends, friend requests and blocks (the proxy owns these). */
public final class SocialRepository {
    public enum RequestResult { SENT, ALREADY_FRIENDS, ALREADY_SENT, ACCEPTED_THEIRS, BLOCKED }

    public record Friend(UUID uuid, String name) {}

    private final Database db;

    public SocialRepository(Database db) {
        this.db = db;
    }

    /**
     * PostgreSQL orders uuids as unsigned bytes; {@link UUID#compareTo} compares signed longs, so the
     * (a < b) friend key must use the database order.
     */
    static int compareAsDatabase(UUID x, UUID y) {
        int high = Long.compareUnsigned(x.getMostSignificantBits(), y.getMostSignificantBits());
        return high != 0 ? high : Long.compareUnsigned(x.getLeastSignificantBits(), y.getLeastSignificantBits());
    }

    private static UUID low(UUID a, UUID b) {
        return compareAsDatabase(a, b) < 0 ? a : b;
    }

    private static UUID high(UUID a, UUID b) {
        return compareAsDatabase(a, b) < 0 ? b : a;
    }

    /**
     * Sends a request from {@code from} to {@code to}. If {@code to} had already asked {@code from},
     * the two become friends instead.
     */
    public CompletableFuture<RequestResult> request(UUID from, UUID to) {
        return db.transaction(c -> {
            if (exists(c, "SELECT 1 FROM block WHERE (blocker = ? AND blocked = ?) OR (blocker = ? AND blocked = ?)", to, from, from, to)) {
                return RequestResult.BLOCKED;
            }
            if (exists(c, "SELECT 1 FROM friend WHERE a = ? AND b = ?", low(from, to), high(from, to))) return RequestResult.ALREADY_FRIENDS;
            if (exists(c, "SELECT 1 FROM friend_request WHERE from_uuid = ? AND to_uuid = ?", to, from)) {
                makeFriends(c, from, to);
                return RequestResult.ACCEPTED_THEIRS;
            }
            try (PreparedStatement ps = c.prepareStatement("INSERT INTO friend_request (from_uuid, to_uuid) VALUES (?, ?) ON CONFLICT DO NOTHING")) {
                ps.setObject(1, from);
                ps.setObject(2, to);
                return ps.executeUpdate() == 1 ? RequestResult.SENT : RequestResult.ALREADY_SENT;
            }
        });
    }

    /** Accepts {@code requester}'s request; false when there was none. */
    public CompletableFuture<Boolean> accept(UUID me, UUID requester) {
        return db.transaction(c -> {
            if (!exists(c, "SELECT 1 FROM friend_request WHERE from_uuid = ? AND to_uuid = ?", requester, me)) return false;
            makeFriends(c, me, requester);
            return true;
        });
    }

    public CompletableFuture<Boolean> deny(UUID me, UUID requester) {
        return db.query(c -> update(c, "DELETE FROM friend_request WHERE from_uuid = ? AND to_uuid = ?", requester, me) > 0);
    }

    public CompletableFuture<Boolean> remove(UUID me, UUID friend) {
        return db.query(c -> update(c, "DELETE FROM friend WHERE a = ? AND b = ?", low(me, friend), high(me, friend)) > 0);
    }

    public CompletableFuture<List<Friend>> friends(UUID me) {
        return db.query(c -> names(c, """
                SELECT p.uuid, p.name FROM friend f JOIN player p ON p.uuid = CASE WHEN f.a = ? THEN f.b ELSE f.a END
                WHERE f.a = ? OR f.b = ? ORDER BY p.name_lower""", me, me, me));
    }

    public CompletableFuture<List<Friend>> incomingRequests(UUID me) {
        return db.query(c -> names(c, """
                SELECT p.uuid, p.name FROM friend_request r JOIN player p ON p.uuid = r.from_uuid
                WHERE r.to_uuid = ? ORDER BY r.created_at""", me));
    }

    public CompletableFuture<Boolean> areFriends(UUID a, UUID b) {
        return db.query(c -> exists(c, "SELECT 1 FROM friend WHERE a = ? AND b = ?", low(a, b), high(a, b)));
    }

    public CompletableFuture<Boolean> block(UUID me, UUID target) {
        return db.transaction(c -> {
            update(c, "DELETE FROM friend WHERE a = ? AND b = ?", low(me, target), high(me, target));
            update(c, "DELETE FROM friend_request WHERE (from_uuid = ? AND to_uuid = ?) OR (from_uuid = ? AND to_uuid = ?)", me, target, target, me);
            return update(c, "INSERT INTO block (blocker, blocked) VALUES (?, ?) ON CONFLICT DO NOTHING", me, target) > 0;
        });
    }

    public CompletableFuture<Boolean> unblock(UUID me, UUID target) {
        return db.query(c -> update(c, "DELETE FROM block WHERE blocker = ? AND blocked = ?", me, target) > 0);
    }

    /** True when either player blocked the other. */
    public CompletableFuture<Boolean> blockedEitherWay(UUID a, UUID b) {
        return db.query(c -> exists(c, "SELECT 1 FROM block WHERE (blocker = ? AND blocked = ?) OR (blocker = ? AND blocked = ?)", a, b, b, a));
    }

    /** Everyone {@code me} has blocked (servers hide their chat from {@code me}). */
    public CompletableFuture<java.util.Set<UUID>> blockedIds(UUID me) {
        return db.query(c -> {
            java.util.Set<UUID> ids = new java.util.HashSet<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT blocked FROM block WHERE blocker = ?")) {
                ps.setObject(1, me);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) ids.add(rs.getObject(1, UUID.class));
                }
            }
            return java.util.Set.copyOf(ids);
        });
    }

    public CompletableFuture<List<Friend>> blocked(UUID me) {
        return db.query(c -> names(c, "SELECT p.uuid, p.name FROM block b JOIN player p ON p.uuid = b.blocked WHERE b.blocker = ? ORDER BY p.name_lower", me));
    }

    private static void makeFriends(Connection c, UUID x, UUID y) throws SQLException {
        update(c, "DELETE FROM friend_request WHERE (from_uuid = ? AND to_uuid = ?) OR (from_uuid = ? AND to_uuid = ?)", x, y, y, x);
        update(c, "INSERT INTO friend (a, b) VALUES (?, ?) ON CONFLICT DO NOTHING", low(x, y), high(x, y));
    }

    private static boolean exists(Connection c, String sql, Object... args) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next();
            }
        }
    }

    private static int update(Connection c, String sql, Object... args) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            return ps.executeUpdate();
        }
    }

    /** A player on one of the friend menu's tabs: since when, and the skin from their last login (heads). */
    public record Relation(UUID uuid, String name, java.time.Instant at, String skinValue, String skinSignature) {}

    /** Everything the friend menu shows, in one transaction. */
    public record Relations(List<Relation> friends, List<Relation> incoming, List<Relation> outgoing, List<Relation> blocked) {}

    public CompletableFuture<Relations> relations(UUID me) {
        return db.query(c -> new Relations(
            relations(c, """
                SELECT p.uuid, p.name, f.since, p.skin_value, p.skin_signature FROM friend f
                JOIN player p ON p.uuid = CASE WHEN f.a = ? THEN f.b ELSE f.a END
                WHERE f.a = ? OR f.b = ? ORDER BY p.name_lower""", me, me, me),
            relations(c, """
                SELECT p.uuid, p.name, r.created_at, p.skin_value, p.skin_signature FROM friend_request r
                JOIN player p ON p.uuid = r.from_uuid WHERE r.to_uuid = ? ORDER BY r.created_at DESC""", me),
            relations(c, """
                SELECT p.uuid, p.name, r.created_at, p.skin_value, p.skin_signature FROM friend_request r
                JOIN player p ON p.uuid = r.to_uuid WHERE r.from_uuid = ? ORDER BY r.created_at DESC""", me),
            relations(c, """
                SELECT p.uuid, p.name, b.created_at, p.skin_value, p.skin_signature FROM block b
                JOIN player p ON p.uuid = b.blocked WHERE b.blocker = ? ORDER BY p.name_lower""", me)));
    }

    private static List<Relation> relations(Connection c, String sql, Object... args) throws SQLException {
        List<Relation> list = new ArrayList<>();
        try (PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    java.sql.Timestamp at = rs.getTimestamp(3);
                    list.add(new Relation(rs.getObject(1, UUID.class), rs.getString(2), at == null ? null : at.toInstant(),
                        rs.getString(4), rs.getString(5)));
                }
            }
        }
        return list;
    }

    private static List<Friend> names(Connection c, String sql, Object... args) throws SQLException {
        List<Friend> list = new ArrayList<>();
        try (PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) list.add(new Friend(rs.getObject(1, UUID.class), rs.getString(2)));
            }
        }
        return list;
    }
}
