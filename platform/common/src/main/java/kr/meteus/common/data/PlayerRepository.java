package kr.meteus.common.data;

import java.sql.Connection;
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
import kr.meteus.common.rank.Rank;

/** Player identity, ranks, settings and coin balance. */
public final class PlayerRepository {
    public record NameEntry(UUID uuid, String name) {}

    private final Database db;

    public PlayerRepository(Database db) {
        this.db = db;
    }

    /**
     * Called by the proxy on every login: creates the player (and wallet) on first join and refreshes
     * the name, signed skin and last address. The proxy is the only writer of identity columns.
     */
    public CompletableFuture<Void> recordLogin(UUID uuid, String name, String skinValue, String skinSignature, String ip) {
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO player (uuid, name, skin_value, skin_signature, last_ip, last_seen)
                    VALUES (?, ?, ?, ?, ?::inet, now())
                    ON CONFLICT (uuid) DO UPDATE SET name = excluded.name,
                        skin_value = COALESCE(excluded.skin_value, player.skin_value),
                        skin_signature = COALESCE(excluded.skin_signature, player.skin_signature),
                        last_ip = excluded.last_ip, last_seen = now()""")) {
                ps.setObject(1, uuid);
                ps.setString(2, name);
                ps.setString(3, skinValue);
                ps.setString(4, skinSignature);
                ps.setString(5, ip);
                ps.executeUpdate();
            }
            try (PreparedStatement ps = c.prepareStatement("INSERT INTO wallet (uuid) VALUES (?) ON CONFLICT DO NOTHING")) {
                ps.setObject(1, uuid);
                ps.executeUpdate();
            }
            return null;
        });
    }

    public CompletableFuture<Optional<PlayerRecord>> load(UUID uuid) {
        return db.query(c -> load(c, uuid));
    }

    static Optional<PlayerRecord> load(Connection c, UUID uuid) throws SQLException {
        String name, nick, skinValue, skinSignature, settings;
        Instant firstSeen, rulesAgreedAt;
        long coins;
        try (PreparedStatement ps = c.prepareStatement("""
                SELECT p.name, p.nick, p.skin_value, p.skin_signature, p.settings::text, p.first_seen, p.rules_agreed_at,
                       COALESCE(w.coins, 0)
                FROM player p LEFT JOIN wallet w ON w.uuid = p.uuid WHERE p.uuid = ?""")) {
            ps.setObject(1, uuid);
            try (ResultSet rs = ps.executeQuery()) {
                if (!rs.next()) return Optional.empty();
                name = rs.getString(1);
                nick = rs.getString(2);
                skinValue = rs.getString(3);
                skinSignature = rs.getString(4);
                settings = rs.getString(5);
                firstSeen = rs.getTimestamp(6).toInstant();
                Timestamp agreed = rs.getTimestamp(7);
                rulesAgreedAt = agreed == null ? null : agreed.toInstant();
                coins = rs.getLong(8);
            }
        }
        List<PlayerRecord.RankGrant> ranks = new ArrayList<>();
        try (PreparedStatement ps = c.prepareStatement("SELECT rank, source, expires_at FROM player_rank WHERE uuid = ?")) {
            ps.setObject(1, uuid);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    Optional<Rank> rank = Rank.byId(rs.getString(1));
                    String source = rs.getString(2);
                    Timestamp expires = rs.getTimestamp(3);
                    if (rank.isEmpty()) continue; // a rank removed from the code; ignored, not deleted
                    ranks.add(new PlayerRecord.RankGrant(rank.get(), source, expires == null ? null : expires.toInstant()));
                }
            }
        }
        return Optional.of(new PlayerRecord(uuid, name, nick, skinValue, skinSignature, PlayerSettings.parse(settings),
            List.copyOf(ranks), coins, firstSeen, rulesAgreedAt));
    }

    /** Exact (case-insensitive) name lookup among players who joined at least once. */
    public CompletableFuture<Optional<NameEntry>> findByName(String name) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT uuid, name FROM player WHERE name_lower = lower(?) ORDER BY last_seen DESC LIMIT 1")) {
                ps.setString(1, name);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next() ? Optional.of(new NameEntry(rs.getObject(1, UUID.class), rs.getString(2))) : Optional.empty();
                }
            }
        });
    }

    /** Grants (or replaces) a rank; {@code expiresAt} null = permanent. */
    public CompletableFuture<Void> grantRank(UUID uuid, Rank rank, String source, UUID grantedBy, Instant expiresAt) {
        if (rank == Rank.DEFAULT) throw new IllegalArgumentException("DEFAULT is not granted");
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO player_rank (uuid, rank, source, granted_by, expires_at) VALUES (?, ?, ?, ?, ?)
                    ON CONFLICT (uuid, rank) DO UPDATE SET source = excluded.source, granted_by = excluded.granted_by,
                        granted_at = now(), expires_at = excluded.expires_at""")) {
                ps.setObject(1, uuid);
                ps.setString(2, rank.id());
                ps.setString(3, source);
                ps.setObject(4, grantedBy);
                if (expiresAt == null) ps.setNull(5, Types.TIMESTAMP_WITH_TIMEZONE);
                else ps.setTimestamp(5, Timestamp.from(expiresAt));
                ps.executeUpdate();
            }
            AdminLog.write(c, grantedBy, "rank.grant", uuid.toString(), "{\"rank\":\"" + rank.id() + "\",\"source\":\"" + source + "\"}");
            return null;
        });
    }

    public CompletableFuture<Boolean> revokeRank(UUID uuid, Rank rank, UUID revokedBy) {
        return db.transaction(c -> {
            int removed;
            try (PreparedStatement ps = c.prepareStatement("DELETE FROM player_rank WHERE uuid = ? AND rank = ?")) {
                ps.setObject(1, uuid);
                ps.setString(2, rank.id());
                removed = ps.executeUpdate();
            }
            if (removed > 0) AdminLog.write(c, revokedBy, "rank.revoke", uuid.toString(), "{\"rank\":\"" + rank.id() + "\"}");
            return removed > 0;
        });
    }

    public CompletableFuture<Void> saveSettings(UUID uuid, PlayerSettings settings) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("UPDATE player SET settings = ?::jsonb WHERE uuid = ?")) {
                ps.setString(1, settings.toJson());
                ps.setObject(2, uuid);
                ps.executeUpdate();
            }
            return null;
        });
    }

    public CompletableFuture<Void> agreeToRules(UUID uuid) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("UPDATE player SET rules_agreed_at = now() WHERE uuid = ? AND rules_agreed_at IS NULL")) {
                ps.setObject(1, uuid);
                ps.executeUpdate();
            }
            return null;
        });
    }

    /** Adds played time and records the server the player was last on (called on quit). */
    public CompletableFuture<Void> recordSession(UUID uuid, String server, long seconds) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement(
                    "UPDATE player SET play_seconds = play_seconds + ?, last_server = ?, last_seen = now() WHERE uuid = ?")) {
                ps.setLong(1, Math.max(0, seconds));
                ps.setString(2, server);
                ps.setObject(3, uuid);
                ps.executeUpdate();
            }
            return null;
        });
    }
}
