package com.meteus.data;

import com.meteus.kit.Kit;
import com.meteus.kit.KitRegistry;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;

public final class MatchHistoryService {

    public record MatchRecord(boolean won, String opponent, Kit kit, long timestamp) {}

    public record Page(List<MatchRecord> records, int total) {}

    private final Database db;
    private final KitRegistry registry;
    private final ExecutorService io;

    public MatchHistoryService(Database db, KitRegistry registry) {
        this.db = db;
        this.registry = registry;
        this.io = db.ioExecutor();
    }

    public void record(UUID winnerId, String winnerName, UUID loserId, String loserName, Kit kit) {
        record(winnerId, winnerName, loserId, loserName, kit, 1);
    }

    /**
     * @param winnerStreak 킬 시점의 연속 킬 수. 기간별 "연속 킬" 리더보드가
     *                     MAX(streak) 로 집계하므로 1로 고정하면 항상 1위 기록이 된다.
     */
    public void record(UUID winnerId, String winnerName, UUID loserId, String loserName, Kit kit, int winnerStreak) {
        db.runAsync(() -> {
            try (Connection c = db.getConnection();
                 PreparedStatement ps = c.prepareStatement(
                         "INSERT INTO match_history(winner_uuid,winner_name,loser_uuid,loser_name,kit,ts) VALUES(?,?,?,?,?,?)")) {
                ps.setString(1, winnerId.toString());
                ps.setString(2, winnerName);
                ps.setString(3, loserId.toString());
                ps.setString(4, loserName);
                ps.setString(5, kit.id());
                ps.setLong(6, System.currentTimeMillis());
                ps.executeUpdate();
                db.recordKill(winnerId, winnerName, loserId, Math.max(1, winnerStreak));
            } catch (SQLException ignored) {
            }
        });
    }

    /**
     * Fetches one page of match history for {@code uuid} (newest first) along with the total
     * record count, so the caller can render page indicators. The page query and the count
     * query run in parallel on the IO executor.
     */
    public CompletableFuture<Page> page(UUID uuid, int limit, int offset) {
        try {
            CompletableFuture<List<MatchRecord>> recordsF = CompletableFuture.supplyAsync(
                    () -> fetchPage(uuid, limit, offset), io);
            CompletableFuture<Integer> totalF = CompletableFuture.supplyAsync(
                    () -> countFor(uuid), io);
            return recordsF.thenCombine(totalF, Page::new);
        } catch (java.util.concurrent.RejectedExecutionException overloaded) {
            return CompletableFuture.completedFuture(new Page(List.of(), 0));
        }
    }

    private List<MatchRecord> fetchPage(UUID uuid, int limit, int offset) {
        List<MatchRecord> out = new ArrayList<>();
        String sql = "SELECT winner_uuid,winner_name,loser_uuid,loser_name,kit,ts FROM ("
                + " SELECT winner_uuid,winner_name,loser_uuid,loser_name,kit,ts FROM match_history WHERE winner_uuid=?"
                + " UNION ALL"
                + " SELECT winner_uuid,winner_name,loser_uuid,loser_name,kit,ts FROM match_history WHERE loser_uuid=?"
                + ") AS m ORDER BY ts DESC LIMIT ? OFFSET ?";
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement(sql)) {
            ps.setString(1, uuid.toString());
            ps.setString(2, uuid.toString());
            ps.setInt(3, limit);
            ps.setInt(4, offset);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    boolean won = uuid.toString().equals(rs.getString("winner_uuid"));
                    String opponent = won ? rs.getString("loser_name") : rs.getString("winner_name");
                    Kit kit = registry.getKit(rs.getString("kit"));
                    if (kit == null) kit = new Kit(rs.getString("kit")); // dummy fallback
                    out.add(new MatchRecord(won, opponent, kit, rs.getLong("ts")));
                }
            }
        } catch (SQLException ignored) {
        }
        return out;
    }

    private int countFor(UUID uuid) {
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement(
                     "SELECT (SELECT COUNT(*) FROM match_history WHERE winner_uuid=?)"
                             + " + (SELECT COUNT(*) FROM match_history WHERE loser_uuid=?)")) {
            ps.setString(1, uuid.toString());
            ps.setString(2, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                if (rs.next()) return rs.getInt(1);
            }
        } catch (SQLException ignored) {
        }
        return 0;
    }

    public void shutdown() {
        // The shared query executor is owned and drained by Database.close().
    }
}
