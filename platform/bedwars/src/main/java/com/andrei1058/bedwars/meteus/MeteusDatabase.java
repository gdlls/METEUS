package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.database.Database;
import com.andrei1058.bedwars.shop.quickbuy.QuickBuyElement;
import com.andrei1058.bedwars.stats.PlayerStats;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicReference;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.data.StatsRepository.Counter;
import kr.meteus.common.data.StatsRepository.Op;
import kr.meteus.common.db.Database.Work;
import kr.meteus.core.MeteusCore;

/**
 * METEUS: BedWars data in the network's PostgreSQL. Totals are counters of mode {@code bedwars}
 * written as increments since the last save (several BedWars servers can share a player, as the
 * PostgreSQL store did), quick buy and levels in their own tables (V002). BedWars calls these from
 * its async tasks and pre-login, so they wait for the database.
 */
public final class MeteusDatabase implements Database {
    public static final String MODE = "bedwars";
    /** Order of {@link PlayerStats#counters()}. */
    private static final String[] COUNTERS = {"wins", "kills", "final_kills", "losses", "deaths", "final_deaths", "beds_destroyed", "games_played"};

    private static <T> T run(Work<T> work) {
        return MeteusCore.get().database().query(work).join();
    }

    @Override
    public void init() {
    }

    @Override
    public boolean hasStats(UUID uuid) {
        return run(c -> {
            try (PreparedStatement ps = c.prepareStatement("SELECT 1 FROM stat_counter WHERE uuid = ? AND mode = ? LIMIT 1")) {
                ps.setObject(1, uuid);
                ps.setString(2, MODE);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next();
                }
            }
        });
    }

    @Override
    public void saveStats(PlayerStats stats) {
        AtomicReference<int[]> persisted = stats.getPersisted();
        synchronized (persisted) {
            int[] totals = stats.counters();
            int[] base = persisted.get() == null ? new int[totals.length] : persisted.get();
            List<Counter> counters = new ArrayList<>();
            for (int i = 0; i < totals.length; i++) {
                if (totals[i] != base[i]) counters.add(new Counter(MODE, COUNTERS[i], Op.ADD, totals[i] - base[i]));
            }
            if (stats.getFirstPlay() != null) counters.add(new Counter(MODE, "first_play", Op.MIN, stats.getFirstPlay().getEpochSecond()));
            if (stats.getLastPlay() != null) counters.add(new Counter(MODE, "last_play", Op.MAX, stats.getLastPlay().getEpochSecond()));
            if (counters.isEmpty()) return;
            MeteusCore.get().stats().apply(stats.getUuid(), counters).join();
            persisted.set(totals);
        }
    }

    @Override
    public PlayerStats fetchStats(UUID uuid) {
        PlayerStats stats = new PlayerStats(uuid);
        Map<String, Long> c = MeteusCore.get().stats().counters(uuid, MODE).join();
        stats.setWins(c.getOrDefault("wins", 0L).intValue());
        stats.setKills(c.getOrDefault("kills", 0L).intValue());
        stats.setFinalKills(c.getOrDefault("final_kills", 0L).intValue());
        stats.setLosses(c.getOrDefault("losses", 0L).intValue());
        stats.setDeaths(c.getOrDefault("deaths", 0L).intValue());
        stats.setFinalDeaths(c.getOrDefault("final_deaths", 0L).intValue());
        stats.setBedsDestroyed(c.getOrDefault("beds_destroyed", 0L).intValue());
        stats.setGamesPlayed(c.getOrDefault("games_played", 0L).intValue());
        if (c.containsKey("first_play")) stats.setFirstPlay(Instant.ofEpochSecond(c.get("first_play")));
        if (c.containsKey("last_play")) stats.setLastPlay(Instant.ofEpochSecond(c.get("last_play")));
        stats.getPersisted().set(stats.counters());
        return stats;
    }

    @Override
    @Deprecated
    public void setQuickBuySlot(UUID uuid, String shopPath, int slot) {
        HashMap<Integer, String> one = new HashMap<>();
        one.put(slot, shopPath);
        writeQuickBuy(uuid, one);
    }

    @Override
    public String getQuickBuySlots(UUID uuid, int slot) {
        return getQuickBuySlots(uuid, new int[] {slot}).getOrDefault(slot, "");
    }

    @Override
    public HashMap<Integer, String> getQuickBuySlots(UUID uuid, int[] slots) {
        HashMap<Integer, String> all = run(c -> {
            HashMap<Integer, String> map = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT slot, element FROM bw_quick_buy WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) map.put(rs.getInt(1), rs.getString(2));
                }
            }
            return map;
        });
        HashMap<Integer, String> result = new HashMap<>();
        for (int slot : slots) if (all.containsKey(slot)) result.put(slot, all.get(slot));
        return result;
    }

    @Override
    public boolean hasQuickBuy(UUID uuid) {
        return run(c -> {
            try (PreparedStatement ps = c.prepareStatement("SELECT 1 FROM bw_quick_buy WHERE uuid = ? LIMIT 1")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next();
                }
            }
        });
    }

    @Override
    public int getColumn(UUID player, String column) {
        String stat = switch (column) {
            case "looses" -> "losses";
            default -> column;
        };
        Map<String, Long> c = MeteusCore.get().stats().counters(player, MODE).join();
        return c.getOrDefault(stat, 0L).intValue();
    }

    @Override
    public Object[] getLevelData(UUID uuid) {
        return run(c -> {
            try (PreparedStatement ps = c.prepareStatement("SELECT level, xp, name, next_cost FROM bw_level WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    if (rs.next()) return new Object[] {rs.getInt(1), rs.getInt(2), rs.getString(3) == null ? "" : rs.getString(3), rs.getInt(4)};
                }
            }
            return new Object[] {1, 0, "", 0};
        });
    }

    @Override
    public void setLevelData(UUID uuid, int level, int xp, String displayName, int nextCost) {
        run(c -> {
            String sql = displayName == null
                ? "INSERT INTO bw_level (uuid, level, xp) VALUES (?, ?, ?) ON CONFLICT (uuid) DO UPDATE SET level = excluded.level, xp = excluded.xp"
                : "INSERT INTO bw_level (uuid, level, xp, name, next_cost) VALUES (?, ?, ?, ?, ?) ON CONFLICT (uuid) DO UPDATE SET "
                    + "level = excluded.level, xp = excluded.xp, name = excluded.name, next_cost = excluded.next_cost";
            try (PreparedStatement ps = c.prepareStatement(sql)) {
                ps.setObject(1, uuid);
                ps.setInt(2, level);
                ps.setInt(3, xp);
                if (displayName != null) {
                    ps.setString(4, displayName);
                    ps.setInt(5, nextCost);
                }
                ps.executeUpdate();
            }
            return null;
        });
    }

    /** One language on this network (Korean, served as BedWars' default language file). */
    @Override
    public void setLanguage(UUID player, String iso) {
    }

    @Override
    public String getLanguage(UUID player) {
        return Language.getDefaultLanguage().getIso();
    }

    @Override
    public void pushQuickBuyChanges(HashMap<Integer, String> updateSlots, UUID uuid, List<QuickBuyElement> elements) {
        if (updateSlots.isEmpty()) return;
        if (!hasQuickBuy(uuid)) {
            // A first save stores the whole default layout (as the SQL stores did).
            for (QuickBuyElement element : elements) {
                updateSlots.putIfAbsent(element.getSlot(), element.getCategoryContent().getIdentifier());
            }
        }
        writeQuickBuy(uuid, updateSlots);
    }

    private static void writeQuickBuy(UUID uuid, Map<Integer, String> slots) {
        run(c -> {
            try (PreparedStatement del = c.prepareStatement("DELETE FROM bw_quick_buy WHERE uuid = ? AND slot = ?");
                 PreparedStatement put = c.prepareStatement("INSERT INTO bw_quick_buy (uuid, slot, element) VALUES (?, ?, ?) "
                     + "ON CONFLICT (uuid, slot) DO UPDATE SET element = excluded.element")) {
                for (Map.Entry<Integer, String> e : slots.entrySet()) {
                    String element = e.getValue() == null ? "" : e.getValue().trim();
                    if (element.isEmpty()) {
                        del.setObject(1, uuid);
                        del.setInt(2, e.getKey());
                        del.executeUpdate();
                    } else {
                        put.setObject(1, uuid);
                        put.setInt(2, e.getKey());
                        put.setString(3, element);
                        put.executeUpdate();
                    }
                }
            }
            return null;
        });
    }
}
