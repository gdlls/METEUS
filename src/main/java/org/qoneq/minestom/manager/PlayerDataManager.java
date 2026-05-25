package org.qoneq.minestom.manager;

import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;
import net.minestom.server.MinecraftServer;
import java.sql.*;
import java.time.Duration;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.stream.Collectors;

/**
 * Optimized PlayerDataManager with efficient caching and async operations.
 */
public class PlayerDataManager {
    private final DatabaseManager db;
    private final Map<UUID, PlayerStats> cache = new ConcurrentHashMap<>();
    
    // Java 21+ Virtual Threads for high-concurrency DB operations
    private final java.util.concurrent.ExecutorService dbExecutor = java.util.concurrent.Executors.newVirtualThreadPerTaskExecutor();
    private KitCustomizationManager kitCustomizationManager;
    
    // Batch write queue to reduce DB I/O - flush every 5 seconds
    private final ConcurrentLinkedQueue<UUID> pendingSaves = new ConcurrentLinkedQueue<>();
    private boolean batchSchedulerStarted = false;

    public PlayerDataManager(DatabaseManager db) {
        this.db = db;
    }

    public KitCustomizationManager getKitCustomizationManager() {
        if (kitCustomizationManager == null) {
            kitCustomizationManager = new KitCustomizationManager(db);
        }
        return kitCustomizationManager;
    }

    /**
     * Retrieves stats from cache. Never blocks. 
     * If not found, returns a dummy object to prevent NPEs while preloading in background.
     */
    public PlayerStats getStats(UUID uuid) {
        PlayerStats stats = cache.get(uuid);
        if (stats == null) {
            // High-Performance Fallback: Return a placeholder and trigger background load
            stats = new PlayerStats();
            stats.setUuid(uuid);
            cache.put(uuid, stats);
            preloadStats(uuid);
        }
        return stats;
    }

    public java.util.concurrent.CompletableFuture<PlayerStats> preloadStats(UUID uuid) {
        return java.util.concurrent.CompletableFuture.supplyAsync(() -> {
            PlayerStats stats = loadFromDb(uuid);
            cache.put(uuid, stats);
            return stats;
        }, dbExecutor);
    }

    public Rank getPlayerRank(UUID uuid) {
        return getStats(uuid).getRank();
    }

    public void setPlayerRank(UUID uuid, Rank rank) {
        getStats(uuid).setRank(rank);
    }

    public java.util.concurrent.CompletableFuture<UUID> getUuidByName(String name) {
        return java.util.concurrent.CompletableFuture.supplyAsync(() -> {
            try (Connection conn = db.getConnection();
                    PreparedStatement ps = conn.prepareStatement("SELECT uuid FROM player_stats WHERE name = ? COLLATE NOCASE")) {
                ps.setString(1, name);
                ResultSet rs = ps.executeQuery();
                if (rs.next()) {
                    return UUID.fromString(rs.getString("uuid"));
                }
            } catch (SQLException e) {
                e.printStackTrace();
            }
            return null;
        }, dbExecutor);
    }

