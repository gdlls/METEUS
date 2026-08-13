package org.qoneq.minestom.util;

import io.github.togar2.pvp.utils.FluidUtil;
import net.minestom.server.coordinate.Point;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.tag.Tag;

import java.util.Comparator;
import java.util.PriorityQueue;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla 1.21.11 fire block behavior for buildable PvP instances — FireBlock.tick() and
 * LavaFluid.randomTick(), which Minestom does not simulate:
 * <ul>
 *   <li>fire blocks age (0..15), spread to flammable neighbours, burn blocks away, and naturally
 *       extinguish — anchor-explosion fires no longer burn forever</li>
 *   <li>lava randomly ignites air above/adjacent flammables (UHC lava bucket + oak planks)</li>
 * </ul>
 * Arena conditions applied verbatim: no rain, no infiniburn floors, NORMAL difficulty (+14 in the
 * spread odds), no TNT. Only can_build instances simulate (map protection policy).
 */
public final class FireSpreadSimulation {
    private static final Tag<Boolean> CAN_BUILD_TAG = Tag.Boolean("can_build");

    // vanilla FireBlock.getFireTickDelay(): 30 + rand(10)
    static final int FIRE_TICK_DELAY_BASE = 30;
    static final int FIRE_TICK_DELAY_RANDOM = 10;
    private static final int MAX_AGE = 15;
    // vanilla ServerLevel random ticking: randomTickSpeed(3) picks per 16^3 section per tick
    private static final int LAVA_RANDOM_TICK_CHANCE = 4096 / 3;

    private static final ConcurrentHashMap<Instance, FireState> perInstanceState = new ConcurrentHashMap<>();

    private static FireState stateFor(Instance instance) {
        return perInstanceState.computeIfAbsent(instance, k -> new FireState());
    }

    private static class FireState {
        final Object queueLock = new Object();
        final Queue<FireTask> taskQueue = new PriorityQueue<>(
                Comparator.comparingLong(FireTask::scheduledTick));
        final Set<FireKey> scheduledFires = ConcurrentHashMap.newKeySet();
        final Set<FireKey> lavaSources = ConcurrentHashMap.newKeySet();
        long currentTick = 0;
    }

    private record FireKey(Instance instance, int x, int y, int z) {}
    private record FireTask(Instance instance, int x, int y, int z, long scheduledTick, FireKey key) {}

    private FireSpreadSimulation() {
    }

    public static void tick() {
        perInstanceState.entrySet().parallelStream().forEach(entry -> {
            Instance instance = entry.getKey();
            if (!instance.isRegistered()) {
                perInstanceState.remove(instance);
                return;
            }
            FireState state = entry.getValue();
            state.currentTick++;
            while (true) {
                FireTask task;
                synchronized (state.queueLock) {
                    FireTask head = state.taskQueue.peek();
                    if (head == null || head.scheduledTick() > state.currentTick) break;
                    task = state.taskQueue.poll();
                }
                state.scheduledFires.remove(task.key());
                tickFire(state, task.instance(), task.x(), task.y(), task.z());
            }

            if (!state.lavaSources.isEmpty()) {
                ThreadLocalRandom random = ThreadLocalRandom.current();
                // To avoid iterator allocation, we can use an array if it was stored as one,
                // but for now we iterate the Set. A Set iterator allocation per instance per tick is negligible.
                for (FireKey lava : state.lavaSources) {
                    if (random.nextInt(LAVA_RANDOM_TICK_CHANCE) != 0) continue;
                    randomTickLava(state, lava.instance(), lava.x(), lava.y(), lava.z(), random);
                }
            }
        });
    }

    /** Registers a fire block for vanilla fire ticking (call after placing a fire block). */
    public static void scheduleFire(Instance instance, Point pos) {
        if (!isSimulated(instance)) return;
        scheduleFire(stateFor(instance), instance, pos.blockX(), pos.blockY(), pos.blockZ(), ThreadLocalRandom.current());
    }

    /** Registers a lava block for vanilla random-tick ignition. */
    public static void trackLava(Instance instance, Point pos) {
        if (!isSimulated(instance)) return;
        stateFor(instance).lavaSources.add(new FireKey(instance, pos.blockX(), pos.blockY(), pos.blockZ()));
    }

    public static void untrackLava(Instance instance, Point pos) {
        stateFor(instance).lavaSources.remove(new FireKey(instance, pos.blockX(), pos.blockY(), pos.blockZ()));
    }

    static boolean isSimulated(Instance instance) {
        if (instance == null || !instance.isRegistered()) return false;
        Boolean canBuild = instance.getTag(CAN_BUILD_TAG);
        return canBuild != null && canBuild;
    }

