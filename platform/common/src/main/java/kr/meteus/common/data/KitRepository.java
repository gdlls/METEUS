package kr.meteus.common.data;

import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.HashMap;
import java.util.Map;
import java.util.TreeMap;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Kit layouts (where each kit item goes in a player's inventory) and custom kits (vanilla kit editor). */
public final class KitRepository {
    private final Database db;

    public KitRepository(Database db) {
        this.db = db;
    }

    /** kit id -> (original slot -> chosen slot); slot 36 is the off hand. */
    public CompletableFuture<Map<String, Map<Integer, Integer>>> layouts(UUID uuid) {
        return db.query(c -> {
            Map<String, Map<Integer, Integer>> map = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT kit, layout FROM kit_layout WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) map.put(rs.getString(1), decode(rs.getBytes(2)));
                }
            }
            return map;
        });
    }

    public CompletableFuture<Void> saveLayout(UUID uuid, String kit, Map<Integer, Integer> layout) {
        return db.query(c -> {
            if (layout.isEmpty()) {
                try (PreparedStatement ps = c.prepareStatement("DELETE FROM kit_layout WHERE uuid = ? AND kit = ?")) {
                    ps.setObject(1, uuid);
                    ps.setString(2, kit);
                    ps.executeUpdate();
                }
                return null;
            }
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO kit_layout (uuid, kit, layout) VALUES (?, ?, ?)
                    ON CONFLICT (uuid, kit) DO UPDATE SET layout = excluded.layout""")) {
                ps.setObject(1, uuid);
                ps.setString(2, kit);
                ps.setBytes(3, encode(layout));
                ps.executeUpdate();
            }
            return null;
        });
    }

    /** Pairs of (original, chosen) slot bytes, sorted by original slot. */
    static byte[] encode(Map<Integer, Integer> layout) {
        TreeMap<Integer, Integer> sorted = new TreeMap<>(layout);
        byte[] bytes = new byte[sorted.size() * 2];
        int i = 0;
        for (var e : sorted.entrySet()) {
            bytes[i++] = (byte) (int) e.getKey();
            bytes[i++] = (byte) (int) e.getValue();
        }
        return bytes;
    }

    static Map<Integer, Integer> decode(byte[] bytes) {
        Map<Integer, Integer> map = new HashMap<>();
        for (int i = 0; i + 1 < bytes.length; i += 2) map.put((int) bytes[i], (int) bytes[i + 1]);
        return map;
    }

    // ---- custom kits (vanilla kit editor) --------------------------------------------------------

    public record CustomKit(int slot, String name, byte[] contents) {}

    public CompletableFuture<Map<Integer, CustomKit>> customKits(UUID uuid) {
        return db.query(c -> {
            Map<Integer, CustomKit> map = new TreeMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT slot, name, contents FROM custom_kit WHERE uuid = ? ORDER BY slot")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) map.put(rs.getInt(1), new CustomKit(rs.getInt(1), rs.getString(2), rs.getBytes(3)));
                }
            }
            return map;
        });
    }

    public CompletableFuture<Void> saveCustomKit(UUID uuid, CustomKit kit) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO custom_kit (uuid, slot, name, contents, updated_at) VALUES (?, ?, ?, ?, now())
                    ON CONFLICT (uuid, slot) DO UPDATE SET name = excluded.name, contents = excluded.contents, updated_at = now()""")) {
                ps.setObject(1, uuid);
                ps.setInt(2, kit.slot());
                ps.setString(3, kit.name());
                ps.setBytes(4, kit.contents());
                ps.executeUpdate();
            }
            return null;
        });
    }

    public CompletableFuture<Boolean> deleteCustomKit(UUID uuid, int slot) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("DELETE FROM custom_kit WHERE uuid = ? AND slot = ?")) {
                ps.setObject(1, uuid);
                ps.setInt(2, slot);
                return ps.executeUpdate() > 0;
            }
        });
    }
}
