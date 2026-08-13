package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.listener.BlockDropListener;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.PriorityQueue;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ThreadLocalRandom;
import java.util.concurrent.locks.ReentrantLock;

/**
 * Vanilla-style fluid spread for buildable PvP instances.
 * Water uses source level 0, horizontal levels 1-7, and falling level 8.
 */
public class FluidSimulation {
	public static final int LAVA_OVERWORLD_SPREAD_DELAY_TICKS = 30;

    private static final ConcurrentHashMap<Instance, FluidState> perInstanceState = new ConcurrentHashMap<>();

    private static FluidState stateFor(Instance instance) {
        return perInstanceState.computeIfAbsent(instance, k -> new FluidState());
    }

    private static class FluidState {
        final ReentrantLock lock = new ReentrantLock();
        final Queue<FluidTask> taskQueue = new PriorityQueue<>(Comparator.comparingLong(FluidTask::scheduledTick));
        final Set<FluidKey> scheduledSpreads = ConcurrentHashMap.newKeySet();
        final Set<FluidKey> changedThisTick = new HashSet<>();
        long currentTick = 0;
    }

    public static final int WATER_HORIZONTAL_RANGE = 7;
    public static final int LAVA_HORIZONTAL_RANGE = 3;
    public static final int WATER_SPREAD_DELAY_TICKS = 5;
    public static final int LAVA_SPREAD_DELAY_TICKS = 30;

    private static final int[][] HORIZONTAL_DIRECTIONS = {
            {1, 0}, {-1, 0}, {0, 1}, {0, -1}
    };
    
    private static final int[][] SPREAD_RESULT = new int[4][];
    private static final int[][] VALID_DIRECTIONS = new int[4][];
    private static final int[][] SHORTEST_DROP_DIRECTIONS = new int[4][];

    private record FluidKey(Instance instance, int x, int y, int z, boolean lava) {}
    private record FluidTask(Instance instance, Point origin, boolean lava, long scheduledTick, FluidKey key) {}

    public static void tick() {
        perInstanceState.entrySet().parallelStream().forEach(entry -> {
            Instance instance = entry.getKey();
            if (!instance.isRegistered()) {
                perInstanceState.remove(instance);
                return;
            }
            FluidState state = entry.getValue();
            state.lock.lock();
            try {
                state.currentTick++;
                state.changedThisTick.clear();
                while (!state.taskQueue.isEmpty() && state.taskQueue.peek().scheduledTick() <= state.currentTick) {
                    FluidTask task = state.taskQueue.poll();
                    if (task == null) continue;
                    state.scheduledSpreads.remove(task.key());
                    processTask(state, task.instance(), task.origin(), task.lava());
                }
            } finally {
                state.lock.unlock();
            }
        });
    }

