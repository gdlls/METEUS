package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.PriorityQueue;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Vanilla-style fluid spread for buildable PvP instances.
 * Water uses source level 0, horizontal levels 1-7, and falling level 8.
 */
public class FluidSimulation {

    private static final Set<FluidKey> scheduledSpreads = ConcurrentHashMap.newKeySet();
    private static final Queue<FluidTask> taskQueue = new PriorityQueue<>(
            Comparator.comparingLong(FluidTask::scheduledTick));

    public static final int WATER_HORIZONTAL_RANGE = 7;
    public static final int LAVA_HORIZONTAL_RANGE = 3;
    public static final int WATER_SPREAD_DELAY_TICKS = 5;
    public static final int LAVA_SPREAD_DELAY_TICKS = 30;

    private static final int[][] HORIZONTAL_DIRECTIONS = {
            {1, 0}, {-1, 0}, {0, 1}, {0, -1}
    };

    private static long currentTick = 0;

    private record FluidKey(Instance instance, int x, int y, int z, boolean lava) {}
    private record FluidTask(Instance instance, Point origin, boolean lava, long scheduledTick, FluidKey key) {}

    public static void tick() {
        currentTick++;
        while (!taskQueue.isEmpty() && taskQueue.peek().scheduledTick() <= currentTick) {
            FluidTask task = taskQueue.poll();
            if (task == null) continue;
            scheduledSpreads.remove(task.key());
            processTask(task.instance(), task.origin(), task.lava());
        }
    }

    private static void processTask(Instance instance, Point origin, boolean lava) {
        if (instance == null || !instance.isRegistered()) return;

        Block current = instance.getBlock(origin);
        if (!isFluid(current, lava)) return;

        if (!lava && fluidLevel(current) != 0 && canBecomeWaterSource(instance, origin)) {
            setFluid(instance, origin, false, 0);
            current = instance.getBlock(origin);
        }

        Point below = origin.add(0, -1, 0);
        Block belowBlock = instance.getBlock(below);
        if (handleFluidInteraction(instance, below, belowBlock, lava)) {
            scheduleFluidNeighbors(instance, origin, lava);
            return;
        }
        if (canReplaceWithFluid(belowBlock, lava, 8)) {
            setFluid(instance, below, lava, 8);
            scheduleFluidNeighbors(instance, below, lava);
            if (fluidLevel(current) != 0) {
                return;
            }
        }

        int nextLevel = nextHorizontalLevel(current);
        int maxLevel = lava ? LAVA_HORIZONTAL_RANGE : WATER_HORIZONTAL_RANGE;
        if (nextLevel > maxLevel) return;

        for (int[] dir : getSpreadDirections(instance, origin, lava, nextLevel, maxLevel)) {
            Point neighbor = origin.add(dir[0], 0, dir[1]);
            Block neighborBlock = instance.getBlock(neighbor);
            if (handleFluidInteraction(instance, neighbor, neighborBlock, lava)) {
                scheduleFluidNeighbors(instance, origin, lava);
                continue;
            }
            if (!canReplaceWithFluid(neighborBlock, lava, nextLevel)) {
                continue;
            }

            setFluid(instance, neighbor, lava, nextLevel);
            scheduleFluidNeighbors(instance, neighbor, lava);
        }
    }

    private static List<int[]> getSpreadDirections(Instance instance, Point origin, boolean lava, int nextLevel, int maxLevel) {
        List<int[]> validDirections = new ArrayList<>(4);
        List<int[]> shortestDropDirections = new ArrayList<>(4);
        int shortestDropDistance = Integer.MAX_VALUE;

        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Point neighbor = origin.add(dir[0], 0, dir[1]);
            Block neighborBlock = instance.getBlock(neighbor);
            if (!canFlowIntoOrInteract(neighborBlock, lava, nextLevel)) {
                continue;
            }

            validDirections.add(dir);
            int dropDistance = getMinDropDistance(instance, neighbor, lava, 1, maxLevel, dir[0], dir[1]);
            if (dropDistance < shortestDropDistance) {
                shortestDropDistance = dropDistance;
                shortestDropDirections.clear();
                shortestDropDirections.add(dir);
            } else if (dropDistance == shortestDropDistance) {
                shortestDropDirections.add(dir);
            }
        }

