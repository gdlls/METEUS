package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Timestamp;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;
import kr.meteus.common.rating.Elo;

/**
 * Ratings, statistics, matches and leaderboards. A finished match is written in one transaction
 * keyed by its match id: writing the same result twice (a retry from the spool) changes nothing.
 */
public final class StatsRepository {
    public record Rating(String mode, int elo, int peak, int games, int wins) {
        public static Rating fresh(String mode) {
            return new Rating(mode, Elo.START, Elo.START, 0, 0);
        }
    }

    /** add: value += n; max: value = greatest(value, n); set: value = n. */
    public enum Op { ADD, MAX, MIN, SET }

    public record Counter(String mode, String stat, Op op, long value) {}

    public record CounterKey(UUID uuid, String mode, String stat, Op op) implements Comparable<CounterKey> {
        private static final Comparator<CounterKey> COMPARATOR = Comparator
                .comparing(CounterKey::uuid)
                .thenComparing(CounterKey::mode)
                .thenComparing(CounterKey::stat)
                .thenComparing(CounterKey::op);

        @Override
        public int compareTo(CounterKey o) {
            return COMPARATOR.compare(this, o);
        }
    }

    private static long mergeValues(Op op, long v1, long v2) {
        return switch (op) {
            case ADD -> v1 + v2;
            case MAX -> Math.max(v1, v2);
            case MIN -> Math.min(v1, v2);
            case SET -> v2;
        };
    }

    /**
     * One player's part of a match. {@code ratingMode} null = no rating change; {@code coins} 0 =
     * no reward.
     */
    public record Participant(UUID uuid, String team, int placement, String ratingMode, Integer eloBefore,
                              Integer eloAfter, boolean won, List<Counter> counters, long coins) {}

    public record Match(UUID matchId, String mode, String map, String server, Instant startedAt, Instant endedAt,
                        String dataJson, List<Participant> participants) {}

    public record Entry(UUID uuid, String name, long value) {}

    private final Database db;

    public StatsRepository(Database db) {
        this.db = db;
    }

