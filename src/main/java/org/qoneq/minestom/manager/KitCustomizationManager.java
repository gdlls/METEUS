package org.qoneq.minestom.manager;

import net.minestom.server.entity.Player;
import net.minestom.server.item.Material;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.kit.PVPKit;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class KitCustomizationManager {
    private final DatabaseManager db;
    // UUID -> KitName -> OriginalIndex -> CustomSlot
    private final Map<UUID, Map<String, Map<Integer, Integer>>> savedLayouts = new ConcurrentHashMap<>();
    private final Map<UUID, PVPKit> editingKit = new ConcurrentHashMap<>();
    private final Map<UUID, Object> editingParent = new ConcurrentHashMap<>();

    public void onDisconnect(Player player) {
        UUID uuid = player.getUuid();
        editingKit.remove(uuid);
        editingParent.remove(uuid);
    }
    private final java.util.concurrent.ExecutorService dbExecutor;

    public KitCustomizationManager(DatabaseManager db) {
        this.db = db;
        this.dbExecutor = db.getExecutor();
    }

    public void setEditingKit(Player player, PVPKit kit) {
        editingKit.put(player.getUuid(), kit);
    }

    public void setEditingKit(Player player, PVPKit kit, Object parent) {
        editingKit.put(player.getUuid(), kit);
        if (parent != null) editingParent.put(player.getUuid(), parent);
        else editingParent.remove(player.getUuid());
    }

    public PVPKit getEditingKit(Player player) {
        return editingKit.get(player.getUuid());
    }

    public Object getEditingParent(Player player) {
        return editingParent.get(player.getUuid());
    }

    public void clearEditingKit(Player player) {
        editingKit.remove(player.getUuid());
        editingParent.remove(player.getUuid());
    }

    public void clearLayout(UUID uuid, PVPKit kit) {
        Map<String, Map<Integer, Integer>> userLayouts = savedLayouts.get(uuid);
        if (userLayouts != null)
            userLayouts.remove(kit.name());
    }

    public void saveLayout(Player player, PVPKit kit, Map<Integer, Integer> layout) {
        saveLayoutInternal(player.getUuid(), kit, layout);
        player.sendMessage("§a킷 커스터마이징이 저장되었습니다!");
    }

    public void saveLayoutSilent(Player player, PVPKit kit, Map<Integer, Integer> layout) {
        dbExecutor.execute(() -> saveLayoutInternal(player.getUuid(), kit, layout));
    }

    private void saveLayoutInternal(UUID uuid, PVPKit kit, Map<Integer, Integer> layout) {
        savedLayouts.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>()).put(kit.name(), layout);

        // Serialize to string: "origIndex:customSlot,origIndex:customSlot"
        StringBuilder sb = new StringBuilder();
        layout.forEach((origIdx, customSlot) -> {
            if (sb.length() > 0)
                sb.append(",");
            sb.append(origIdx).append(":").append(customSlot);
        });

        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "INSERT INTO kit_layouts (uuid, kit_name, layout) VALUES (?, ?, ?) " +
                                "ON CONFLICT(uuid, kit_name) DO UPDATE SET layout = excluded.layout")) {
            ps.setString(1, uuid.toString());
            ps.setString(2, kit.name());
            ps.setString(3, sb.toString());
            ps.executeUpdate();
        } catch (SQLException e) {
            throw new java.util.concurrent.CompletionException(
                    new IllegalStateException("Failed to load kit layouts for " + uuid, e));
        }
    }

    public Map<Integer, Integer> getLayout(UUID uuid, PVPKit kit) {
        Map<String, Map<Integer, Integer>> userLayouts = savedLayouts.get(uuid);
        if (userLayouts == null) {
            // Fallback load if not preloaded
            loadLayouts(uuid);
            userLayouts = savedLayouts.get(uuid);
        }
        return userLayouts != null ? userLayouts.get(kit.name()) : null;
    }

    public java.util.concurrent.CompletableFuture<Void> preloadLayouts(UUID uuid) {
        return java.util.concurrent.CompletableFuture.runAsync(() -> loadLayouts(uuid), dbExecutor);
    }

    private void loadLayouts(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn
                        .prepareStatement("SELECT kit_name, layout FROM kit_layouts WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            Map<String, Map<Integer, Integer>> userLayouts = new ConcurrentHashMap<>();
            while (rs.next()) {
                String kitName = rs.getString("kit_name");
                String layoutStr = rs.getString("layout");
                Map<Integer, Integer> layout = new HashMap<>();
                if (layoutStr != null && !layoutStr.isEmpty()) {
                    for (String entry : layoutStr.split(",")) {
                        String[] parts = entry.split(":", 2);
                        if (parts.length == 2) {
                            try {
                                int origIdx = Integer.parseInt(parts[0]);
                                int customSlot = Integer.parseInt(parts[1]);
                                layout.put(origIdx, customSlot);
                            } catch (Exception ignored) {
                            }
                        }
                    }
                }
                userLayouts.put(kitName, layout);
            }
            savedLayouts.put(uuid, userLayouts);
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void applyLayout(Player player, PVPKit kit, Map<Integer, net.minestom.server.item.ItemStack> items) {
        Map<Integer, Integer> layout = getLayout(player.getUuid(), kit);
        if (layout == null || layout.isEmpty()) {
            // Apply default layout
            items.forEach((slot, item) -> player.getInventory().setItemStack(slot, item));
            return;
        }

        // Clear current inventory (slots 0-35)
        for (int i = 0; i < 36; i++) {
            player.getInventory().setItemStack(i, net.minestom.server.item.ItemStack.AIR);
        }

        // Apply saved slots (Original Index -> Custom Slot)
        layout.forEach((origIdx, customSlot) -> {
            net.minestom.server.item.ItemStack item = items.get(origIdx);
            if (item != null && customSlot < 36) {
                player.getInventory().setItemStack(customSlot, item);
                items.remove(origIdx); // Mark as placed
            }
        });

        // Place remaining items (those not in the saved mapping) in first available
        // slots
        int nextSlot = 0;
        for (net.minestom.server.item.ItemStack item : items.values()) {
            while (nextSlot < 36 && !player.getInventory().getItemStack(nextSlot).isAir()) {
                nextSlot++;
            }
            if (nextSlot < 36) {
                player.getInventory().setItemStack(nextSlot, item);
            }
        }
    }
}
