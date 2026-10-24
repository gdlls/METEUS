package kr.meteus.common.data;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Timestamp;
import java.sql.Types;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.data.PunishmentRepository.Kind;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.db.Database;
import kr.meteus.common.rank.Rank;

/** Player identity, ranks, settings and coin balance. */
public final class PlayerRepository {
    public record NameEntry(UUID uuid, String name) {}

    /** What a server needs about a player at join, read (or written) with one round trip. */
    public record LoginState(Optional<Punishment> ban, ProfileSnapshot profile) {}

    /**
     * Every column the profile queries read, in one fixed order, so the login statement and the
     * backend load statement share one reader.
     */
    private static final String PROFILE_COLUMNS = """
            p.uuid, p.name, p.nick, p.skin_value, p.skin_signature, p.settings::text, p.first_seen, p.rules_agreed_at,
            coalesce((SELECT w.coins FROM wallet w WHERE w.uuid = p.uuid), 0),
            (SELECT coalesce(json_agg(json_build_array(r.rank, r.source, (extract(epoch FROM r.expires_at) * 1000)::bigint)), '[]'::json)
               FROM player_rank r WHERE r.uuid = p.uuid)::text,
            (SELECT coalesce(json_agg(b.blocked), '[]'::json) FROM block b WHERE b.blocker = p.uuid)::text,
            (SELECT json_build_array(x.id, x.uuid, host(x.ip), x.kind, x.reason, x.issued_by,
                        (extract(epoch FROM x.issued_at) * 1000)::bigint, (extract(epoch FROM x.expires_at) * 1000)::bigint)
               FROM punishment x
              WHERE x.uuid = p.uuid AND x.kind = 'mute' AND x.revoked_at IS NULL
                AND (x.expires_at IS NULL OR x.expires_at > now())
              ORDER BY x.expires_at DESC NULLS FIRST LIMIT 1)::text""";

    private final Database db;

    public PlayerRepository(Database db) {
        this.db = db;
    }

    /**
     * Creates the player (and wallet) on first join and refreshes the name, signed skin and last
     * address. The proxy is the only writer of identity columns; it uses {@link #login} which does
     * this and reads the profile in the same round trip.
     */
    public CompletableFuture<Void> recordLogin(UUID uuid, String name, String skinValue, String skinSignature, String ip) {
        return login(uuid, name, skinValue, skinSignature, ip).thenApply(state -> null);
    }

    /**
     * The whole login in one connection and one round trip: refreshes identity, creates the wallet,
     * and reads the profile, the active mute, the block list and the active ban together. The proxy
     * asks for this once per connection; every server move afterwards is served from memory.
     */
    public CompletableFuture<LoginState> login(UUID uuid, String name, String skinValue, String skinSignature, String ip) {
        return db.query(c -> {
            String sql = """
                WITH upserted AS (
                    INSERT INTO player (uuid, name, skin_value, skin_signature, last_ip, last_seen)
                    VALUES (?::uuid, ?, ?, ?, ?::inet, now())
                    ON CONFLICT (uuid) DO UPDATE SET name = excluded.name,
                        skin_value = COALESCE(excluded.skin_value, player.skin_value),
                        skin_signature = COALESCE(excluded.skin_signature, player.skin_signature),
                        last_ip = excluded.last_ip, last_seen = now()
                    RETURNING *
                ), wallet_row AS (
                    INSERT INTO wallet (uuid) SELECT u.uuid FROM upserted u ON CONFLICT DO NOTHING
                )
                """ + "SELECT " + PROFILE_COLUMNS + """
                    , (SELECT json_build_array(x.id, x.uuid, host(x.ip), x.kind, x.reason, x.issued_by,
                                (extract(epoch FROM x.issued_at) * 1000)::bigint, (extract(epoch FROM x.expires_at) * 1000)::bigint)
                         FROM punishment x
                        WHERE x.kind = 'ban' AND x.revoked_at IS NULL AND (x.expires_at IS NULL OR x.expires_at > now())
                          AND (x.uuid = p.uuid OR (x.ip IS NOT NULL AND x.ip = ?::inet))
                        ORDER BY x.expires_at DESC NULLS FIRST LIMIT 1)::text
                FROM upserted p""";
            try (PreparedStatement ps = c.prepareStatement(sql)) {
                ps.setObject(1, uuid);
                ps.setString(2, name);
                ps.setString(3, skinValue);
                ps.setString(4, skinSignature);
                ps.setString(5, ip);
                ps.setString(6, ip);
                try (ResultSet rs = ps.executeQuery()) {
                    if (!rs.next()) throw new SQLException("login of " + uuid + " returned no row");
                    Optional<Punishment> ban = Optional.ofNullable(punishment(rs.getString(13)));
                    return new LoginState(ban, profile(rs));
                }
            }
        });
    }

