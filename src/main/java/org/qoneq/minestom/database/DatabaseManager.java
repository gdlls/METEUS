package org.qoneq.minestom.database;

import com.zaxxer.hikari.HikariConfig;
import com.zaxxer.hikari.HikariDataSource;
import java.sql.Connection;
import java.sql.SQLException;
import java.sql.Statement;

public class DatabaseManager {
        private HikariDataSource dataSource;
        private final java.util.concurrent.ExecutorService dbExecutor = java.util.concurrent.Executors.newVirtualThreadPerTaskExecutor();

        public void init(String path) {
                HikariConfig config = new HikariConfig();
                config.setJdbcUrl("jdbc:sqlite:" + path);
                config.setPoolName("METEUS-Pool");
                
                // Optimized for SQLite: Too many connections cause contention
                config.setMaximumPoolSize(10);
                config.setMinimumIdle(2);
                config.setConnectionTimeout(10000);
                config.setIdleTimeout(600000);
                config.setMaxLifetime(1800000);
                
                // SQLite specific performance properties - WAL mode for better concurrency
                config.addDataSourceProperty("journal_mode", "WAL");
                config.addDataSourceProperty("synchronous", "NORMAL");
                config.addDataSourceProperty("temp_store", "memory");
                config.addDataSourceProperty("mmap_size", "268435456"); // 256MB
                config.addDataSourceProperty("cache_size", "10000");
                config.addDataSourceProperty("busy_timeout", "5000");

                dataSource = new HikariDataSource(config);
                
                setupTables();
        }


        private void setupTables() {
                try (Connection conn = dataSource.getConnection();
                                Statement stmt = conn.createStatement()) {

                        // Player stats table
                        stmt.execute("CREATE TABLE IF NOT EXISTS player_stats (" +
                                        "uuid TEXT PRIMARY KEY," +
                                        "name TEXT," +
                                        "kills INTEGER DEFAULT 0," +
                                        "deaths INTEGER DEFAULT 0," +
                                        "coins INTEGER DEFAULT 0," +
                                        "tokens INTEGER DEFAULT 0," +
                                        "elo INTEGER DEFAULT 0," +
                                        "kit_elos TEXT DEFAULT ''," +
                                        "elo_calibrated INTEGER DEFAULT 0," +
                                        "rank TEXT DEFAULT 'DEFAULT'," +
                                        "clan TEXT DEFAULT ''," +
                                        "total_play_time LONG DEFAULT 0," +
                                        "monthly_play_time LONG DEFAULT 0," +
                                        "last_attendance_time LONG DEFAULT 0," +
                                        "periodic_kills INTEGER DEFAULT 0," +
                                        "last_periodic_reset LONG DEFAULT 0," +
                                        "completed_quests TEXT DEFAULT ''," +
                                        "completed_periodic_quests TEXT DEFAULT ''," +
                                        "current_killstreak INTEGER DEFAULT 0," +
                                        "best_killstreak INTEGER DEFAULT 0," +
                                        "current_win_streak INTEGER DEFAULT 0," +
                                        "best_win_streak INTEGER DEFAULT 0," +
                                        "total_wins INTEGER DEFAULT 0," +
                                        "duel_wins INTEGER DEFAULT 0," +
                                        "duel_losses INTEGER DEFAULT 0," +
                                        "duel_win_streak INTEGER DEFAULT 0," +
                                        "best_duel_win_streak INTEGER DEFAULT 0," +
                                        "cosmetics TEXT DEFAULT ''," +
                                        "equipped_cosmetics TEXT DEFAULT ''," +
                                        "first_join INTEGER DEFAULT 1," + // 1:1 Parity: First join flag
                                        "emergency_enabled INTEGER DEFAULT 1," +
                                        "only_same_kit INTEGER DEFAULT 1" +
                                        ")");

                        // Add columns if they don't exist
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN emergency_enabled INTEGER DEFAULT 1"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN only_same_kit INTEGER DEFAULT 1"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN show_tier INTEGER DEFAULT 1"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN show_guild INTEGER DEFAULT 0"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN kit_elos TEXT DEFAULT ''"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE player_stats ADD COLUMN elo_calibrated INTEGER DEFAULT 0"); } catch (SQLException ignore) {}
                        
