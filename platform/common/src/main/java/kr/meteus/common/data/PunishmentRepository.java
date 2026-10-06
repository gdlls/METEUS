package kr.meteus.common.data;

import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Timestamp;
import java.sql.Types;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Bans, mutes, kicks and warnings. Active = not revoked and not expired. */
public final class PunishmentRepository {
    public enum Kind { BAN, MUTE, KICK, WARN }

    public record Punishment(long id, UUID uuid, String ip, Kind kind, String reason, UUID issuedBy,
                             Instant issuedAt, Instant expiresAt) {
        public boolean permanent() {
            return expiresAt == null;
        }
    }

    private final Database db;

    public PunishmentRepository(Database db) {
        this.db = db;
    }

    /** The active ban for this player or address, the longest one when several apply. */
    public CompletableFuture<Optional<Punishment>> activeBan(UUID uuid, String ip) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT id, uuid, host(ip), kind, reason, issued_by, issued_at, expires_at FROM punishment
                    WHERE kind = 'ban' AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())
                      AND (uuid = ? OR (ip IS NOT NULL AND ip = ?::inet))
                    ORDER BY expires_at DESC NULLS FIRST LIMIT 1""")) {
                ps.setObject(1, uuid);
                ps.setString(2, ip);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next() ? Optional.of(read(rs)) : Optional.empty();
                }
            }
        });
    }

    public CompletableFuture<Optional<Punishment>> activeMute(UUID uuid) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT id, uuid, host(ip), kind, reason, issued_by, issued_at, expires_at FROM punishment
                    WHERE kind = 'mute' AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now()) AND uuid = ?
                    ORDER BY expires_at DESC NULLS FIRST LIMIT 1""")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next() ? Optional.of(read(rs)) : Optional.empty();
                }
            }
        });
    }

    /** Issues a punishment; {@code expiresAt} null = permanent; {@code issuedBy} null = console. */
    public CompletableFuture<Punishment> issue(UUID uuid, String ip, Kind kind, String reason, UUID issuedBy, Instant expiresAt) {
        return db.transaction(c -> {
            Punishment result;
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO punishment (uuid, ip, kind, reason, issued_by, expires_at) VALUES (?, ?::inet, ?, ?, ?, ?)
                    RETURNING id, uuid, host(ip), kind, reason, issued_by, issued_at, expires_at""")) {
                ps.setObject(1, uuid);
                ps.setString(2, ip);
                ps.setString(3, kind.name().toLowerCase());
                ps.setString(4, reason);
                ps.setObject(5, issuedBy);
                if (expiresAt == null) ps.setNull(6, Types.TIMESTAMP_WITH_TIMEZONE);
                else ps.setTimestamp(6, Timestamp.from(expiresAt));
                try (ResultSet rs = ps.executeQuery()) {
                    rs.next();
                    result = read(rs);
                }
            }
            AdminLog.write(c, issuedBy, "punish." + kind.name().toLowerCase(), uuid != null ? uuid.toString() : ip,
                "{\"id\":" + result.id() + "}");
            return result;
        });
    }

    /** Revokes every active punishment of {@code kind} for the player; returns how many. */
    public CompletableFuture<Integer> revoke(UUID uuid, Kind kind, UUID revokedBy, String reason) {
        return db.transaction(c -> {
            int count;
            try (PreparedStatement ps = c.prepareStatement("""
                    UPDATE punishment SET revoked_at = now(), revoked_by = ?, revoke_reason = ?
                    WHERE uuid = ? AND kind = ? AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())""")) {
                ps.setObject(1, revokedBy);
                ps.setString(2, reason);
                ps.setObject(3, uuid);
                ps.setString(4, kind.name().toLowerCase());
                count = ps.executeUpdate();
            }
            if (count > 0) AdminLog.write(c, revokedBy, "unpunish." + kind.name().toLowerCase(), uuid.toString(), "{\"count\":" + count + "}");
            return count;
        });
    }

    public CompletableFuture<List<Punishment>> history(UUID uuid, int limit) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT id, uuid, host(ip), kind, reason, issued_by, issued_at, expires_at FROM punishment
                    WHERE uuid = ? ORDER BY issued_at DESC LIMIT ?""")) {
                ps.setObject(1, uuid);
                ps.setInt(2, limit);
                List<Punishment> list = new ArrayList<>();
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) list.add(read(rs));
                }
                return list;
            }
        });
    }

    private static Punishment read(ResultSet rs) throws SQLException {
        Timestamp expires = rs.getTimestamp(8);
        return new Punishment(rs.getLong(1), rs.getObject(2, UUID.class), rs.getString(3),
            Kind.valueOf(rs.getString(4).toUpperCase()), rs.getString(5), rs.getObject(6, UUID.class),
            rs.getTimestamp(7).toInstant(), expires == null ? null : expires.toInstant());
    }
}
