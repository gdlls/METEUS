package org.qoneq.minestom.manager;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * 5-9: Region manager with AABB (axis-aligned bounding box) + priority.
 * 기존 protectedBlocks(point set) 유지 + aabbRegions 추가.
 * isProtected는 둘 다 검사.
 */
public class RegionManager {
    // 기존 point-based (lobby 보호 등)
    private final Map<Instance, Set<Point>> protectedBlocks = new ConcurrentHashMap<>();

    // 5-9: AABB-based regions (lobby / arena / spawn 등)
    private final Map<UUID, AabbRegion> aabbRegions = new ConcurrentHashMap<>();
    private final Map<Instance, List<AabbRegion>> instanceRegions = new ConcurrentHashMap<>();
    private final AtomicInteger prioritySequence = new AtomicInteger(0);

    /**
     * 5-9: AABB region record. priority가 높을수록 우선.
     */
    public record AabbRegion(UUID id, String name, Instance instance,
                             int minX, int minY, int minZ,
                             int maxX, int maxY, int maxZ,
                             int priority) {
        public boolean contains(Point p) {
            int x = p.blockX();
            int y = p.blockY();
            int z = p.blockZ();
            return x >= minX && x <= maxX
                    && y >= minY && y <= maxY
                    && z >= minZ && z <= maxZ;
        }
    }

    /**
     * 5-9: 새 AABB region 등록. priority가 높을수록 우선.
     */
    public AabbRegion addAabbRegion(Instance instance, String name,
                                    int minX, int minY, int minZ,
                                    int maxX, int maxY, int maxZ,
                                    int priority) {
        UUID id = UUID.randomUUID();
        AabbRegion region = new AabbRegion(id, name, instance,
                minX, minY, minZ, maxX, maxY, maxZ, priority);
        aabbRegions.put(id, region);
        instanceRegions.computeIfAbsent(instance, k -> new java.util.concurrent.CopyOnWriteArrayList<>())
                .add(region);
        return region;
    }

    public boolean removeAabbRegion(UUID id) {
        AabbRegion region = aabbRegions.remove(id);
        if (region == null) return false;
        List<AabbRegion> list = instanceRegions.get(region.instance());
        if (list != null) list.remove(region);
        return true;
    }

    /**
     * 5-9: point에 대해 가장 priority 높은 region 반환. 없으면 null.
     */
    public AabbRegion findHighestPriorityRegion(Instance instance, Point point) {
        List<AabbRegion> regions = instanceRegions.get(instance);
        if (regions == null || regions.isEmpty()) return null;
        AabbRegion best = null;
        for (AabbRegion r : regions) {
            if (r.contains(point) && (best == null || r.priority() > best.priority())) {
                best = r;
            }
        }
        return best;
    }

    public void generateBorder(Instance instance, int radius, int ceilingY) {
        int minY = -64; // Match new flat world floor Y=-64

        // Wall generation
        for (int i = 0; i < 3; i++) {
            int currentR = radius + i;
            for (int x = -currentR; x <= currentR; x++) {
                for (int y = minY; y <= ceilingY + 2; y++) {
                    instance.setBlock(x, y, -currentR, Block.BARRIER);
                    instance.setBlock(x, y, currentR, Block.BARRIER);
                }
            }
            for (int z = -currentR; z <= currentR; z++) {
                for (int y = minY; y <= ceilingY + 2; y++) {
                    instance.setBlock(-currentR, y, z, Block.BARRIER);
                    instance.setBlock(currentR, y, z, Block.BARRIER);
                }
            }
        }

        // Ceiling generation
        for (int y = ceilingY; y < ceilingY + 3; y++) {
            for (int x = -radius; x <= radius; x++) {
                for (int z = -radius; z <= radius; z++) {
                    instance.setBlock(x, y, z, Block.BARRIER);
                }
            }
        }
    }

    public void applyBorderGenerator(net.minestom.server.instance.generator.GenerationUnit unit, int radius, int ceilingY) {
        int minY = -64;
        net.minestom.server.coordinate.Point start = unit.absoluteStart();
        net.minestom.server.coordinate.Point end = unit.absoluteEnd();

        int startX = start.blockX();
        int startY = start.blockY();
        int startZ = start.blockZ();
        int endX = end.blockX();
        int endY = end.blockY();
        int endZ = end.blockZ();

        // Check if the chunk is far outside the border
        if (endX < -radius - 3 || startX > radius + 3 ||
            endZ < -radius - 3 || startZ > radius + 3 ||
            startY > ceilingY + 3 || endY < minY) {
            return;
        }

        for (int x = startX; x < endX; x++) {
            for (int z = startZ; z < endZ; z++) {
                int absX = Math.abs(x);
                int absZ = Math.abs(z);
                int maxAbs = Math.max(absX, absZ);

                boolean isWall = maxAbs >= radius && maxAbs <= radius + 2;
                boolean isCeiling = maxAbs <= radius;

                if (!isWall && !isCeiling) continue;

                for (int y = Math.max(startY, minY); y < endY; y++) {
                    if (isWall && y <= ceilingY + 2) {
                        unit.modifier().setBlock(x, y, z, Block.BARRIER);
                    } else if (isCeiling && y >= ceilingY && y <= ceilingY + 2) {
                        unit.modifier().setBlock(x, y, z, Block.BARRIER);
                    }
                }
            }
        }
    }

    public void generateLobbyRoom(Instance instance) {
        int minX = 0, minY = -64, minZ = 0;
        int maxX = 50, maxY = 50, maxZ = 50;

        for (int x = minX; x <= maxX; x++) {
            for (int y = minY; y <= maxY; y++) {
                for (int z = minZ; z <= maxZ; z++) {
                    if (x == minX || x == maxX || y == minY || y == maxY || z == minZ || z == maxZ) {
                        instance.setBlock(x, y, z, Block.BARRIER);
                    } else {
                        instance.setBlock(x, y, z, Block.AIR);
                    }
                }
            }
        }
    }

    public boolean isProtected(Instance instance, Point point) {
        // 5-9: AABB region check (highest priority) → point-based check 순.
        if (findHighestPriorityRegion(instance, point) != null) return true;
        Set<Point> worldProtected = protectedBlocks.get(instance);
        if (worldProtected == null)
            return false;
        return worldProtected.contains(point);
    }

    public void addProtectedBlock(Instance instance, Point point) {
        protectedBlocks.computeIfAbsent(instance, k -> ConcurrentHashMap.newKeySet()).add(point);
    }

    public void removeProtectedBlock(Instance instance, Point point) {
        Set<Point> worldProtected = protectedBlocks.get(instance);
        if (worldProtected != null) {
            worldProtected.remove(point);
        }
    }
}
