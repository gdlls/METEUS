package org.qoneq.minestom.manager;

import io.github.togar2.pvp.feature.CombatFeatures;
import net.minestom.server.MinecraftServer;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.block.Block;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;

import java.util.Queue;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Instance pool with 25 pre-loaded combat instances for UHC/CRYSTAL kits.
 * Background preloader replenishes instances after release to maintain pool size.
 * Most kits (SWORD/BOW/AXE) use shared FFA instances via WorldManager.
 */
public class InstancePoolManager {

    // Fixed pool size - UHC/CRYSTAL only, most kits use shared FFA instances
    private static final int POOL_SIZE = 50;  // 50 pre-loaded instances (sufficient for UHC/CRYSTAL duels)
    
    private static final int BORDER_RADIUS = 75;
    private static final int BORDER_MIN_Y = -64;
    private static final int BORDER_MAX_Y = 100;
    private static final int BORDER_THICKNESS = 3;
    private static final int PRELOAD_RADIUS = 75;

    private final Queue<InstanceContainer> pool = new ConcurrentLinkedQueue<>();
    private final ExecutorService executor = Executors.newVirtualThreadPerTaskExecutor();
    private final AtomicBoolean replenishing = new AtomicBoolean(false);
    private final AtomicInteger totalAcquired = new AtomicInteger(0);

    public InstancePoolManager(WorldManager worldManager, RegionManager regionManager) {
        System.out.println("[METEUS] Instance pool initializing (UHC/CRYSTAL only)... size=" + POOL_SIZE);

        // Preload 25 instances at startup
        AtomicInteger completed = new AtomicInteger(0);
        CompletableFuture<?>[] futures = new CompletableFuture[POOL_SIZE];

        for (int i = 0; i < POOL_SIZE; i++) {
            futures[i] = CompletableFuture.runAsync(() -> {
                InstanceContainer instance = createNewInstance();
                pool.add(instance);
                int done = completed.incrementAndGet();
                if (done % 5 == 0 || done == POOL_SIZE) {
                    System.out.println("[METEUS] Pool loading: " + done + "/" + POOL_SIZE);
                }
            }, executor);
        }

        CompletableFuture.allOf(futures).thenRun(() -> {
            System.out.println("[SUCCESS] Instance pool ready: " + pool.size() + " instances (UHC/CRYSTAL only)");
        });
    }

    private InstanceContainer createNewInstance() {
        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setGenerator(unit -> {
            unit.modifier().fillBiome(net.minestom.server.world.biome.Biome.PLAINS);
            unit.modifier().fillHeight(-64, -63, Block.BEDROCK);
            unit.modifier().fillHeight(-63, 0, Block.DIRT);
            unit.modifier().fillHeight(0, 1, Block.GRASS_BLOCK);
        });
        instance.setTimeRate(0);
        instance.setTime(6000);

        // Use WorldBorder instead of physical barrier blocks for massive memory savings
        instance.setWorldBorder(instance.getWorldBorder().withCenter(0, 0).withDiameter(BORDER_RADIUS * 2));

        applyCombatFeatures(instance);
        preloadChunks(instance);

        return instance;
    }

    private void preloadChunks(InstanceContainer instance) {
        int chunkRadius = (PRELOAD_RADIUS / 16) + 1;
        for (int x = -chunkRadius; x <= chunkRadius; x++) {
            for (int z = -chunkRadius; z <= chunkRadius; z++) {
                instance.loadChunk(x, z);
            }
        }
    }



    public void applyCombatFeatures(InstanceContainer instance) {
        @SuppressWarnings("unchecked")
        EventNode<Event> node = (EventNode<Event>) (Object) instance.eventNode();

        io.github.togar2.pvp.feature.CombatFeatureSet featureSet = CombatFeatures.modernVanilla();
        featureSet.init((EventNode) node);
        instance.setExplosionSupplier(new org.qoneq.minestom.combat.Vanilla121ExplosionSupplier());
    }

    public InstanceContainer acquireInstance() {
        InstanceContainer instance = pool.poll();

        if (instance != null && !MinecraftServer.getInstanceManager().getInstances().contains(instance)) {
            instance = null;
        }

        if (instance == null) {
            // Fallback: create on-demand if pool exhausted (should rarely happen with background preloader)
            System.out.println("[WARN] Pool exhausted, creating instance on-demand...");
            instance = createNewInstance();
        }

        totalAcquired.incrementAndGet();
        return instance;
    }

    private void replenishAsync() {
        if (pool.size() >= POOL_SIZE || !replenishing.compareAndSet(false, true)) return;

        CompletableFuture.runAsync(() -> {
            try {
                int toCreate = Math.min(5, POOL_SIZE - pool.size());
                for (int i = 0; i < toCreate; i++) {
                    if (pool.size() >= POOL_SIZE) break;
                    InstanceContainer instance = createNewInstance();
                    pool.add(instance);
                }
            } finally {
                replenishing.set(false);
            }
        }, executor);
    }

    public void releaseInstance(InstanceContainer instance, boolean recycle) {
        if (instance == null) return;

        // Fast entity cleanup
        instance.getEntities().forEach(entity -> {
            if (!(entity instanceof net.minestom.server.entity.Player)) {
                entity.remove();
            }
        });

        // Always recycle back to pool
        if (pool.size() < POOL_SIZE) {
            pool.add(instance);
            // Trigger background preloader to replenish pool
            replenishAsync();
        } else {
            MinecraftServer.getInstanceManager().unregisterInstance(instance);
        }
    }

    public void releaseInstance(InstanceContainer instance) {
        releaseInstance(instance, true);  // Default to recycle
    }

    public int getPoolSize() {
        return pool.size();
    }

    public int getTotalAcquired() {
        return totalAcquired.get();
    }
}