        return shortestDropDistance == Integer.MAX_VALUE ? validDirections : shortestDropDirections;
    }

    private static int getMinDropDistance(Instance instance, Point pos, boolean lava,
                                          int distance, int maxDistance, int fromDx, int fromDz) {
        Point below = pos.add(0, -1, 0);
        if (canDropInto(instance.getBlock(below), lava)) {
            return distance;
        }
        if (distance >= maxDistance) {
            return Integer.MAX_VALUE;
        }

        int bestDistance = Integer.MAX_VALUE;
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            if (dir[0] == -fromDx && dir[1] == -fromDz) {
                continue;
            }
            Point next = pos.add(dir[0], 0, dir[1]);
            Block nextBlock = instance.getBlock(next);
            if (!canSearchThrough(nextBlock, lava)) {
                continue;
            }

            int found = getMinDropDistance(instance, next, lava, distance + 1, maxDistance, dir[0], dir[1]);
            if (found < bestDistance) {
                bestDistance = found;
            }
        }
        return bestDistance;
    }

    private static int nextHorizontalLevel(Block current) {
        int level = fluidLevel(current);
        return level >= 8 ? 1 : level + 1;
    }

    private static boolean handleFluidInteraction(Instance instance, Point pos, Block block, boolean lava) {
        if (lava && block.compare(Block.WATER)) {
            instance.setBlock(pos, Block.STONE);
            return true;
        }
        if (!lava && block.compare(Block.LAVA)) {
            instance.setBlock(pos, Block.COBBLESTONE);
            return true;
        }
        return false;
    }

    public static void placeWater(Instance instance, Point pos) {
        setFluid(instance, pos, false, 0);
        scheduleFluidNeighbors(instance, pos, false);
    }

    public static void placeLava(Instance instance, Point pos) {
        setFluid(instance, pos, true, 0);
        scheduleFluidNeighbors(instance, pos, true);
    }

    public static void scheduleWaterSpread(Instance instance, Point origin, int remainingRange) {
        scheduleSpread(instance, origin, false);
    }

    public static void scheduleLavaSpread(Instance instance, Point origin, int remainingRange) {
        scheduleSpread(instance, origin, true);
    }

    private static void scheduleSpread(Instance instance, Point origin, boolean lava) {
        if (instance == null) return;
        FluidKey key = fluidKey(instance, origin, lava);
        if (!scheduledSpreads.add(key)) return;

        int delay = lava ? LAVA_SPREAD_DELAY_TICKS : WATER_SPREAD_DELAY_TICKS;
        taskQueue.add(new FluidTask(instance, origin, lava, currentTick + delay, key));
    }

    public static void removeFluid(Instance instance, Point pos) {
        Block removed = instance.getBlock(pos);
        boolean lava = removed.compare(Block.LAVA);
        boolean water = removed.compare(Block.WATER);
        instance.setBlock(pos, Block.AIR);
        if (water || lava) {
            recedeFlow(instance, pos, lava);
        }
    }

    private static void recedeFlow(Instance instance, Point origin, boolean lava) {
        int limit = lava ? 4 : 8;
        Set<Long> visited = new HashSet<>();
        ArrayDeque<Point> queue = new ArrayDeque<>();
        queue.add(origin);

        while (!queue.isEmpty()) {
            Point pos = queue.poll();
            long packed = posKey(pos, lava);
            if (!visited.add(packed)) continue;
            if (visited.size() > 256) break;

            for (int[] dir : HORIZONTAL_DIRECTIONS) {
                Point neighbor = pos.add(dir[0], 0, dir[1]);
                Block block = instance.getBlock(neighbor);
                if (!isFluid(block, lava)) continue;

                int level = fluidLevel(block);
                if (level == 0) {
                    scheduleFluidNeighbors(instance, neighbor, lava);
                    continue;
                }
                if (level <= limit) {
                    instance.setBlock(neighbor, Block.AIR);
                    queue.add(neighbor);
                    Point below = neighbor.add(0, -1, 0);
                    if (isFluid(instance.getBlock(below), lava)) {
                        queue.add(below);
                    }
                }
            }
        }
        scheduleFluidNeighbors(instance, origin, lava);
    }

    private static void setFluid(Instance instance, Point pos, boolean lava, int level) {
        Block base = lava ? Block.LAVA : Block.WATER;
        instance.setBlock(pos, base.withProperty("level", Integer.toString(Math.clamp(level, 0, 15))));
    }

    private static boolean isFluid(Block block, boolean lava) {
        return lava ? block.compare(Block.LAVA) : block.compare(Block.WATER);
    }

    private static int fluidLevel(Block block) {
        String raw = block.getProperty("level");
        if (raw == null) return 0;
        try {
            return Integer.parseInt(raw);
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }

    private static boolean canReplaceWithFluid(Block block, boolean lava, int newLevel) {
        if (canFluidReplace(block)) return true;
        if (!isFluid(block, lava)) return false;
        int currentLevel = fluidLevel(block);
        return currentLevel != 0 && currentLevel > newLevel;
    }

    private static boolean canFlowIntoOrInteract(Block block, boolean lava, int newLevel) {
        return isOppositeFluid(block, lava) || canReplaceWithFluid(block, lava, newLevel);
    }

    private static boolean canDropInto(Block block, boolean lava) {
        return isOppositeFluid(block, lava) || canFluidReplace(block);
    }

    private static boolean canSearchThrough(Block block, boolean lava) {
        if (canFluidReplace(block)) return true;
        if (!isFluid(block, lava)) return false;
        return fluidLevel(block) != 0;
    }

    private static boolean isOppositeFluid(Block block, boolean lava) {
        return lava ? block.compare(Block.WATER) : block.compare(Block.LAVA);
    }

    private static boolean canBecomeWaterSource(Instance instance, Point pos) {
        int sourceNeighbors = 0;
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Block neighbor = instance.getBlock(pos.add(dir[0], 0, dir[1]));
            if (isFluid(neighbor, false) && fluidLevel(neighbor) == 0) {
                sourceNeighbors++;
            }
        }
        if (sourceNeighbors < 2) {
            return false;
        }

        Block below = instance.getBlock(pos.add(0, -1, 0));
        return (isFluid(below, false) && fluidLevel(below) == 0)
                || (!below.isAir() && !below.isLiquid());
    }

    private static void scheduleFluidNeighbors(Instance instance, Point pos, boolean lava) {
        scheduleSpread(instance, pos, lava);
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Point neighbor = pos.add(dir[0], 0, dir[1]);
            if (isFluid(instance.getBlock(neighbor), lava)) {
                scheduleSpread(instance, neighbor, lava);
            }
        }

        Point above = pos.add(0, 1, 0);
        if (isFluid(instance.getBlock(above), lava)) {
            scheduleSpread(instance, above, lava);
        }
        Point below = pos.add(0, -1, 0);
        if (isFluid(instance.getBlock(below), lava)) {
            scheduleSpread(instance, below, lava);
        }
    }

    private static long posKey(Point pos, boolean lava) {
        long x = (long) pos.blockX() & 0x3FFFFFF;
        long y = (long) pos.blockY() & 0xFFF;
        long z = (long) pos.blockZ() & 0x3FFFFFF;
        long key = (x << 38) | (y << 26) | z;
        return lava ? ~key : key;
    }

    private static FluidKey fluidKey(Instance instance, Point pos, boolean lava) {
        return new FluidKey(instance, pos.blockX(), pos.blockY(), pos.blockZ(), lava);
    }

    public static boolean canFluidReplace(Block block) {
        return block.isAir() || (block.registry().isReplaceable() && !block.isLiquid());
    }
}