    private static void processTask(FluidState state, Instance instance, Point origin, boolean lava) {
        if (instance == null || !instance.isRegistered()) return;
        if (!isLoaded(instance, origin)) return;

        Block current = instance.getBlock(origin);
        if (state.changedThisTick.contains(fluidKey(instance, origin, lava))) {
            scheduleSpread(state, instance, origin, lava);
            return;
        }
        if (!isFluid(current, lava)) {
            if (!canFluidReplace(current)) return;
            int incomingLevel = incomingFluidLevel(instance, origin, lava);
            if (!lava && canBecomeWaterSource(instance, origin)) incomingLevel = 0;
            if (incomingLevel < 0) return;
            setFluid(state, instance, origin, lava, incomingLevel);
            // A fluid block created by this tick must not spread until its own
            // scheduled fluid tick. Otherwise already-queued neighbouring air
            // tasks can make a stream advance several blocks in one tick.
            scheduleSpread(state, instance, origin, lava);
            return;
        }

        if (lava && solidifyLavaAt(instance, origin, current)) return;

        if (!lava && fluidLevel(current) != 0 && canBecomeWaterSource(instance, origin)) {
            setFluid(state, instance, origin, false, 0);
            current = instance.getBlock(origin);
        } else if (fluidLevel(current) != 0) {
            int supportedLevel = incomingFluidLevel(instance, origin, lava);
            if (supportedLevel < 0) {
                instance.setBlock(origin, Block.AIR);
                scheduleFluidNeighbors(state, instance, origin, lava);
                return;
            }
            if (supportedLevel != fluidLevel(current)) {
                setFluid(state, instance, origin, lava, supportedLevel);
                current = instance.getBlock(origin);
            }
        }

        Point below = origin.add(0, -1, 0);
        Block belowBlock = blockIfLoaded(instance, below);
        if (belowBlock == null) return;
        if (handleFluidInteraction(instance, below, belowBlock, lava)) {
            scheduleFluidNeighbors(state, instance, origin, lava);
            return;
        }
        if (canReplaceWithFluid(belowBlock, lava, 8)) {
            setFluid(state, instance, below, lava, 8);
            scheduleFluidNeighbors(state, instance, below, lava);
            if (fluidLevel(current) != 0 || lava || countWaterSourceNeighbors(instance, origin) < 3) {
                return;
            }
        }
        // A falling column only fans out once it lands. Its intermediate
        // blocks have falling level 8 and a same-fluid block directly below.
        if (fluidLevel(current) >= 8 && isFluid(belowBlock, lava)) {
            return;
        }

        int nextLevel = nextHorizontalLevel(current);
        int maxLevel = lava ? LAVA_HORIZONTAL_RANGE : WATER_HORIZONTAL_RANGE;
        if (nextLevel > maxLevel) return;

        int spreadCount = getSpreadDirections(instance, origin, lava, nextLevel, maxLevel, SPREAD_RESULT);
        for (int i = 0; i < spreadCount; i++) {
            int[] dir = SPREAD_RESULT[i];
            Point neighbor = origin.add(dir[0], 0, dir[1]);
            Block neighborBlock = blockIfLoaded(instance, neighbor);
            if (neighborBlock == null) continue;
            if (handleFluidInteraction(instance, neighbor, neighborBlock, lava)) {
                scheduleFluidNeighbors(state, instance, origin, lava);
                continue;
            }
            if (!canReplaceWithFluid(neighborBlock, lava, nextLevel)) {
                continue;
            }

            if (lava && wouldLavaSolidify(instance, neighbor)) {
                instance.setBlock(neighbor, Block.COBBLESTONE);
            } else {
                setFluid(state, instance, neighbor, lava, nextLevel);
            }
            scheduleFluidNeighbors(state, instance, neighbor, lava);
        }
    }

