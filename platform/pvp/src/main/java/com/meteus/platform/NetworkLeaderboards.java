package com.meteus.platform;

import com.meteus.data.Database;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.logging.Level;
import org.bukkit.Bukkit;
import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitTask;

/**
 * METEUS: the network's leaderboards (/ranking on every server, the lobby boards) show the PvP server's
 * own records. Once a minute one PvP instance (a transaction-level advisory lock picks it) copies them
 * into the shared board tables: each kit's ranked rating to {@code rating} ({@code pvp:<kit>}), and
 * kills, best kill streak and fight wins to {@code stat_counter} ({@code pvp}). The PvP plugin keeps
 * writing only its own tables; rows change only when the value did.
 */
public final class NetworkLeaderboards {
    private static final long LOCK = 0x4D45_5445_5553_5056L; // "METEUSPV"

    private final Plugin plugin;
    private final Database db;
    private BukkitTask task;

    public NetworkLeaderboards(Plugin plugin, Database db) {
        this.plugin = plugin;
        this.db = db;
    }

    public void start() {
        if (db.dialect() != Database.Dialect.POSTGRES) return;
        try (Connection c = db.getConnection(); Statement st = c.createStatement()) {
            st.execute("CREATE TABLE IF NOT EXISTS network_sync (key TEXT PRIMARY KEY, value BIGINT NOT NULL)");
        } catch (SQLException e) {
            plugin.getLogger().warning("[Meteus] leaderboard sync table: " + e.getMessage());
            return;
        }
        task = Bukkit.getScheduler().runTaskTimerAsynchronously(plugin, this::sync, 20L * 30, 20L * 60);
    }

    public void stop() {
        if (task != null) task.cancel();
        task = null;
    }

    /** One pass (database thread). */
    public void sync() {
        try (Connection c = db.getConnection()) {
            boolean auto = c.getAutoCommit();
            c.setAutoCommit(false);
            try {
                if (!locked(c)) {
                    c.rollback();
                    return;
                }
                counters(c, "kills", "kills");
                counters(c, "best_streak", "best_killstreak");
                duelWins(c);
                ratings(c);
                c.commit();
            } catch (SQLException e) {
                c.rollback();
                throw e;
            } finally {
                c.setAutoCommit(auto);
            }
        } catch (SQLException e) {
            plugin.getLogger().log(Level.FINE, "[Meteus] leaderboard sync skipped: " + e.getMessage());
        }
    }

    private static boolean locked(Connection c) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement("SELECT pg_try_advisory_xact_lock(?)")) {
            ps.setLong(1, LOCK);
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next() && rs.getBoolean(1);
            }
        }
    }

    /** A per-player total from player_stats (absolute values). */
    private static void counters(Connection c, String stat, String column) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement(
                "INSERT INTO stat_counter (uuid, mode, stat, value)"
                + " SELECT p.uuid, 'pvp', ?, s." + column + " FROM player_stats s JOIN player p ON p.uuid = CAST(s.uuid AS uuid)"
                + " WHERE s." + column + " > 0"
                + " ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = EXCLUDED.value WHERE stat_counter.value <> EXCLUDED.value")) {
            ps.setString(1, stat);
            ps.executeUpdate();
        }
    }

    /** Fight wins: the match history rows since the last pass are added (the table only grows). */
    private static void duelWins(Connection c) throws SQLException {
        long last = 0;
        try (PreparedStatement ps = c.prepareStatement("SELECT value FROM network_sync WHERE key = 'match_history'");
             ResultSet rs = ps.executeQuery()) {
            if (rs.next()) last = rs.getLong(1);
        }
        long newest;
        try (PreparedStatement ps = c.prepareStatement("SELECT COALESCE(MAX(id), 0) FROM match_history");
             ResultSet rs = ps.executeQuery()) {
            newest = rs.next() ? rs.getLong(1) : 0;
        }
        if (newest <= last) return;
        try (PreparedStatement ps = c.prepareStatement(
                "INSERT INTO stat_counter (uuid, mode, stat, value)"
                + " SELECT p.uuid, 'pvp', ?, COUNT(*) FROM match_history h JOIN player p ON p.uuid = CAST(h.winner_uuid AS uuid)"
                + " WHERE h.id > ? AND h.id <= ? GROUP BY p.uuid"
                + " ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = stat_counter.value + EXCLUDED.value")) {
            ps.setString(1, "duel_wins");
            ps.setLong(2, last);
            ps.setLong(3, newest);
            ps.executeUpdate();
        }
        try (PreparedStatement ps = c.prepareStatement("INSERT INTO network_sync (key, value) VALUES ('match_history', ?)"
                + " ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value")) {
            ps.setLong(1, newest);
            ps.executeUpdate();
        }
    }

    /** Each kit's ranked rating (Glicko rating rounded, kept in the board's 0..5000). */
    private static void ratings(Connection c) throws SQLException {
        try (Statement st = c.createStatement()) {
            st.executeUpdate("INSERT INTO rating (uuid, mode, elo, peak, games, wins)"
                + " SELECT p.uuid, 'pvp:' || lower(r.kit), LEAST(5000, GREATEST(0, ROUND(r.rating)))::int,"
                + " LEAST(5000, GREATEST(0, ROUND(GREATEST(r.peak_rating, r.rating))))::int, r.wins + r.losses, r.wins"
                + " FROM ranked_kit_rating r JOIN player p ON p.uuid = CAST(r.uuid AS uuid)"
                + " ON CONFLICT (uuid, mode) DO UPDATE SET elo = EXCLUDED.elo, peak = EXCLUDED.peak, games = EXCLUDED.games, wins = EXCLUDED.wins"
                + " WHERE (rating.elo, rating.peak, rating.games, rating.wins) IS DISTINCT FROM (EXCLUDED.elo, EXCLUDED.peak, EXCLUDED.games, EXCLUDED.wins)");
        }
    }
}
