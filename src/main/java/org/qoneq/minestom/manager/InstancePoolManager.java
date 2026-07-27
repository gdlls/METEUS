package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.block.Block;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.combat.Vanilla121ExplosionSupplier;
import org.qoneq.minestom.util.SafeLog;

import java.util.ArrayList;
import java.util.List;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Resource-aware pool of preloaded, isolated flat arenas.
 *
 * <p>Minestom already parallelizes chunk loading and generation. This class
 * therefore never creates a second world-mutation executor: instance lifecycle
 * changes are serialized through the server scheduler, while the futures
 * returned by {@link InstanceContainer#loadChunk(int, int)} do the expensive
 * work. Only fully loaded instances are published to the reusable pool.</p>
 */
public final class InstancePoolManager {
    private static final int PROCESSORS = Runtime.getRuntime().availableProcessors();
    private static final long MAX_HEAP_MIB =
            Runtime.getRuntime().maxMemory() / (1024L * 1024L);
    private static final int POOL_SIZE = calculatePoolSize(PROCESSORS, MAX_HEAP_MIB);
    private static final int MAX_CONCURRENT_INITIALIZATIONS =
            Math.clamp(PROCESSORS / 2, 1, 4);

    private static final int BORDER_RADIUS = 75;
    private static final int PRELOAD_RADIUS = 75;

    private final Queue<InstanceContainer> pool = new ConcurrentLinkedQueue<>();
    private final Set<InstanceContainer> acquired = ConcurrentHashMap.newKeySet();
    private final Set<InstanceContainer> pendingRelease =
            ConcurrentHashMap.newKeySet();
    private final AtomicInteger initializing = new AtomicInteger();
    private final AtomicInteger completedInitializations = new AtomicInteger();
    private final AtomicInteger totalAcquired = new AtomicInteger();
    private final AtomicBoolean pumpScheduled = new AtomicBoolean();
    private final AtomicBoolean closed = new AtomicBoolean();

    public InstancePoolManager() {
        System.out.println("[METEUS] Instance pool initializing (UHC/CRYSTAL/MACE): size="
                + POOL_SIZE + ", concurrent-loads=" + MAX_CONCURRENT_INITIALIZATIONS
                + ", processors=" + PROCESSORS + ", maxHeapMiB=" + MAX_HEAP_MIB);

        // Main has not started the network/tick loop yet, so configuring the
        // first bounded batch here is deterministic and avoids a cold first tick.
        pumpInitializers();
    }

    static int calculatePoolSize(int processors, long maxHeapMiB) {
        int cpuBound = Math.max(4, processors * 2);
        int heapBound = (int) Math.max(4L, (maxHeapMiB - 512L) / 128L);
        return Math.clamp(Math.min(cpuBound, heapBound), 4, 50);
    }

    private void pumpInitializers() {
        pumpScheduled.set(false);
        if (closed.get()) return;

        while (initializing.get() < MAX_CONCURRENT_INITIALIZATIONS
                && pool.size() + initializing.get() < POOL_SIZE) {
            initializing.incrementAndGet();

            final InstanceContainer instance;
            try {
                instance = configureNewInstance();
            } catch (Throwable failure) {
                initializing.decrementAndGet();
                SafeLog.warn("Failed to configure a pooled arena", failure);
                break;
            }

            preloadChunks(instance).whenComplete((ignored, failure) ->
                    scheduleOnServerThread(() ->
                            finishInitialization(instance, failure)));
        }
    }

    private InstanceContainer configureNewInstance() {
        InstanceContainer instance =
                MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setGenerator(unit -> {
            unit.modifier().fillBiome(
                    net.minestom.server.world.biome.Biome.PLAINS);
            unit.modifier().fillHeight(-64, -63, Block.BEDROCK);
            unit.modifier().fillHeight(-63, 0, Block.DIRT);
            unit.modifier().fillHeight(0, 1, Block.GRASS_BLOCK);
        });
        instance.setTimeRate(0);
        instance.setTime(6000);
        instance.setWorldBorder(instance.getWorldBorder()
                .withCenter(0, 0)
                .withDiameter(BORDER_RADIUS * 2));
        configureExplosion(instance);
        return instance;
    }

    private CompletableFuture<Void> preloadChunks(InstanceContainer instance) {
        int chunkRadius = PRELOAD_RADIUS / 16 + 1;
        List<CompletableFuture<?>> loads =
                new ArrayList<>((chunkRadius * 2 + 1) * (chunkRadius * 2 + 1));
        for (int x = -chunkRadius; x <= chunkRadius; x++) {
            for (int z = -chunkRadius; z <= chunkRadius; z++) {
                loads.add(instance.loadChunk(x, z));
            }
        }
        return CompletableFuture.allOf(
                loads.toArray(CompletableFuture[]::new));
    }

    private void finishInitialization(InstanceContainer instance,
                                      Throwable failure) {
        initializing.decrementAndGet();

        if (closed.get() || failure != null || pool.size() >= POOL_SIZE) {
            if (failure != null) {
                SafeLog.warn("Failed to preload a pooled arena", failure);
            }
            unregisterIfEmpty(instance);
        } else {
            pool.add(instance);
            int completed = completedInitializations.incrementAndGet();
            if (completed % 5 == 0 || pool.size() == POOL_SIZE) {
                System.out.println("[METEUS] Arena pool ready: "
                        + pool.size() + "/" + POOL_SIZE);
            }
        }

        pumpInitializers();
    }

    private void scheduleOnServerThread(Runnable action) {
        if (closed.get()) return;
        MinecraftServer.getSchedulerManager().scheduleNextTick(action);
    }

    private void requestReplenish() {
        if (closed.get() || !pumpScheduled.compareAndSet(false, true)) return;
        scheduleOnServerThread(this::pumpInitializers);
    }

    private void configureExplosion(InstanceContainer instance) {
        instance.setExplosionSupplier(new Vanilla121ExplosionSupplier());
    }

    /**
     * Returns a ready arena without ever blocking a gameplay thread.
     *
     * <p>If a burst temporarily consumes the preloaded reserve, an emergency
     * arena is configured synchronously and its surrounding chunks continue
     * loading through Minestom's own asynchronous loader. Player placement
     * already waits for the destination chunk, so this is safe; it only loses
     * the latency advantage of preloading for that one match.</p>
     */
    public InstanceContainer acquireInstance() {
        InstanceContainer instance;
        while ((instance = pool.poll()) != null) {
            if (MinecraftServer.getInstanceManager().getInstances()
                    .contains(instance)) {
                break;
            }
        }

        if (instance == null) {
            System.err.println("[WARN] Arena pool exhausted; using a "
                    + "nonblocking emergency arena.");
            instance = configureNewInstance();
            InstanceContainer emergency = instance;
            preloadChunks(emergency).exceptionally(failure -> {
                SafeLog.warn("Emergency arena preload failed", failure);
                return null;
            });
            requestReplenish();
        }

        totalAcquired.incrementAndGet();
        acquired.add(instance);
        return instance;
    }

    public void releaseInstance(InstanceContainer instance, boolean recycle) {
        if (instance == null) return;
        if (!instance.getPlayers().isEmpty()) {
            deferReleaseUntilEmpty(instance, recycle);
            return;
        }
        releaseEmptyInstance(instance, recycle);
    }

    private void deferReleaseUntilEmpty(InstanceContainer instance,
                                        boolean recycle) {
        if (!acquired.contains(instance) || !pendingRelease.add(instance)) return;

        MinecraftServer.getSchedulerManager().submitTask(
                new java.util.function.Supplier<>() {
                    private int attempts;

                    @Override
                    public TaskSchedule get() {
                        if (!acquired.contains(instance)) {
                            pendingRelease.remove(instance);
                            return TaskSchedule.stop();
                        }
                        if (instance.getPlayers().isEmpty()) {
                            pendingRelease.remove(instance);
                            releaseEmptyInstance(instance, recycle);
                            return TaskSchedule.stop();
                        }
                        if (++attempts >= 200) {
                            pendingRelease.remove(instance);
                            System.err.println("[WARN] Arena release timed out "
                                    + "with players still inside; keeping it isolated.");
                            return TaskSchedule.stop();
                        }
                        return TaskSchedule.tick(1);
                    }
                });
    }

    private void releaseEmptyInstance(InstanceContainer instance,
                                      boolean recycle) {
        if (!acquired.remove(instance)) return;

        instance.getEntities().forEach(entity -> {
            if (!(entity instanceof net.minestom.server.entity.Player)) {
                entity.remove();
            }
        });

        if (recycle && !closed.get() && pool.size() < POOL_SIZE) {
            pool.add(instance);
        } else {
            unregisterIfEmpty(instance);
            requestReplenish();
        }
    }

    private void unregisterIfEmpty(InstanceContainer instance) {
        if (!instance.isRegistered() || !instance.getPlayers().isEmpty()) return;
        MinecraftServer.getInstanceManager().unregisterInstance(instance);
    }

    public void releaseInstance(InstanceContainer instance) {
        releaseInstance(instance, true);
    }

    public int getPoolSize() {
        return pool.size();
    }

    public int getTotalAcquired() {
        return totalAcquired.get();
    }

    public void close() {
        if (!closed.compareAndSet(false, true)) return;
        pendingRelease.clear();
        pool.clear();
    }
}
