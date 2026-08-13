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
    // UUID -> CustomSlot -> ItemStack (Only for VANILLA or custom item kits)
    private final Map<UUID, Map<Integer, net.minestom.server.item.ItemStack>> savedCustomItems = new ConcurrentHashMap<>();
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
        savedCustomItems.remove(uuid);
    }

    public void saveLayout(Player player, PVPKit kit, Map<Integer, Integer> layout) {
        saveLayoutInternal(player.getUuid(), kit, layout);
        player.sendMessage("§a킷 커스터마이징이 저장되었습니다!");
    }

    public void saveLayoutSilent(Player player, PVPKit kit, Map<Integer, Integer> layout) {
        dbExecutor.execute(() -> saveLayoutInternal(player.getUuid(), kit, layout));
    }

    public void saveCustomItemsSilent(Player player, Map<Integer, net.minestom.server.item.ItemStack> items) {
        dbExecutor.execute(() -> saveCustomItemsInternal(player.getUuid(), PVPKit.VANILLA, items));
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

    private void saveCustomItemsInternal(UUID uuid, PVPKit kit, Map<Integer, net.minestom.server.item.ItemStack> items) {
        savedCustomItems.put(uuid, items);

        // Serialize to string: "V:slot:MATERIAL:amount,V:slot:MATERIAL:amount"
        StringBuilder sb = new StringBuilder();
        items.forEach((slot, item) -> {
            if (item == null || item.isAir()) return;
            if (sb.length() > 0) sb.append(",");
            sb.append("V:").append(slot).append(":").append(item.material().name()).append(":").append(item.amount());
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
        if (kit == PVPKit.VANILLA) {
            loadLayouts(uuid); // Ensure loaded
        }
        Map<String, Map<Integer, Integer>> userLayouts = savedLayouts.get(uuid);
        if (userLayouts == null) {
            // Fallback load if not preloaded
            loadLayouts(uuid);
            userLayouts = savedLayouts.get(uuid);
        }
        return userLayouts != null ? userLayouts.get(kit.name()) : null;
    }

    public Map<Integer, net.minestom.server.item.ItemStack> getCustomItems(UUID uuid, PVPKit kit) {
        if (kit != PVPKit.VANILLA) return null;
        if (!savedCustomItems.containsKey(uuid)) {
            loadLayouts(uuid);
        }
        return savedCustomItems.get(uuid);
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
                    if (layoutStr.startsWith("V:")) {
                        // Vanilla custom item layout
                        Map<Integer, net.minestom.server.item.ItemStack> customItems = new HashMap<>();
                        for (String entry : layoutStr.split(",")) {
                            String[] parts = entry.split(":");
                            if (parts.length == 4 && parts[0].equals("V")) {
                                try {
                                    int slot = Integer.parseInt(parts[1]);
                                    Material mat = Material.fromKey(parts[2]);
                                    int amount = Integer.parseInt(parts[3]);
                                    if (mat != null) {
                                        customItems.put(slot, PVPKit.getVanillaItemByMaterial(mat, amount));
                                    }
                                } catch (Exception ignored) {
                                }
                            }
                        }
                        savedCustomItems.put(uuid, customItems);
                        continue; // Skip putting to userLayouts (it will be empty for VANILLA)
                    } else {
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
                }
                userLayouts.put(kitName, layout);
            }
            savedLayouts.put(uuid, userLayouts);
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    /**
     * 레이아웃을 플레이어 인벤토리(0-35)와 오프핸드에 적용한다.
     * <p>오프핸드 아이템은 원본 인덱스 36으로 표현하고, 커스텀 슬롯 41 은 오프핸드를
     * 가리킨다. 즉 36→X 는 "오프핸드 아이템을 슬롯 X 로", Y→41 은 "아이템 Y 를
     * 오프핸드로" 이동한 것을 의미한다.</p>
     */
    public void applyLayout(Player player, PVPKit kit, Map<Integer, net.minestom.server.item.ItemStack> items) {
        if (kit == PVPKit.VANILLA) {
            Map<Integer, net.minestom.server.item.ItemStack> customItems = getCustomItems(player.getUuid(), kit);
            if (customItems != null && !customItems.isEmpty()) {
                // Clear current inventory (slots 0-35) and offhand
                for (int i = 0; i < 36; i++) {
                    player.getInventory().setItemStack(i, net.minestom.server.item.ItemStack.AIR);
                }
                player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, net.minestom.server.item.ItemStack.AIR);
                
                customItems.forEach((slot, item) -> {
                    if (slot == 41) { // 41 is the GUI offhand slot
                        player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, item);
                    } else if (slot >= 0 && slot < 36) {
                        player.getInventory().setItemStack(slot, item);
                    }
                });
                return;
            }
        }

        Map<Integer, Integer> layout = getLayout(player.getUuid(), kit);
        if (layout == null || layout.isEmpty()) {
            items.forEach((slot, item) -> {
                if (slot == 36) {
                    player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, item);
                } else if (slot >= 0 && slot < 36) {
                    player.getInventory().setItemStack(slot, item);
                }
            });
            return;
        }

        // Clear current inventory (slots 0-35) and offhand
        for (int i = 0; i < 36; i++) {
            player.getInventory().setItemStack(i, net.minestom.server.item.ItemStack.AIR);
        }
        player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, net.minestom.server.item.ItemStack.AIR);

        final boolean[] offhandTaken = { false };
        // Apply saved slots (Original Index -> Custom Slot; 41 = offhand)
        layout.forEach((origIdx, customSlot) -> {
            net.minestom.server.item.ItemStack item = items.get(origIdx);
            if (item == null) return;
            if (customSlot == 41) {
                player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, item);
                offhandTaken[0] = true;
            } else if (customSlot >= 0 && customSlot < 36) {
                player.getInventory().setItemStack(customSlot, item);
            }
            items.remove(origIdx); // Mark as placed
        });

        // Place remaining items in first available slots.
        // 오프핸드 아이템(36)은 다른 아이템이 오프핸드를 차지하지 않았다면 오프핸드로,
        // 차지했다면 인벤토리의 빈 슬롯으로 보낸다.
        int nextSlot = 0;
        for (Map.Entry<Integer, net.minestom.server.item.ItemStack> entry : items.entrySet()) {
            if (entry.getKey() == 36 && !offhandTaken[0]) {
                player.setEquipment(net.minestom.server.entity.EquipmentSlot.OFF_HAND, entry.getValue());
                continue;
            }
            while (nextSlot < 36 && !player.getInventory().getItemStack(nextSlot).isAir()) {
                nextSlot++;
            }
            if (nextSlot < 36) {
                player.getInventory().setItemStack(nextSlot, entry.getValue());
            }
        }
    }
}
