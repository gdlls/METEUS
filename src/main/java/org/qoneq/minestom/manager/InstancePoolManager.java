package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.combat.Vanilla121ExplosionSupplier;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.util.SafeLog;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Resource-aware pool of preloaded, isolated flat arenas, per kit type.
 */
public final class InstancePoolManager {
    private static final int PROCESSORS = Runtime.getRuntime().availableProcessors();
    private static final int PER_KIT_POOL_SIZE = 5;
    private static final int MAX_CONCURRENT_INITIALIZATIONS = Math.clamp(PROCESSORS / 2, 1, 4);
    private static final PVPKit[] POOLED_KITS = {PVPKit.UHC, PVPKit.CRYSTAL, PVPKit.MACE};
    private static final int PRELOAD_RADIUS = 75;

    private final Map<PVPKit, Queue<InstanceContainer>> pools = new ConcurrentHashMap<>();
    private final Set<InstanceContainer> acquired = ConcurrentHashMap.newKeySet();
    private final Set<InstanceContainer> pendingRelease = ConcurrentHashMap.newKeySet();
    private final Map<PVPKit, AtomicInteger> initializing = new ConcurrentHashMap<>();
    private final Map<InstanceContainer, PVPKit> instanceKits = new ConcurrentHashMap<>();

    private final AtomicInteger totalAcquired = new AtomicInteger();
    private final AtomicBoolean pumpScheduled = new AtomicBoolean();
    private final AtomicBoolean closed = new AtomicBoolean();

    public InstancePoolManager() {
        System.out.println("[METEUS] Instance pool initializing for kits: UHC, CRYSTAL, MACE. 5 instances each.");

        for (PVPKit kit : POOLED_KITS) {
            pools.put(kit, new ConcurrentLinkedQueue<>());
            initializing.put(kit, new AtomicInteger(0));
        }

        pumpInitializers();
    }

    private void pumpInitializers() {
        pumpScheduled.set(false);
        if (closed.get()) return;

        int currentLoading = initializing.values().stream().mapToInt(AtomicInteger::get).sum();

        for (PVPKit kit : POOLED_KITS) {
            Queue<InstanceContainer> pool = pools.get(kit);
            AtomicInteger initCount = initializing.get(kit);

            while (currentLoading < MAX_CONCURRENT_INITIALIZATIONS && pool.size() + initCount.get() < PER_KIT_POOL_SIZE) {
                initCount.incrementAndGet();
                currentLoading++;

                final InstanceContainer instance;
                try {
                    instance = configureNewInstance(kit);
                    instanceKits.put(instance, kit);
                } catch (Throwable failure) {
                    initCount.decrementAndGet();
                    currentLoading--;
                    SafeLog.warn("Failed to configure a pooled arena for " + kit, failure);
                    break;
                }

                preloadChunks(instance).whenComplete((ignored, failure) ->
                        scheduleOnServerThread(() -> finishInitialization(kit, instance, failure)));
            }
        }
    }

    private InstanceContainer configureNewInstance(PVPKit kit) {
        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);

        instance.setGenerator(org.qoneq.minestom.util.DuelArenaGenerator.create());

        instance.setTimeRate(0);
        instance.setTime(1000);
        instance.setWorldBorder(instance.getWorldBorder().withCenter(0, 0).withDiameter(org.qoneq.minestom.util.DuelArenaGenerator.HALF * 2));
        instance.setExplosionSupplier(new Vanilla121ExplosionSupplier());
        return instance;
    }

    private CompletableFuture<Void> preloadChunks(InstanceContainer instance) {
        int chunkRadius = PRELOAD_RADIUS / 16 + 1;
        List<CompletableFuture<?>> loads = new ArrayList<>((chunkRadius * 2 + 1) * (chunkRadius * 2 + 1));
        for (int x = -chunkRadius; x <= chunkRadius; x++) {
            for (int z = -chunkRadius; z <= chunkRadius; z++) {
                loads.add(instance.loadChunk(x, z));
            }
        }
        return CompletableFuture.allOf(loads.toArray(CompletableFuture[]::new));
    }

    private void finishInitialization(PVPKit kit, InstanceContainer instance, Throwable failure) {
        AtomicInteger initCount = initializing.get(kit);
        initCount.decrementAndGet();

        Queue<InstanceContainer> pool = pools.get(kit);

        if (closed.get() || failure != null || pool.size() >= PER_KIT_POOL_SIZE) {
            if (failure != null) {
                SafeLog.warn("Failed to preload a pooled arena for " + kit, failure);
            }
            instanceKits.remove(instance);
            unregisterIfEmpty(instance);
        } else {
            pool.add(instance);
            if (pool.size() == PER_KIT_POOL_SIZE) {
                System.out.println("[METEUS] Arena pool for " + kit.name() + " ready: " + pool.size() + "/" + PER_KIT_POOL_SIZE);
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

    public InstanceContainer acquireInstance(PVPKit requestedKit) {
        final PVPKit kit;
        if (!pools.containsKey(requestedKit)) {
            SafeLog.warn("acquireInstance called for unpooled kit: " + requestedKit + ". Using MACE pool fallback.", null);
            kit = PVPKit.MACE;
        } else {
            kit = requestedKit;
        }

        Queue<InstanceContainer> pool = pools.get(kit);
        InstanceContainer instance;
        while ((instance = pool.poll()) != null) {
            if (MinecraftServer.getInstanceManager().getInstances().contains(instance)) {
                break;
            }
        }

        if (instance == null) {
            System.err.println("[WARN] Arena pool exhausted for " + kit + "; using emergency arena.");
            instance = configureNewInstance(kit);
            instanceKits.put(instance, kit);
            preloadChunks(instance).exceptionally(failure -> {
                SafeLog.warn("Emergency arena preload failed for " + kit, failure);
                return null;
            });
        }

        requestReplenish();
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

    private void deferReleaseUntilEmpty(InstanceContainer instance, boolean recycle) {
        if (!acquired.contains(instance) || !pendingRelease.add(instance)) return;

        MinecraftServer.getSchedulerManager().submitTask(new java.util.function.Supplier<>() {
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
                    System.err.println("[WARN] Arena release timed out with players still inside; keeping it isolated.");
                    return TaskSchedule.stop();
                }
                return TaskSchedule.tick(1);
            }
        });
    }

    private void releaseEmptyInstance(InstanceContainer instance, boolean recycle) {
        if (!acquired.remove(instance)) return;

        instance.getEntities().forEach(entity -> {
            if (!(entity instanceof net.minestom.server.entity.Player)) {
                if (entity instanceof io.github.togar2.pvp.entity.projectile.CustomEntityProjectile projectile) {
                    projectile.setShooter(null);
                }
                entity.remove();
            }
        });

        instanceKits.remove(instance);
        unregisterIfEmpty(instance);
        requestReplenish();
    }

    private void unregisterIfEmpty(InstanceContainer instance) {
        if (!instance.isRegistered() || !instance.getPlayers().isEmpty()) return;
        MinecraftServer.getInstanceManager().unregisterInstance(instance);
    }

    public void releaseInstance(InstanceContainer instance) {
        releaseInstance(instance, true);
    }

    public int getPoolSize() {
        return pools.values().stream().mapToInt(Queue::size).sum();
    }

    public int getTotalAcquired() {
        return totalAcquired.get();
    }

    public void close() {
        if (!closed.compareAndSet(false, true)) return;
        pendingRelease.clear();
        for (Queue<InstanceContainer> pool : pools.values()) {
            pool.clear();
        }
    }
}
