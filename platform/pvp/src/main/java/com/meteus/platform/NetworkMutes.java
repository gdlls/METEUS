package com.meteus.platform;

import com.meteus.data.Database;
import com.meteus.staff.MuteEntry;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Timestamp;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

/**
 * METEUS: chat mutes are the network's punishments ({@code punishment}, kind {@code mute}), so a mute
 * from /staff mute on the PvP server and one from the proxy's /mute are the same mute on every server.
 */
public final class NetworkMutes {
    private NetworkMutes() {
    }

    private static final String ACTIVE = "SELECT m.uuid, p.name, m.expires_at, m.reason, s.name AS staff, m.issued_at FROM punishment m"
        + " LEFT JOIN player p ON p.uuid = m.uuid LEFT JOIN player s ON s.uuid = m.issued_by"
        + " WHERE m.kind = 'mute' AND m.uuid IS NOT NULL AND m.revoked_at IS NULL AND (m.expires_at IS NULL OR m.expires_at > now())";

    public static Map<UUID, MuteEntry> all(Database db) throws SQLException {
        Map<UUID, MuteEntry> out = new HashMap<>();
        try (Connection c = db.getConnection(); PreparedStatement ps = c.prepareStatement(ACTIVE); ResultSet rs = ps.executeQuery()) {
            while (rs.next()) put(out, rs);
        }
        return out;
    }

    /** The player's active mute, or null. */
    public static MuteEntry of(Database db, UUID uuid) throws SQLException {
        Map<UUID, MuteEntry> out = new HashMap<>();
        try (Connection c = db.getConnection(); PreparedStatement ps = c.prepareStatement(ACTIVE + " AND m.uuid = ?")) {
            ps.setObject(1, uuid);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) put(out, rs);
            }
        }
        return out.get(uuid);
    }

    /** Keeps the mute that lasts longest when a player has several. */
    private static void put(Map<UUID, MuteEntry> out, ResultSet rs) throws SQLException {
        UUID uuid = rs.getObject(1, UUID.class);
        Timestamp expires = rs.getTimestamp(3);
        long until = expires == null ? Long.MAX_VALUE : expires.getTime();
        String staff = rs.getString(5);
        MuteEntry entry = new MuteEntry(uuid, rs.getString(2), until, rs.getString(4), staff == null ? "콘솔" : staff,
            rs.getTimestamp(6).getTime());
        out.merge(uuid, entry, (a, b) -> a.until() >= b.until() ? a : b);
    }

    /** Replaces the player's mute (the earlier one is revoked), then tells every server. */
    public static void save(Database db, MuteEntry entry) throws SQLException {
        try (Connection c = db.getConnection()) {
            boolean auto = c.getAutoCommit();
            c.setAutoCommit(false);
            try {
                revoke(c, entry.uuid(), "replaced");
                try (PreparedStatement ps = c.prepareStatement("INSERT INTO punishment (uuid, kind, reason, issued_by, issued_at, expires_at)"
                    + " VALUES (?, 'mute', ?, (SELECT uuid FROM player WHERE name_lower = lower(?) LIMIT 1), ?, ?)")) {
                    ps.setObject(1, entry.uuid());
                    ps.setString(2, entry.reason() == null ? "" : entry.reason());
                    ps.setString(3, entry.staffName() == null ? "" : entry.staffName());
                    ps.setTimestamp(4, new Timestamp(entry.createdAt()));
                    ps.setTimestamp(5, entry.permanent() ? null : new Timestamp(entry.until()));
                    ps.executeUpdate();
                }
                c.commit();
            } catch (SQLException e) {
                c.rollback();
                throw e;
            } finally {
                c.setAutoCommit(auto);
            }
        }
        Network.invalidate("mute", entry.uuid());
    }

    /** Lifts the player's mute, then tells every server. */
    public static void lift(Database db, UUID uuid) throws SQLException {
        try (Connection c = db.getConnection()) {
            if (revoke(c, uuid, "unmuted") > 0) Network.invalidate("mute", uuid);
        }
    }

    private static int revoke(Connection c, UUID uuid, String reason) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement("UPDATE punishment SET revoked_at = now(), revoke_reason = ?"
            + " WHERE uuid = ? AND kind = 'mute' AND revoked_at IS NULL")) {
            ps.setString(1, reason);
            ps.setObject(2, uuid);
            return ps.executeUpdate();
        }
    }
}