    private PlayerStats loadFromDb(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT * FROM player_stats WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();

            PlayerStats stats = new PlayerStats();
            stats.setUuid(uuid);

            if (rs.next()) {
                stats.setName(rs.getString("name"));
                stats.setKills(rs.getInt("kills"));
                stats.setDeaths(rs.getInt("deaths"));
                stats.setCoins(rs.getInt("coins"));
                stats.setTokens(rs.getInt("tokens"));
                stats.setElo(rs.getInt("elo"));
                try { stats.deserializeKitElos(rs.getString("kit_elos")); } catch (SQLException ignore) {}
                boolean eloCalibrated = false;
                try { eloCalibrated = rs.getInt("elo_calibrated") == 1; } catch (SQLException ignore) {}
                try { stats.setShowTier(rs.getInt("show_tier") == 1); } catch (SQLException ignore) {}
                try { stats.setShowGuild(rs.getInt("show_guild") == 1); } catch (SQLException ignore) {}
                
                String rankStr = rs.getString("rank");
                if (rankStr != null) {
                    try { stats.setRank(Rank.valueOf(rankStr)); } catch (Exception ignored) {}
                }
                
                stats.setClan(rs.getString("clan"));
                stats.setTotalPlayTime(rs.getLong("total_play_time"));
                stats.setMonthlyPlayTime(rs.getLong("monthly_play_time"));
                stats.setLastAttendanceTime(rs.getLong("last_attendance_time"));
                stats.setPeriodicKills(rs.getInt("periodic_kills"));
                stats.setLastPeriodicReset(rs.getLong("last_periodic_reset"));
                stats.setCurrentKillstreak(rs.getInt("current_killstreak"));
                stats.setBestKillstreak(rs.getInt("best_killstreak"));
                stats.setCurrentWinStreak(rs.getInt("current_win_streak"));
                stats.setBestWinStreak(rs.getInt("best_win_streak"));
                stats.setTotalWins(rs.getInt("total_wins"));
                stats.setDuelWins(rs.getInt("duel_wins"));
                stats.setDuelLosses(rs.getInt("duel_losses"));
                stats.setDuelWinStreak(rs.getInt("duel_win_streak"));
                stats.setBestDuelWinStreak(rs.getInt("best_duel_win_streak"));
                stats.setFirstJoin(rs.getInt("first_join") == 1);
                
                try { stats.setEmergencyEnabled(rs.getInt("emergency_enabled") == 1); } catch (SQLException ignore) {}
                try { stats.setOnlySeeSameKit(rs.getInt("only_same_kit") == 1); } catch (SQLException ignore) {}

                // Load owned cosmetics
                String cosmetics = rs.getString("cosmetics");
                if (cosmetics != null && !cosmetics.isEmpty()) {
                    for (String name : cosmetics.split(",")) {
                        try { stats.getCosmetics().addCosmetic(org.qoneq.minestom.cosmetic.Cosmetic.valueOf(name)); } catch (Exception ignored) {}
                    }
                }

                // Load equipped cosmetics
                String equipped = rs.getString("equipped_cosmetics");
                if (equipped != null && !equipped.isEmpty()) {
                    for (String entry : equipped.split(",")) {
                        try {
                            String[] split = entry.split(":");
                            org.qoneq.minestom.cosmetic.CosmeticType type = org.qoneq.minestom.cosmetic.CosmeticType.valueOf(split[0]);
                            org.qoneq.minestom.cosmetic.Cosmetic cosmetic = org.qoneq.minestom.cosmetic.Cosmetic.valueOf(split[1]);
                            stats.getCosmetics().equip(cosmetic);
                        } catch (Exception ignored) {}
                    }
                }

                String quests = rs.getString("completed_quests");
                if (quests != null && !quests.isEmpty()) {
                    stats.setCompletedQuests(new HashSet<>(Arrays.asList(quests.split(","))));
                }
                String pQuests = rs.getString("completed_periodic_quests");
                if (pQuests != null && !pQuests.isEmpty()) {
                    stats.setCompletedPeriodicQuests(new HashSet<>(Arrays.asList(pQuests.split(","))));
                }

                if (!eloCalibrated) {
                    stats.calibrateInitialKitElosFromStats();
                } else {
                    stats.setEloCalibrated(true);
                }
            }
            return stats;
        } catch (SQLException e) {
            return new PlayerStats();
        }
    }

    public void save(UUID uuid) {
        PlayerStats stats = cache.get(uuid);
        if (stats != null && stats.isDirty()) {
            saveStats(stats);
        }
    }

    public void saveStats(PlayerStats stats) {
        if (!stats.isDirty()) return;
        // Add to batch queue instead of immediate write
        pendingSaves.add(stats.getUuid());
        
        // Start batch scheduler on first save
        if (!batchSchedulerStarted) {
            batchSchedulerStarted = true;
            startBatchScheduler();
        }
    }
    
    private void startBatchScheduler() {
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            flushBatch();
        }).repeat(Duration.ofSeconds(5)).schedule();
    }
    
    private void flushBatch() {
        if (pendingSaves.isEmpty()) return;
        
        // Collect all dirty stats
        Set<UUID> toSave = new HashSet<>();
        UUID uuid;
        while ((uuid = pendingSaves.poll()) != null) {
            toSave.add(uuid);
        }
        
        if (toSave.isEmpty()) return;
        
        // Save in batch
        dbExecutor.execute(() -> {
            for (UUID id : toSave) {
                PlayerStats stats = cache.get(id);
                if (stats != null && stats.isDirty()) {
                    saveStatsInternal(stats);
                    stats.clearDirty();
                }
            }
        });
    }
    
    // Immediate save for critical operations (e.g., on disconnect)
    public void saveImmediate(UUID uuid) {
        PlayerStats stats = cache.get(uuid);
        if (stats != null && stats.isDirty()) {
            dbExecutor.execute(() -> {
                saveStatsInternal(stats);
                stats.clearDirty();
            });
            // Remove from pending queue to avoid double save
            pendingSaves.remove(uuid);
        }
    }

    private void saveStatsInternal(PlayerStats stats) {
        UUID uuid = stats.getUuid();
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "INSERT INTO player_stats (uuid, name, kills, deaths, coins, tokens, elo, kit_elos, elo_calibrated, rank, clan, total_play_time, monthly_play_time, "
                                + "last_attendance_time, periodic_kills, last_periodic_reset, completed_quests, completed_periodic_quests, "
                                + "current_killstreak, best_killstreak, current_win_streak, best_win_streak, total_wins, duel_wins, duel_losses, "
                                + "duel_win_streak, best_duel_win_streak, cosmetics, equipped_cosmetics, first_join, emergency_enabled, only_same_kit, show_tier, show_guild) " 
                                + "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) "
                                + "ON CONFLICT(uuid) DO UPDATE SET name=excluded.name, kills=excluded.kills, deaths=excluded.deaths, coins=excluded.coins, "
                                + "tokens=excluded.tokens, elo=excluded.elo, kit_elos=excluded.kit_elos, elo_calibrated=excluded.elo_calibrated, rank=excluded.rank, clan=excluded.clan, " 
                                + "total_play_time=excluded.total_play_time, monthly_play_time=excluded.monthly_play_time, "
                                + "last_attendance_time=excluded.last_attendance_time, periodic_kills=excluded.periodic_kills, "
                                + "last_periodic_reset=excluded.last_periodic_reset, completed_quests=excluded.completed_quests, "
                                + "completed_periodic_quests=excluded.completed_periodic_quests, current_killstreak=excluded.current_killstreak, "
                                + "best_killstreak=excluded.best_killstreak, current_win_streak=excluded.current_win_streak, "
                                + "best_win_streak=excluded.best_win_streak, total_wins=excluded.total_wins, duel_wins=excluded.duel_wins, "
                                + "duel_losses=excluded.duel_losses, duel_win_streak=excluded.duel_win_streak, " 
                                + "best_duel_win_streak=excluded.best_duel_win_streak, cosmetics=excluded.cosmetics, " 
                                + "equipped_cosmetics=excluded.equipped_cosmetics, first_join=excluded.first_join, " 
                                + "emergency_enabled=excluded.emergency_enabled, only_same_kit=excluded.only_same_kit, "
                                + "show_tier=excluded.show_tier, show_guild=excluded.show_guild")) {

            int i = 1;
            ps.setString(i++, uuid.toString());
            ps.setString(i++, stats.getName() != null ? stats.getName() : "Unknown");
            ps.setInt(i++, stats.getKills());
            ps.setInt(i++, stats.getDeaths());
            ps.setInt(i++, stats.getCoins());
            ps.setInt(i++, stats.getTokens());
            ps.setInt(i++, stats.getElo());
            ps.setString(i++, stats.serializeKitElos());
            ps.setInt(i++, stats.isEloCalibrated() ? 1 : 0);
            ps.setString(i++, stats.getRank().name());
            ps.setString(i++, stats.getClan());
            ps.setLong(i++, stats.getTotalPlayTime());
            ps.setLong(i++, stats.getMonthlyPlayTime());
            ps.setLong(i++, stats.getLastAttendanceTime());
            ps.setInt(i++, stats.getPeriodicKills());
            ps.setLong(i++, stats.getLastPeriodicReset());
            ps.setString(i++, String.join(",", stats.getCompletedQuests()));
            ps.setString(i++, String.join(",", stats.getCompletedPeriodicQuests()));
            ps.setInt(i++, stats.getCurrentKillstreak());
            ps.setInt(i++, stats.getBestKillstreak());
            ps.setInt(i++, stats.getCurrentWinStreak());
            ps.setInt(i++, stats.getBestWinStreak());
            ps.setInt(i++, stats.getTotalWins());
            ps.setInt(i++, stats.getDuelWins());
            ps.setInt(i++, stats.getDuelLosses());
            ps.setInt(i++, stats.getDuelWinStreak());
            ps.setInt(i++, stats.getBestDuelWinStreak());

            // Optimized Cosmetics serialization
            String cosmeticsStr = stats.getCosmetics().getOwnedCosmetics().stream()
                    .map(Enum::name).collect(Collectors.joining(","));
            ps.setString(i++, cosmeticsStr);

            StringBuilder equippedStr = new StringBuilder();
            for (org.qoneq.minestom.cosmetic.CosmeticType type : org.qoneq.minestom.cosmetic.CosmeticType.values()) {
                org.qoneq.minestom.cosmetic.Cosmetic equipped = stats.getCosmetics().getEquipped(type);
                if (equipped != null) {
                    if (equippedStr.length() > 0) equippedStr.append(",");
                    equippedStr.append(type.name()).append(":").append(equipped.name());
                }
            }
            ps.setString(i++, equippedStr.toString());
            ps.setInt(i++, stats.isFirstJoin() ? 1 : 0);
            ps.setInt(i++, stats.isEmergencyEnabled() ? 1 : 0);
            ps.setInt(i++, stats.isOnlySeeSameKit() ? 1 : 0);
            ps.setInt(i++, stats.isShowTier() ? 1 : 0);
            ps.setInt(i++, stats.isShowGuild() ? 1 : 0);

            ps.executeUpdate();
        } catch (SQLException e) {
            e.printStackTrace();
        }
    }

    public void saveAll() {
        if (cache.isEmpty()) return;
        // Flush batch immediately and then save all remaining
        flushBatch();
        
        List<UUID> keys = new ArrayList<>(cache.keySet());
        java.util.concurrent.CompletableFuture.runAsync(() -> {
            keys.forEach(uuid -> {
                PlayerStats stats = cache.get(uuid);
                if (stats != null && stats.isDirty()) {
                    saveStatsInternal(stats);
                    stats.clearDirty();
                }
            });
        }, dbExecutor);
    }

    public void unload(UUID uuid) {
        saveImmediate(uuid);
        cache.remove(uuid);
    }
    
    /**
     * Get top players by kit daily streak.
     * Returns list of "username:streak" strings.
     */
    public List<String> getTopKitStreaks(String kitName, int limit) {
        List<Map.Entry<String, Integer>> streaks = new ArrayList<>();
        
        for (PlayerStats stats : cache.values()) {
            int streak = stats.getKitDailyStreak(kitName);
            if (streak > 0 && stats.getName() != null) {
                streaks.add(new AbstractMap.SimpleEntry<>(stats.getName(), streak));
            }
        }
        
        // Sort by streak descending
        streaks.sort((a, b) -> b.getValue().compareTo(a.getValue()));
        
        // Return top N as "username:streak" format
        List<String> result = new ArrayList<>();
        for (int i = 0; i < Math.min(limit, streaks.size()); i++) {
            Map.Entry<String, Integer> entry = streaks.get(i);
            result.add(entry.getKey() + ":" + entry.getValue());
        }
        return result;
    }
}
