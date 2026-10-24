package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/**
 * Quest progress per player, quest and period ('2026-10-17' daily, 'W2026-10-16' weekly, 'once').
 * Completion happens exactly once per period, and its coin reward is paid in the same transaction
 * (ledger keyed by quest and period), so repeating a report can never pay twice.
 */
public final class QuestRepository {
    public record Progress(int progress, boolean completed) {}

    /** {@code completed} is true only for the report that completed the quest. */
    public record Result(int progress, boolean completed) {}

    private final Database db;

    public QuestRepository(Database db) {
        this.db = db;
    }

    /** Progress of a player in the given (quest, period) pairs. */
    public CompletableFuture<Map<String, Progress>> load(UUID uuid, List<String[]> questPeriods) {
        return db.query(c -> {
            Map<String, Progress> map = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT progress, completed_at FROM quest_progress WHERE uuid = ? AND quest = ? AND period = ?")) {
                for (String[] qp : questPeriods) {
                    ps.setObject(1, uuid);
                    ps.setString(2, qp[0]);
                    ps.setString(3, qp[1]);
                    try (ResultSet rs = ps.executeQuery()) {
                        if (rs.next()) map.put(qp[0], new Progress(rs.getInt(1), rs.getTimestamp(2) != null));
                    }
                }
            }
            return map;
        });
    }

    /** Adds progress (capped at the goal); completing pays {@code coins} once. */
    public CompletableFuture<Result> add(UUID uuid, String quest, String period, int delta, int goal, long coins) {
        return db.transaction(c -> add(c, uuid, quest, period, delta, goal, coins));
    }

    private static Result add(Connection c, UUID uuid, String quest, String period, int delta, int goal, long coins) throws SQLException {
        int progress;
        boolean done;
        try (PreparedStatement ps = c.prepareStatement("""
                INSERT INTO quest_progress (uuid, quest, period, progress) VALUES (?, ?, ?, LEAST(?, ?))
                ON CONFLICT (uuid, quest, period) DO UPDATE SET progress = LEAST(quest_progress.progress + excluded.progress, ?)
                RETURNING progress, completed_at IS NOT NULL""")) {
            ps.setObject(1, uuid);
            ps.setString(2, quest);
            ps.setString(3, period);
            ps.setInt(4, delta);
            ps.setInt(5, goal);
            ps.setInt(6, goal);
            try (ResultSet rs = ps.executeQuery()) {
                rs.next();
                progress = rs.getInt(1);
                done = rs.getBoolean(2);
            }
        }
        if (done || progress < goal) return new Result(progress, false);
        try (PreparedStatement ps = c.prepareStatement("""
                UPDATE quest_progress SET completed_at = now() WHERE uuid = ? AND quest = ? AND period = ? AND completed_at IS NULL""")) {
            ps.setObject(1, uuid);
            ps.setString(2, quest);
            ps.setString(3, period);
            if (ps.executeUpdate() == 0) return new Result(progress, false);
        }
        if (coins > 0) Wallets.change(c, uuid, coins, "quest", quest + ":" + period);
        return new Result(progress, true);
    }

    /**
     * A per-game challenge finished: counts it against the day's limit and pays its coins, or refuses
     * (false) when the day's challenges are used up. {@code ref} identifies the game (one payment each).
     */
    public CompletableFuture<Boolean> challenge(UUID uuid, String challenge, String day, String ref, int dailyLimit, long coins) {
        if (dailyLimit <= 0) return CompletableFuture.completedFuture(false);
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO quest_progress (uuid, quest, period, progress)
                    SELECT ?, 'challenges', ?, 1
                    WHERE 1 <= ?
                    ON CONFLICT (uuid, quest, period) DO UPDATE
                    SET progress = quest_progress.progress + 1
                    WHERE quest_progress.progress < ?
                    RETURNING progress""")) {
                ps.setObject(1, uuid);
                ps.setString(2, day);
                ps.setInt(3, dailyLimit);
                ps.setInt(4, dailyLimit);
                try (ResultSet rs = ps.executeQuery()) {
                    if (!rs.next()) return false;
                }
            }
            if (coins > 0) Wallets.change(c, uuid, coins, "challenge", challenge + ":" + ref);
            return true;
        });
    }

    public CompletableFuture<Integer> challengesDone(UUID uuid, String day) {
        return load(uuid, List.<String[]>of(new String[] {"challenges", day})).thenApply(m -> m.containsKey("challenges") ? m.get("challenges").progress() : 0);
    }

    /** One queued progress increase; {@code coins} is paid once, when this flush reaches the goal. */
    public record Delta(UUID uuid, String quest, String period, int delta, int goal, long coins) {}

    private record FlushKey(UUID uuid, String quest, String period) implements Comparable<FlushKey> {
        private static final Comparator<FlushKey> COMPARATOR = Comparator
                .comparing(FlushKey::uuid)
                .thenComparing(FlushKey::quest)
                .thenComparing(FlushKey::period);

        @Override
        public int compareTo(FlushKey o) {
            return COMPARATOR.compare(this, o);
        }
    }

    /** A quest this flush completed (its coins were paid in the same transaction). */
    public record Completed(UUID uuid, String quest) {}

    /**
     * Applies many progress increases in one transaction (two batched statements), completing the
     * quests whose goal was reached and paying them. Progress alone never costs a round trip per
     * game event any more: the caller accumulates in memory and flushes on a timer, on quit and at
     * the end of a match.
     */
    public CompletableFuture<List<Completed>> flush(List<Delta> deltas) {
        if (deltas.isEmpty()) return CompletableFuture.completedFuture(List.of());
        return db.transaction(c -> {
            Map<FlushKey, Delta> merged = new TreeMap<>();
            for (Delta d : deltas) {
                FlushKey key = new FlushKey(d.uuid(), d.quest(), d.period());
                merged.compute(key, (k, existing) -> existing == null ? d :
                    new Delta(d.uuid(), d.quest(), d.period(), existing.delta() + d.delta(), d.goal(), d.coins()));
            }
            List<Delta> uniqueDeltas = new ArrayList<>(merged.values());

            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO quest_progress (uuid, quest, period, progress) VALUES (?, ?, ?, LEAST(?, ?))
                    ON CONFLICT (uuid, quest, period) DO UPDATE SET progress = LEAST(quest_progress.progress + excluded.progress, ?)""")) {
                for (Delta d : uniqueDeltas) {
                    ps.setObject(1, d.uuid());
                    ps.setString(2, d.quest());
                    ps.setString(3, d.period());
                    ps.setInt(4, d.delta());
                    ps.setInt(5, d.goal());
                    ps.setInt(6, d.goal());
                    ps.addBatch();
                }
                ps.executeBatch();
            }
            int[] completed;
            try (PreparedStatement ps = c.prepareStatement("""
                    UPDATE quest_progress SET completed_at = now()
                    WHERE uuid = ? AND quest = ? AND period = ? AND completed_at IS NULL AND progress >= ?""")) {
                for (Delta d : uniqueDeltas) {
                    ps.setObject(1, d.uuid());
                    ps.setString(2, d.quest());
                    ps.setString(3, d.period());
                    ps.setInt(4, d.goal());
                    ps.addBatch();
                }
                completed = ps.executeBatch();
            }
            List<Completed> result = new ArrayList<>();
            for (int i = 0; i < uniqueDeltas.size(); i++) {
                Delta d = uniqueDeltas.get(i);
                if (i >= completed.length || completed[i] == 0) continue; // not reached, or already completed
                result.add(new Completed(d.uuid(), d.quest()));
                if (d.coins() > 0) Wallets.change(c, d.uuid(), d.coins(), "quest", d.quest() + ":" + d.period());
            }
            return result;
        });
    }
}
