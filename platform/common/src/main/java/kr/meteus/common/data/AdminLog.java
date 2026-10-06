package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.SQLException;
import java.util.UUID;

/** Staff and console actions, written in the same transaction as the change they describe. */
public final class AdminLog {
    private AdminLog() {
    }

    /** {@code actor} null = console; {@code detailJson} must be a JSON object. */
    public static void write(Connection c, UUID actor, String action, String target, String detailJson) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement("INSERT INTO admin_log (actor, action, target, detail) VALUES (?, ?, ?, ?::jsonb)")) {
            ps.setObject(1, actor);
            ps.setString(2, action);
            ps.setString(3, target);
            ps.setString(4, detailJson == null ? "{}" : detailJson);
            ps.executeUpdate();
        }
    }
}