    private static void scheduleFire(FireState state, Instance instance, int x, int y, int z, ThreadLocalRandom random) {
        FireKey key = new FireKey(instance, x, y, z);
        if (!state.scheduledFires.add(key)) return;
        FireTask task = new FireTask(instance, x, y, z,
                state.currentTick + FIRE_TICK_DELAY_BASE + random.nextInt(FIRE_TICK_DELAY_RANDOM), key);
        synchronized (state.queueLock) {
            state.taskQueue.add(task);
        }
    }

    /** vanilla FireBlock.tick() under arena conditions (no rain, below never infiniburn). */
    private static void tickFire(FireState state, Instance instance, int x, int y, int z) {
        if (instance == null || !instance.isRegistered()) return;
        Block block = blockIfLoaded(instance, x, y, z);
        if (!block.compare(Block.FIRE)) return; // extinguished (water, replacement, ...)

        ThreadLocalRandom random = ThreadLocalRandom.current();
        scheduleFire(state, instance, x, y, z, random);

        // canSurvive: sturdy floor OR a burnable neighbour
        Block below = blockIfLoaded(instance, x, y - 1, z);
        boolean belowSturdy = below.isSolid();
        boolean validLocation = hasBurnableNeighbor(instance, x, y, z);
        if (!belowSturdy && !validLocation) {
            instance.setBlock(x, y, z, Block.AIR);
            return;
        }

        int age = fireAge(block);
        int newAge = Math.min(MAX_AGE, age + random.nextInt(3) / 2);
        if (newAge != age) {
            age = newAge;
            instance.setBlock(x, y, z, block.withProperty("age", Integer.toString(age)));
        }

        if (!validLocation) {
            // vanilla: fire without burnable neighbours dies unless young and on a sturdy floor
            if (!belowSturdy || age > 3) {
                instance.setBlock(x, y, z, Block.AIR);
            }
            return;
        }

        if (age == MAX_AGE && random.nextInt(4) == 0 && !isBurnable(below)) {
            instance.setBlock(x, y, z, Block.AIR);
            return;
        }

        // vanilla checkBurnOut order: east, west, below, above, north, south
        checkBurnOut(state, instance, x + 1, y, z, 300, random, age);
        checkBurnOut(state, instance, x - 1, y, z, 300, random, age);
        checkBurnOut(state, instance, x, y - 1, z, 250, random, age);
        checkBurnOut(state, instance, x, y + 1, z, 250, random, age);
        checkBurnOut(state, instance, x, y, z - 1, 300, random, age);
        checkBurnOut(state, instance, x, y, z + 1, 300, random, age);

        // vanilla ignite spread: dx -1..1, dz -1..1, dy -1..4
        for (int dx = -1; dx <= 1; dx++) {
            for (int dz = -1; dz <= 1; dz++) {
                for (int dy = -1; dy <= 4; dy++) {
                    if (dx == 0 && dy == 0 && dz == 0) continue;
                    int bound = 100;
                    if (dy > 1) bound += (dy - 1) * 100;

                    int tx = x + dx, ty = y + dy, tz = z + dz;
                    int igniteOdds = surroundingIgniteOdds(instance, tx, ty, tz);
                    if (igniteOdds <= 0) continue;
                    int chance = spreadChance(igniteOdds, age);
                    if (chance > 0 && random.nextInt(bound) <= chance) {
                        int spreadAge = Math.min(MAX_AGE, age + random.nextInt(5) / 4);
                        placeFire(state, instance, tx, ty, tz, spreadAge, random);
                    }
                }
            }
        }
    }

    /** vanilla: (igniteOdds + 40 + difficultyId * 7) / (age + 30) with NORMAL difficulty (id 2). */
    static int spreadChance(int igniteOdds, int age) {
        return (igniteOdds + 40 + 2 * 7) / (age + 30);
    }

    private static void checkBurnOut(FireState state, Instance instance, int x, int y, int z,
                                     int chanceBound, ThreadLocalRandom random, int fireAge) {
        Block target = blockIfLoaded(instance, x, y, z);
        int burnOdds = burnOdds(target);
        if (burnOdds <= 0 || random.nextInt(chanceBound) >= burnOdds) return;

        if (random.nextInt(fireAge + 10) < 5) {
            int newAge = Math.min(fireAge + random.nextInt(5) / 4, MAX_AGE);
            placeFire(state, instance, x, y, z, newAge, random);
        } else {
            instance.setBlock(x, y, z, Block.AIR);
        }
        // vanilla additionally primes TNT here — TNT is unobtainable in every kit
    }