    /**
     * The profile of an existing player in one round trip (profile, mute and blocks); used by a
     * backend that was not handed a proxy snapshot (a direct connection, or after a reload).
     */
    public CompletableFuture<Optional<ProfileSnapshot>> loadFull(UUID uuid) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("SELECT " + PROFILE_COLUMNS + " FROM player p WHERE p.uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next() ? Optional.of(profile(rs)) : Optional.empty();
                }
            }
        });
    }

    /** Columns 1..12 of {@link #PROFILE_COLUMNS}. */
    private static ProfileSnapshot profile(ResultSet rs) throws SQLException {
        UUID uuid = rs.getObject(1, UUID.class);
        String settings = rs.getString(6);
        Timestamp agreed = rs.getTimestamp(8);
        PlayerRecord record = new PlayerRecord(uuid, rs.getString(2), rs.getString(3), rs.getString(4), rs.getString(5),
            PlayerSettings.parse(settings), ranks(rs.getString(10)), rs.getLong(9), rs.getTimestamp(7).toInstant(),
            agreed == null ? null : agreed.toInstant());
        return new ProfileSnapshot(record, punishment(rs.getString(12)), blocked(rs.getString(11)));
    }

    private static List<PlayerRecord.RankGrant> ranks(String json) {
        if (json == null || json.isBlank()) return List.of();
        List<PlayerRecord.RankGrant> ranks = new ArrayList<>();
        JsonArray rows = com.google.gson.JsonParser.parseString(json).getAsJsonArray();
        for (JsonElement element : rows) {
            JsonArray row = element.getAsJsonArray();
            Optional<Rank> rank = Rank.byId(row.get(0).getAsString());
            if (rank.isEmpty()) continue; // a rank removed from the code; ignored, not deleted
            Instant expires = row.get(2).isJsonNull() ? null : Instant.ofEpochMilli(row.get(2).getAsLong());
            ranks.add(new PlayerRecord.RankGrant(rank.get(), row.get(1).getAsString(), expires));
        }
        return List.copyOf(ranks);
    }

    private static Set<UUID> blocked(String json) {
        if (json == null || json.isBlank()) return Set.of();
        Set<UUID> ids = new HashSet<>();
        for (JsonElement element : com.google.gson.JsonParser.parseString(json).getAsJsonArray()) {
            ids.add(UUID.fromString(element.getAsString()));
        }
        return Set.copyOf(ids);
    }

    private static Punishment punishment(String json) throws SQLException {
        if (json == null || json.isBlank()) return null;
        JsonArray row = com.google.gson.JsonParser.parseString(json).getAsJsonArray();
        try {
            return new Punishment(
                row.get(0).getAsLong(),
                row.get(1).isJsonNull() ? null : UUID.fromString(row.get(1).getAsString()),
                row.get(2).isJsonNull() ? null : row.get(2).getAsString(),
                Kind.valueOf(row.get(3).getAsString().toUpperCase(java.util.Locale.ROOT)),
                row.get(4).getAsString(),
                row.get(5).isJsonNull() ? null : UUID.fromString(row.get(5).getAsString()),
                Instant.ofEpochMilli(row.get(6).getAsLong()),
                row.get(7).isJsonNull() ? null : Instant.ofEpochMilli(row.get(7).getAsLong()));
        } catch (RuntimeException e) {
            throw new SQLException("bad punishment json: " + json, e);
        }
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