    private static int incomingFluidLevel(Instance instance, Point pos, boolean lava) {
        int maxLevel = lava ? LAVA_HORIZONTAL_RANGE : WATER_HORIZONTAL_RANGE;
        Point above = pos.add(0, 1, 0);
        Block aboveBlock = blockIfLoaded(instance, above);
        if (aboveBlock != null && isFluid(aboveBlock, lava)) return 8;

        int minimum = Integer.MAX_VALUE;
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Block neighbor = blockIfLoaded(instance, pos.add(dir[0], 0, dir[1]));
            if (neighbor == null || !isFluid(neighbor, lava)) continue;
            int level = fluidLevel(neighbor);
            if (level < 8) minimum = Math.min(minimum, level);
        }
        if (minimum == Integer.MAX_VALUE || minimum + 1 > maxLevel) return -1;
        return minimum + 1;
    }

    private static int getSpreadDirections(Instance instance, Point origin, boolean lava, int nextLevel, int maxLevel, int[][] outArray) {
        int validCount = 0;
        int shortestCount = 0;
        int shortestDropDistance = Integer.MAX_VALUE;

        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Point neighbor = origin.add(dir[0], 0, dir[1]);
            Block neighborBlock = blockIfLoaded(instance, neighbor);
            if (neighborBlock == null) continue;
            if (!canFlowIntoOrInteract(neighborBlock, lava, nextLevel)) {
                continue;
            }

            VALID_DIRECTIONS[validCount++] = dir;
            int dropDistance = getMinDropDistance(instance, neighbor, lava, 1, maxLevel, dir[0], dir[1]);
            if (dropDistance < shortestDropDistance) {
                shortestDropDistance = dropDistance;
                shortestCount = 0;
                SHORTEST_DROP_DIRECTIONS[shortestCount++] = dir;
            } else if (dropDistance == shortestDropDistance) {
                SHORTEST_DROP_DIRECTIONS[shortestCount++] = dir;
            }
        }

        int count = 0;
        if (shortestDropDistance == Integer.MAX_VALUE) {
            for (int i = 0; i < validCount; i++) outArray[i] = VALID_DIRECTIONS[i];
            count = validCount;
        } else {
            for (int i = 0; i < shortestCount; i++) outArray[i] = SHORTEST_DROP_DIRECTIONS[i];
            count = shortestCount;
        }
        return count;
    }

    private static int getMinDropDistance(Instance instance, Point pos, boolean lava,
                                          int distance, int maxDistance, int fromDx, int fromDz) {
        Point below = pos.add(0, -1, 0);
        Block belowBlock = blockIfLoaded(instance, below);
        if (belowBlock != null && canDropInto(belowBlock, lava)) {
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
            Block nextBlock = blockIfLoaded(instance, next);
            if (nextBlock == null) continue;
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
            instance.setBlock(pos, fluidLevel(block) == 0 ? Block.OBSIDIAN : Block.COBBLESTONE);
            return true;
        }
        return false;
    }

    public static void placeWater(Instance instance, Point pos) {
        FluidState state = stateFor(instance);
        state.lock.lock();
        try {
            setFluid(state, instance, pos, false, 0);
            scheduleFluidNeighbors(state, instance, pos, false);
        } finally {
            state.lock.unlock();
        }
    }

    public static void placeLava(Instance instance, Point pos) {
        FluidState state = stateFor(instance);
        state.lock.lock();
        try {
            setFluid(state, instance, pos, true, 0);
            if (isLoaded(instance, pos)) solidifyLavaAt(instance, pos, instance.getBlock(pos));
            scheduleFluidNeighbors(state, instance, pos, true);
        } finally {
            state.lock.unlock();
        }
    }

    public static void scheduleWaterSpread(Instance instance, Point origin, int remainingRange) {
        scheduleSpread(stateFor(instance), instance, origin, false);
    }

    public static void scheduleLavaSpread(Instance instance, Point origin, int remainingRange) {
        scheduleSpread(stateFor(instance), instance, origin, true);
    }

    private static void scheduleSpread(FluidState state, Instance instance, Point origin, boolean lava) {
        if (instance == null) return;
        FluidKey key = fluidKey(instance, origin, lava);
        if (!state.scheduledSpreads.add(key)) return;

        int delay = lava ? LAVA_SPREAD_DELAY_TICKS : WATER_SPREAD_DELAY_TICKS;
        state.taskQueue.add(new FluidTask(instance, origin, lava, state.currentTick + delay, key));
    }

    public static void removeFluid(Instance instance, Point pos) {
        FluidState state = stateFor(instance);
        state.lock.lock();
        try {
            Block removed = instance.getBlock(pos);
            boolean lava = removed.compare(Block.LAVA);
            boolean water = removed.compare(Block.WATER);
            instance.setBlock(pos, Block.AIR);
            if (water || lava) {
                recedeFlow(state, instance, pos, lava);
            }
        } finally {
            state.lock.unlock();
        }
    }

    private static void recedeFlow(FluidState state, Instance instance, Point origin, boolean lava) {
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
                    scheduleFluidNeighbors(state, instance, neighbor, lava);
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
        scheduleFluidNeighbors(state, instance, origin, lava);
    }

    private static void setFluid(FluidState state, Instance instance, Point pos, boolean lava, int level) {
        if (!isLoaded(instance, pos)) return;
        Block previous = instance.getBlock(pos);
        if (!lava && previous.compare(Block.COBWEB)) {
            BlockDropListener.spawnBlockDrop(instance, pos, ItemStack.of(Material.STRING),
                    ThreadLocalRandom.current());
        }
        Block base = lava ? Block.LAVA : Block.WATER;
        instance.setBlock(pos, base.withProperty("level", Integer.toString(Math.clamp(level, 0, 15))));
        state.changedThisTick.add(fluidKey(instance, pos, lava));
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
        int sourceNeighbors = countWaterSourceNeighbors(instance, pos);
        if (sourceNeighbors < 2) return false;

        Block below = blockIfLoaded(instance, pos.add(0, -1, 0));
        return below != null && ((isFluid(below, false) && fluidLevel(below) == 0)
                || (!below.isAir() && !below.isLiquid()));
    }

    private static int countWaterSourceNeighbors(Instance instance, Point pos) {
        int sourceNeighbors = 0;
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Block neighbor = blockIfLoaded(instance, pos.add(dir[0], 0, dir[1]));
            if (neighbor != null && ((isFluid(neighbor, false) && fluidLevel(neighbor) == 0)
                    || "true".equals(neighbor.getProperty("waterlogged")))) {
                sourceNeighbors++;
            }
        }
        return sourceNeighbors;
    }

    public static void scheduleFluidNeighbors(Instance instance, Point pos, boolean lava) {
        scheduleFluidNeighbors(stateFor(instance), instance, pos, lava);
    }

    public static void scheduleFluidNeighbors(FluidState state, Instance instance, Point pos, boolean lava) {
        scheduleSpread(state, instance, pos, lava);
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Point neighbor = pos.add(dir[0], 0, dir[1]);
            Block block = blockIfLoaded(instance, neighbor);
            if (block != null && (isFluid(block, lava) || canFluidReplace(block))) {
                scheduleSpread(state, instance, neighbor, lava);
            }
        }

        Point above = pos.add(0, 1, 0);
        Block aboveBlock = blockIfLoaded(instance, above);
        if (aboveBlock != null && isFluid(aboveBlock, lava)) {
            scheduleSpread(state, instance, above, lava);
        }
        Point below = pos.add(0, -1, 0);
        Block belowBlock = blockIfLoaded(instance, below);
        if (belowBlock != null && isFluid(belowBlock, lava)) {
            scheduleSpread(state, instance, below, lava);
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
        if (block.isAir()) return true;
        // These blocks are reported as solid by Minestom despite being
        // destroyed by flowing fluid in vanilla.
        if (block.compare(Block.TORCH) || block.compare(Block.COBWEB)) return true;
        if (block.isLiquid() || block.isSolid()) return false;
        if (block.compare(Block.OAK_DOOR) || block.compare(Block.IRON_DOOR)
                || block.compare(Block.OAK_SIGN) || block.compare(Block.OAK_WALL_SIGN)
                || block.compare(Block.OAK_HANGING_SIGN) || block.compare(Block.LADDER)
                || block.compare(Block.SUGAR_CANE) || block.compare(Block.BUBBLE_COLUMN)
                || block.compare(Block.NETHER_PORTAL) || block.compare(Block.END_PORTAL)
                || block.compare(Block.END_GATEWAY) || block.compare(Block.STRUCTURE_VOID)) {
            return false;
        }
        return block.registry().isReplaceable();
    }

    private static boolean solidifyLavaAt(Instance instance, Point pos, Block lava) {
        if (!isFluid(lava, true)) return false;
        if (isBasaltFormation(instance, pos)) {
            instance.setBlock(pos, Block.BASALT);
            return true;
        }
        if (wouldLavaSolidify(instance, pos)) {
            instance.setBlock(pos, fluidLevel(lava) == 0 ? Block.OBSIDIAN : Block.COBBLESTONE);
            return true;
        }
        return false;
    }

    private static boolean wouldLavaSolidify(Instance instance, Point pos) {
        for (int[] dir : HORIZONTAL_DIRECTIONS) {
            Block neighbor = blockIfLoaded(instance, pos.add(dir[0], 0, dir[1]));
            if (neighbor != null && (neighbor.compare(Block.WATER)
                    || "true".equals(neighbor.getProperty("waterlogged")))) return true;
        }
        Block above = blockIfLoaded(instance, pos.add(0, 1, 0));
        return above != null && above.compare(Block.WATER);
    }

    private static boolean isBasaltFormation(Instance instance, Point pos) {
        Block below = blockIfLoaded(instance, pos.add(0, -1, 0));
        if (below == null || !below.compare(Block.SOUL_SOIL)) return false;
        int[][] directions = {{1, 0, 0}, {-1, 0, 0}, {0, 1, 0}, {0, -1, 0}, {0, 0, 1}, {0, 0, -1}};
        for (int[] direction : directions) {
            Block block = blockIfLoaded(instance, pos.add(direction[0], direction[1], direction[2]));
            if (block != null && block.compare(Block.BLUE_ICE)) return true;
        }
        return false;
    }

    private static boolean isLoaded(Instance instance, Point point) {
        return instance.isChunkLoaded(point.blockX() >> 4, point.blockZ() >> 4);
    }

    private static Block blockIfLoaded(Instance instance, Point point) {
        return isLoaded(instance, point) ? instance.getBlock(point) : null;
    }
}
