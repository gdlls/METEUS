package org.qoneq.minestom.manager;

import org.qoneq.minestom.database.DatabaseManager;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class RankingManager {
    private final DatabaseManager databaseManager;
    private final Map<String, List<RankingEntry>> caches = new ConcurrentHashMap<>();
    private volatile long lastUpdate = 0;
    private static final long CACHE_DURATION = 300000; // 5 minutes
    // 3-6: in-flight flag. 동시에 refresh 요청이 와도 한 번만 DB 쿼리.
    private final java.util.concurrent.atomic.AtomicBoolean refreshInFlight =
            new java.util.concurrent.atomic.AtomicBoolean(false);

    public RankingManager(DatabaseManager databaseManager) {
        this.databaseManager = databaseManager;
    }

    public List<RankingEntry> getCachedRanking(String key) {
        refreshRankings();
        return caches.get(key);
    }

    public static class RankingEntry {
        private final String name;
        private final long value;
        private final String formattedValue;

        public RankingEntry(String name, long value, String formattedValue) {
            this.name = name;
            this.value = value;
            this.formattedValue = formattedValue;
        }

        public String getName() {
            return name;
        }

        public long getValue() {
            return value;
        }

        public String getFormattedValue() {
            return formattedValue;
        }
    }

    private static final List<String> ALLOWED_COLUMNS = Arrays.asList("kills", "deaths", "total_play_time", "elo");

    public void refreshRankings() {
        if (System.currentTimeMillis() - lastUpdate < CACHE_DURATION && !caches.isEmpty()) {
            return;
        }
        // 3-6: 이미 in-flight면 skip. 같은 5분 window에 동시 다발 호출되어도
        // DB 쿼리는 1번만.
        if (!refreshInFlight.compareAndSet(false, true)) {
            return;
        }

        databaseManager.getExecutor().execute(() -> {
            try {
                Map<String, List<RankingEntry>> newCaches = new HashMap<>();
                newCaches.put("KILLS", fetchRanking("kills", "%d 킬"));
                newCaches.put("DEATHS", fetchRanking("deaths", "%d 데스"));
                newCaches.put("KD", fetchKDRanking());
                newCaches.put("PLAYTIME", fetchRanking("total_play_time", val -> (val / (1000 * 60 * 60)) + " 시간"));
                newCaches.put("GUILD", fetchGuildRanking());
                newCaches.put("ELO", fetchRanking("elo", "%d 점"));

                // 3-6: 원자성. caches 갱신 + lastUpdate 갱신을 synchronized로 묶음.
                // putAll이 진행되는 동안 다른 스레드가 getCachedRanking으로
                // partial cache를 읽을 수 있는 window 차단.
                synchronized (caches) {
                    caches.putAll(newCaches);
                    lastUpdate = System.currentTimeMillis();
                }
            } finally {
                refreshInFlight.set(false);
            }
        });
    }

    private List<RankingEntry> fetchRanking(String column, String format) {
        return fetchRanking(column, val -> String.format(format, val));
    }

    private List<RankingEntry> fetchRanking(String column, java.util.function.Function<Long, String> formatter) {
        if (!ALLOWED_COLUMNS.contains(column)) {
            return Collections.emptyList();
        }
        List<RankingEntry> list = new ArrayList<>();
        String sql = "SELECT name, " + column + " FROM player_stats ORDER BY " + column + " DESC LIMIT 10";

        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(sql);
                ResultSet rs = ps.executeQuery()) {

            while (rs.next()) {
                String name = rs.getString("name");
                long value = rs.getLong(column);
                list.add(new RankingEntry(name, value, formatter.apply(value)));
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return list;
    }

    private List<RankingEntry> fetchKDRanking() {
        List<RankingEntry> list = new ArrayList<>();
        // KD is kills / deaths. Handle division by zero by assuming death=1 if 0.
        String sql = "SELECT name, kills, deaths, " +
                "CASE WHEN deaths = 0 THEN CAST(kills AS REAL) ELSE CAST(kills AS REAL) / deaths END as kd " +
                "FROM player_stats ORDER BY kd DESC LIMIT 10";

        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(sql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String name = rs.getString("name");
                double kd = rs.getDouble("kd");
                list.add(new RankingEntry(name, (long) (kd * 100), String.format("%.2f", kd)));
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return list;
    }

    private List<RankingEntry> fetchGuildRanking() {
        List<RankingEntry> list = new ArrayList<>();
        // Sum of kills of all members in the guild
        String sql = "SELECT clan, SUM(kills) as total_kills FROM player_stats " +
                "WHERE clan IS NOT NULL AND clan != '' " +
                "GROUP BY clan ORDER BY total_kills DESC LIMIT 10";

        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(sql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String clan = rs.getString("clan");
                long totalKills = rs.getLong("total_kills");
                list.add(new RankingEntry(clan, totalKills, totalKills + " 킬 (합계)"));
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return list;
    }

    public List<RankingEntry> getRanking(String category) {
        refreshRankings();
        return caches.getOrDefault(category, Collections.emptyList());
    }
}