    /** vanilla LavaFluid.randomTick(): upward walk ignition or side surface ignition. */
    private static void randomTickLava(FireState state, Instance instance, int x, int y, int z, ThreadLocalRandom random) {
        int tries = random.nextInt(3);
        if (tries > 0) {
            int cx = x, cy = y, cz = z;
            for (int i = 0; i < tries; i++) {
                cx += random.nextInt(3) - 1;
                cy += 1;
                cz += random.nextInt(3) - 1;
                Block blockState = blockIfLoaded(instance, cx, cy, cz);
                if (blockState.isAir()) {
                    if (hasBurnableNeighbor(instance, cx, cy, cz)) {
                        placeFire(state, instance, cx, cy, cz, 0, random);
                        return;
                    }
                } else if (blockState.isSolid()) {
                    return;
                }
            }
        } else {
            for (int i = 0; i < 3; i++) {
                int cx = x + random.nextInt(3) - 1;
                int cz = z + random.nextInt(3) - 1;
                if (isBurnable(blockIfLoaded(instance, cx, y, cz))
                        && blockIfLoaded(instance, cx, y + 1, cz).isAir()) {
                    placeFire(state, instance, cx, y + 1, cz, 0, random);
                }
            }
        }
    }

    private static void placeFire(FireState state, Instance instance, int x, int y, int z, int age, ThreadLocalRandom random) {
        Block current = blockIfLoaded(instance, x, y, z);
        // only air (or an existing fire being re-aged) may be replaced by fire
        if (!current.isAir() && !current.compare(Block.FIRE)) {
            if (burnOdds(current) <= 0) return;
        }
        instance.setBlock(x, y, z, fireState(instance, x, y, z, age));
        scheduleFire(state, instance, x, y, z, random);
    }

    /** vanilla FireBlock.getStateForPlacement(): floor fire on a sturdy block, else side faces. */
    static Block fireState(Instance instance, int x, int y, int z, int age) {
        Block fire = Block.FIRE.withProperty("age", Integer.toString(Math.clamp(age, 0, MAX_AGE)));
        Block below = blockIfLoaded(instance, x, y - 1, z);
        if (below.isSolid()) return fire;
        return fire
                .withProperty("up", Boolean.toString(isBurnable(blockIfLoaded(instance, x, y + 1, z))))
                .withProperty("north", Boolean.toString(isBurnable(blockIfLoaded(instance, x, y, z - 1))))
                .withProperty("south", Boolean.toString(isBurnable(blockIfLoaded(instance, x, y, z + 1))))
                .withProperty("west", Boolean.toString(isBurnable(blockIfLoaded(instance, x - 1, y, z))))
                .withProperty("east", Boolean.toString(isBurnable(blockIfLoaded(instance, x + 1, y, z))));
    }

    static int fireAge(Block block) {
        String raw = block.getProperty("age");
        if (raw == null) return 0;
        try {
            return Integer.parseInt(raw);
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }

    private static boolean hasBurnableNeighbor(Instance instance, int x, int y, int z) {
        return isBurnable(blockIfLoaded(instance, x + 1, y, z))
                || isBurnable(blockIfLoaded(instance, x - 1, y, z))
                || isBurnable(blockIfLoaded(instance, x, y + 1, z))
                || isBurnable(blockIfLoaded(instance, x, y - 1, z))
                || isBurnable(blockIfLoaded(instance, x, y, z + 1))
                || isBurnable(blockIfLoaded(instance, x, y, z - 1));
    }

    /** vanilla getIgniteOdds(LevelReader): 0 unless the target is air; max of the 6 neighbours. */
    private static int surroundingIgniteOdds(Instance instance, int x, int y, int z) {
        if (!blockIfLoaded(instance, x, y, z).isAir()) return 0;
        int odds = 0;
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x + 1, y, z)));
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x - 1, y, z)));
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x, y + 1, z)));
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x, y - 1, z)));
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x, y, z + 1)));
        odds = Math.max(odds, igniteOdds(blockIfLoaded(instance, x, y, z - 1)));
        return odds;
    }

    static boolean isBurnable(Block block) {
        return igniteOdds(block) > 0;
    }

    /**
     * vanilla FireBlock flammable registry, reduced to blocks reachable in the arenas
     * (kit items + DuelArenaGenerator terrain). Only oak planks (UHC) are flammable;
     * cobweb is NOT in the vanilla flammable registry.
     */
    static int igniteOdds(Block block) {
        return block.compare(Block.OAK_PLANKS) ? 5 : 0;
    }

    static int burnOdds(Block block) {
        return block.compare(Block.OAK_PLANKS) ? 20 : 0;
    }

    private static Block blockIfLoaded(Instance instance, int x, int y, int z) {
        return instance.isChunkLoaded(x >> 4, z >> 4) ? instance.getBlock(x, y, z) : Block.AIR;
    }
}