    /** Every rating of a player whose mode starts with {@code prefix} (e.g. "pvp:"). */
    public CompletableFuture<Map<String, Rating>> ratings(UUID uuid, String prefix) {
        return db.query(c -> {
            Map<String, Rating> map = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT mode, elo, peak, games, wins FROM rating WHERE uuid = ? AND mode LIKE ?")) {
                ps.setObject(1, uuid);
                ps.setString(2, prefix.replace("%", "") + "%");
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) {
                        map.put(rs.getString(1), new Rating(rs.getString(1), rs.getInt(2), rs.getInt(3), rs.getInt(4), rs.getInt(5)));
                    }
                }
            }
            return map;
        });
    }

    /** A player's counters of one mode (stat -> value). */
    public CompletableFuture<Map<String, Long>> counters(UUID uuid, String mode) {
        return db.query(c -> {
            Map<String, Long> map = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT stat, value FROM stat_counter WHERE uuid = ? AND mode = ?")) {
                ps.setObject(1, uuid);
                ps.setString(2, mode);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) map.put(rs.getString(1), rs.getLong(2));
                }
            }
            return map;
        });
    }

    /** Applies counters outside a match (killstreak milestones, playtime ...). */
    public CompletableFuture<Void> apply(UUID uuid, List<Counter> counters) {
        if (counters.isEmpty()) return CompletableFuture.completedFuture(null);
        return db.transaction(c -> {
            Map<CounterKey, Long> merged = new TreeMap<>();
            for (Counter counter : counters) {
                CounterKey key = new CounterKey(uuid, counter.mode(), counter.stat(), counter.op());
                merged.merge(key, counter.value(), (v1, v2) -> mergeValues(key.op(), v1, v2));
            }
            Map<Op, PreparedStatement> statements = new EnumMap<>(Op.class);
            try {
                for (Map.Entry<CounterKey, Long> entry : merged.entrySet()) {
                    CounterKey k = entry.getKey();
                    PreparedStatement ps = counterStatement(c, statements, k.op());
                    bindCounter(ps, k.uuid(), k.mode(), k.stat(), entry.getValue());
                    ps.addBatch();
                }
                for (PreparedStatement ps : statements.values()) ps.executeBatch();
            } finally {
                closeAll(statements);
            }
            return null;
        });
    }

    /**
     * Records a finished match once; false when this match id was already recorded. A 16-player
     * match writes its rows in a handful of JDBC batches instead of ~140 single statements: the
     * server sees four round trips (match, players, ratings, counters/rewards) however many
     * participants there are.
     */
    public CompletableFuture<Boolean> record(Match match) {
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO match (match_id, mode, map, server, started_at, ended_at, data)
                    VALUES (?, ?, ?, ?, ?, ?, ?::jsonb) ON CONFLICT (match_id) DO NOTHING""")) {
                ps.setObject(1, match.matchId());
                ps.setString(2, match.mode());
                ps.setString(3, match.map());
                ps.setString(4, match.server());
                ps.setTimestamp(5, Timestamp.from(match.startedAt()));
                ps.setTimestamp(6, Timestamp.from(match.endedAt()));
                ps.setString(7, match.dataJson() == null ? "{}" : match.dataJson());
                if (ps.executeUpdate() == 0) return false;
            }
            List<Participant> participants = match.participants();
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO match_player (match_id, uuid, team, placement, elo_before, elo_after)
                    VALUES (?, ?, ?, ?, ?, ?)""")) {
                for (Participant p : participants) {
                    ps.setObject(1, match.matchId());
                    ps.setObject(2, p.uuid());
                    ps.setString(3, p.team());
                    ps.setInt(4, p.placement());
                    ps.setObject(5, p.eloBefore());
                    ps.setObject(6, p.eloAfter());
                    ps.addBatch();
                }
                ps.executeBatch();
            }
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO rating (uuid, mode, elo, peak, games, wins) VALUES (?, ?, ?, ?, 1, ?)
                    ON CONFLICT (uuid, mode) DO UPDATE SET elo = excluded.elo,
                        peak = GREATEST(rating.peak, excluded.elo), games = rating.games + 1,
                        wins = rating.wins + excluded.wins""")) {
                boolean any = false;
                for (Participant p : participants) {
                    if (p.ratingMode() == null || p.eloAfter() == null) continue;
                    ps.setObject(1, p.uuid());
                    ps.setString(2, p.ratingMode());
                    ps.setInt(3, p.eloAfter());
                    ps.setInt(4, p.eloAfter());
                    ps.setInt(5, p.won() ? 1 : 0);
                    ps.addBatch();
                    any = true;
                }
                if (any) ps.executeBatch();
            }
            Map<CounterKey, Long> mergedCounters = new TreeMap<>();
            for (Participant p : participants) {
                for (Counter counter : p.counters()) {
                    CounterKey key = new CounterKey(p.uuid(), counter.mode(), counter.stat(), counter.op());
                    mergedCounters.merge(key, counter.value(), (v1, v2) -> mergeValues(key.op(), v1, v2));
                }
            }
            Map<Op, PreparedStatement> counters = new EnumMap<>(Op.class);
            try {
                for (Map.Entry<CounterKey, Long> entry : mergedCounters.entrySet()) {
                    CounterKey k = entry.getKey();
                    PreparedStatement ps = counterStatement(c, counters, k.op());
                    bindCounter(ps, k.uuid(), k.mode(), k.stat(), entry.getValue());
                    ps.addBatch();
                }
                for (PreparedStatement ps : counters.values()) ps.executeBatch();
            } finally {
                closeAll(counters);
            }
            String reason = "match:" + match.mode();
            String ref = match.matchId().toString();
            List<Wallets.Change> rewards = new ArrayList<>(); // batched: two round trips for everyone
            for (Participant p : participants) {
                if (p.coins() > 0) rewards.add(new Wallets.Change(p.uuid(), p.coins(), reason, ref));
                else if (p.coins() < 0) Wallets.change(c, p.uuid(), p.coins(), reason, ref); // a fee, not a reward
            }
            Wallets.changeAll(c, rewards);
            return true;
        });
    }

    /** One prepared statement per counter operation, reused for every participant of the match. */
    private static PreparedStatement counterStatement(Connection c, Map<Op, PreparedStatement> cache, Op op) throws SQLException {
        PreparedStatement cached = cache.get(op);
        if (cached != null) return cached;
        String update = switch (op) {
            case ADD -> "stat_counter.value + excluded.value";
            case MAX -> "GREATEST(stat_counter.value, excluded.value)";
            case MIN -> "LEAST(stat_counter.value, excluded.value)";
            case SET -> "excluded.value";
        };
        PreparedStatement ps = c.prepareStatement("INSERT INTO stat_counter (uuid, mode, stat, value) VALUES (?, ?, ?, ?) "
            + "ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = " + update);
        cache.put(op, ps);
        return ps;
    }

    private static void bindCounter(PreparedStatement ps, UUID uuid, String mode, String stat, long value) throws SQLException {
        ps.setObject(1, uuid);
        ps.setString(2, mode);
        ps.setString(3, stat);
        ps.setLong(4, value);
    }

    private static void closeAll(Map<Op, PreparedStatement> statements) {
        for (PreparedStatement ps : statements.values()) {
            try {
                ps.close();
            } catch (SQLException ignored) {
                // closing the statement cache of one match; the connection stays usable
            }
        }
    }

    /** Highest ratings of a mode (players who finished their placement games only). */
    public CompletableFuture<List<Entry>> topRatings(String mode, int limit) {
        return db.query(c -> entries(c, """
                SELECT r.uuid, p.name, r.elo FROM rating r JOIN player p ON p.uuid = r.uuid
                WHERE r.mode = ? AND r.games >= """ + Elo.PLACEMENT_GAMES + """
                 ORDER BY r.elo DESC, p.name_lower LIMIT ?""", mode, limit));
    }

    public CompletableFuture<List<Entry>> topCounters(String mode, String stat, int limit) {
        return db.query(c -> entries(c, """
                SELECT s.uuid, p.name, s.value FROM stat_counter s JOIN player p ON p.uuid = s.uuid
                WHERE s.mode = ? AND s.stat = ? ORDER BY s.value DESC, p.name_lower LIMIT ?""", mode, stat, limit));
    }

    /** A player's line on a board: value and 1-based place. */
    public record Standing(UUID uuid, String name, long value, int place) {}

    /**
     * Where a player stands on a board ({@code stat} null = the rating board of {@code mode}), found by
     * id or, when {@code uuid} is null, by name (any case). Empty when the player is not on the board.
     */
    public CompletableFuture<Optional<Standing>> standing(UUID uuid, String name, String mode, String stat) {
        String who = uuid != null ? "me.uuid = ?" : "p.name_lower = ?";
        Object key = uuid != null ? uuid : name.toLowerCase(java.util.Locale.ROOT);
        String sql = stat == null ? """
                SELECT me.uuid, p.name, me.elo, 1 + (SELECT count(*) FROM rating o WHERE o.mode = me.mode AND o.games >= """ + Elo.PLACEMENT_GAMES + """
                 AND o.elo > me.elo)
                FROM rating me JOIN player p ON p.uuid = me.uuid WHERE me.mode = ? AND me.games >= """ + Elo.PLACEMENT_GAMES + " AND " + who
            : """
                SELECT me.uuid, p.name, me.value, 1 + (SELECT count(*) FROM stat_counter o WHERE o.mode = me.mode AND o.stat = me.stat AND o.value > me.value)
                FROM stat_counter me JOIN player p ON p.uuid = me.uuid WHERE me.mode = ? AND me.stat = ?""" + " AND " + who;
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement(sql)) {
                int i = 1;
                ps.setString(i++, mode);
                if (stat != null) {
                    ps.setString(i++, stat);
                }
                ps.setObject(i, key);
                try (ResultSet rs = ps.executeQuery()) {
                    if (!rs.next()) return Optional.empty();
                    return Optional.of(new Standing(rs.getObject(1, UUID.class), rs.getString(2), rs.getLong(3), rs.getInt(4)));
                }
            }
        });
    }

    /** 1-based place of a player on a rating board, or 0 when not ranked. */
    public CompletableFuture<Integer> ratingPlace(UUID uuid, String mode) {
        return standing(uuid, null, mode, null).thenApply(opt -> opt.map(Standing::place).orElse(0));
    }

    private static List<Entry> entries(Connection c, String sql, Object... args) throws SQLException {
        List<Entry> list = new ArrayList<>();
        try (PreparedStatement ps = c.prepareStatement(sql)) {
            for (int i = 0; i < args.length; i++) ps.setObject(i + 1, args[i]);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) list.add(new Entry(rs.getObject(1, UUID.class), rs.getString(2), rs.getLong(3)));
            }
        }
        return list;
    }
}