                        // Add guild stats columns if they don't exist
                        try { stmt.execute("ALTER TABLE guilds ADD COLUMN kills INTEGER DEFAULT 0"); } catch (SQLException ignore) {}
                        try { stmt.execute("ALTER TABLE guilds ADD COLUMN deaths INTEGER DEFAULT 0"); } catch (SQLException ignore) {}

                        // Guilds table
                        stmt.execute("CREATE TABLE IF NOT EXISTS guilds (" +
                                        "name TEXT PRIMARY KEY," +
                                        "owner_uuid TEXT NOT NULL," +
                                        "color TEXT DEFAULT 'WHITE'," +
                                        "kills INTEGER DEFAULT 0," +
                                        "deaths INTEGER DEFAULT 0," +
                                        "created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP" +
                                        ")");

                        // Guild members table
                        stmt.execute("CREATE TABLE IF NOT EXISTS guild_members (" +
                                        "guild_name TEXT," +
                                        "player_uuid TEXT PRIMARY KEY," +
                                        "FOREIGN KEY(guild_name) REFERENCES guilds(name) ON DELETE CASCADE" +
                                        ")");

                        // Guild admins table
                        stmt.execute("CREATE TABLE IF NOT EXISTS guild_admins (" +
                                        "guild_name TEXT," +
                                        "player_uuid TEXT PRIMARY KEY," +
                                        "FOREIGN KEY(guild_name) REFERENCES guilds(name) ON DELETE CASCADE" +
                                        ")");

                        // Guild allies table
                        stmt.execute("CREATE TABLE IF NOT EXISTS guild_allies (" +
                                        "guild1 TEXT," +
                                        "guild2 TEXT," +
                                        "PRIMARY KEY(guild1, guild2)," +
                                        "FOREIGN KEY(guild1) REFERENCES guilds(name) ON DELETE CASCADE," +
                                        "FOREIGN KEY(guild2) REFERENCES guilds(name) ON DELETE CASCADE" +
                                        ")");

                        // Friends table
                        stmt.execute("CREATE TABLE IF NOT EXISTS friends (" +
                                        "player_uuid TEXT," +
                                        "friend_uuid TEXT," +
                                        "status TEXT," + // 'FRIEND', 'PENDING'
                                        "PRIMARY KEY(player_uuid, friend_uuid)" +
                                        ")");

                        // Ban/Mute data table
                        stmt.execute("CREATE TABLE IF NOT EXISTS ban_data (" +
                                        "uuid TEXT PRIMARY KEY," +
                                        "ban_expiry LONG," +
                                        "ban_reason TEXT," +
                                        "mute_expiry LONG," +
                                        "mute_reason TEXT," +
                                        "disconnect_count INTEGER DEFAULT 0" +
                                        ")");

                        // IP Bans table
                        stmt.execute("CREATE TABLE IF NOT EXISTS ip_bans (" +
                                        "ip TEXT PRIMARY KEY," +
                                        "ban_expiry LONG," +
                                        "ban_reason TEXT" +
                                        ")");

                        // Kit layouts table
                        stmt.execute("CREATE TABLE IF NOT EXISTS kit_layouts (" +
                                        "uuid TEXT," +
                                        "kit_name TEXT," +
                                        "layout TEXT," + // JSON or CSV: "slot:material,slot:material"
                                        "PRIMARY KEY(uuid, kit_name)" +
                                        ")");

                        // Blocks table
                        stmt.execute("CREATE TABLE IF NOT EXISTS blocks (" +
                                        "blocker_uuid TEXT," +
                                        "blocked_uuid TEXT," +
                                        "PRIMARY KEY(blocker_uuid, blocked_uuid)" +
                                        ")");

                        // Kill messages table
                        stmt.execute("CREATE TABLE IF NOT EXISTS kill_messages (" +
                                        "player_uuid TEXT PRIMARY KEY," +
                                        "style TEXT NOT NULL" +
                                        ")");

                } catch (SQLException e) {
                        e.printStackTrace();
                }
        }

        public Connection getConnection() throws SQLException {
                return dataSource.getConnection();
        }

        public java.util.concurrent.ExecutorService getExecutor() {
                return dbExecutor;
        }

        public void close() {
                if (dataSource != null) {
                        dataSource.close();
                }
        }
}
