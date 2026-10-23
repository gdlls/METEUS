package kr.meteus.common.data;

import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Player reports (table report): filed by players, handled by staff (accepted / rejected). */
public final class ReportRepository {
    public record Report(long id, UUID reporter, String reporterName, UUID target, String targetName, String reason, String server, Instant createdAt) {}

    private final Database db;

    public ReportRepository(Database db) {
        this.db = db;
    }

    public CompletableFuture<Long> file(UUID reporter, UUID target, String reason, String server) {
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement("INSERT INTO report (reporter, target, reason, server) VALUES (?, ?, ?, ?) RETURNING id")) {
                ps.setObject(1, reporter);
                ps.setObject(2, target);
                ps.setString(3, reason);
                ps.setString(4, server);
                try (ResultSet rs = ps.executeQuery()) {
                    rs.next();
                    return rs.getLong(1);
                }
            }
        });
    }

    /** Open reports, oldest first. */
    public CompletableFuture<List<Report>> open(int limit) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT r.id, r.reporter, a.name, r.target, b.name, r.reason, r.server, r.created_at
                    FROM report r JOIN player a ON a.uuid = r.reporter JOIN player b ON b.uuid = r.target
                    WHERE r.status = 'open' ORDER BY r.created_at LIMIT ?""")) {
                ps.setInt(1, limit);
                List<Report> list = new ArrayList<>();
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) {
                        list.add(new Report(rs.getLong(1), rs.getObject(2, UUID.class), rs.getString(3), rs.getObject(4, UUID.class), rs.getString(5),
                            rs.getString(6), rs.getString(7), rs.getTimestamp(8).toInstant()));
                    }
                }
                return list;
            }
        });
    }

    /** Marks an open report accepted or rejected; false when it was not open. */
    public CompletableFuture<Boolean> handle(long id, boolean accepted, UUID staff) {
        return db.transaction(c -> {
            try (PreparedStatement ps = c.prepareStatement(
                    "UPDATE report SET status = ?, handled_by = ?, handled_at = now() WHERE id = ? AND status = 'open'")) {
                ps.setString(1, accepted ? "accepted" : "rejected");
                ps.setObject(2, staff);
                ps.setLong(3, id);
                return ps.executeUpdate() == 1;
            }
        });
    }

    /** Reports this reporter filed in the last {@code seconds} (a simple flood guard). */
    public CompletableFuture<Integer> recent(UUID reporter, int seconds) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement(
                    "SELECT count(*) FROM report WHERE reporter = ? AND created_at > now() - make_interval(secs => ?)")) {
                ps.setObject(1, reporter);
                ps.setInt(2, seconds);
                try (ResultSet rs = ps.executeQuery()) {
                    rs.next();
                    return rs.getInt(1);
                }
            }
        });
    }
}
