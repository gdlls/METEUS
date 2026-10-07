package kr.meteus.common.data;

import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Best parkour times (lower is better); boards share {@link StatsRepository.Entry}/{@link StatsRepository.Standing}. */
public final class ParkourRepository {
    /** {@code previous} = the best before this run (null for a first finish); {@code improved} = this run is the new best. */
    public record Result(Integer previous, boolean improved) {}

    private final Database db;

    public ParkourRepository(Database db) {
        this.db = db;
    }

    public CompletableFuture<Result> submit(UUID uuid, String course, int millis) {
        return db.transaction(c -> {
            Integer previous = null;
            try (PreparedStatement ps = c.prepareStatement("SELECT millis FROM parkour_best WHERE uuid = ? AND course = ? FOR UPDATE")) {
                ps.setObject(1, uuid);
                ps.setString(2, course);
                try (ResultSet rs = ps.executeQuery()) {
                    if (rs.next()) previous = rs.getInt(1);
                }
            }
            if (previous != null && previous <= millis) return new Result(previous, false);
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO parkour_best (uuid, course, millis) VALUES (?, ?, ?)
                    ON CONFLICT (uuid, course) DO UPDATE SET millis = excluded.millis, achieved_at = now()""")) {
                ps.setObject(1, uuid);
                ps.setString(2, course);
                ps.setInt(3, millis);
                ps.executeUpdate();
            }
            return new Result(previous, true);
        });
    }

    public CompletableFuture<List<StatsRepository.Entry>> top(String course, int limit) {
        return db.query(c -> {
            List<StatsRepository.Entry> list = new java.util.ArrayList<>();
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT b.uuid, p.name, b.millis FROM parkour_best b JOIN player p ON p.uuid = b.uuid
                    WHERE b.course = ? ORDER BY b.millis, b.achieved_at LIMIT ?""")) {
                ps.setString(1, course);
                ps.setInt(2, limit);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) list.add(new StatsRepository.Entry(rs.getObject(1, UUID.class), rs.getString(2), rs.getLong(3)));
                }
            }
            return list;
        });
    }

    /** By id, or by name (any case) when {@code uuid} is null. */
    public CompletableFuture<Optional<StatsRepository.Standing>> standing(UUID uuid, String name, String course) {
        String who = uuid != null ? "me.uuid = ?" : "p.name_lower = ?";
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    SELECT me.uuid, p.name, me.millis, 1 + (SELECT count(*) FROM parkour_best o WHERE o.course = me.course AND o.millis < me.millis)
                    FROM parkour_best me JOIN player p ON p.uuid = me.uuid WHERE me.course = ?""" + " AND " + who)) {
                ps.setString(1, course);
                ps.setObject(2, uuid != null ? uuid : name.toLowerCase(java.util.Locale.ROOT));
                try (ResultSet rs = ps.executeQuery()) {
                    if (!rs.next()) return Optional.empty();
                    return Optional.of(new StatsRepository.Standing(rs.getObject(1, UUID.class), rs.getString(2), rs.getLong(3), rs.getInt(4)));
                }
            }
        });
    }
}
