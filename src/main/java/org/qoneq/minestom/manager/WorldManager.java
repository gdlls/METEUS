package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.Instance;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import java.util.Map;
import java.util.List;
import java.util.ArrayList;
import java.nio.file.Paths;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;
import org.qoneq.minestom.kit.PVPKit;

public class WorldManager {
    private static final String LOBBY_WORLD = "lobby";
    private static final String KIT_ARENA_WORLD = "kit_arena";

    private final Map<String, InstanceContainer> instances = new ConcurrentHashMap<>();
    private final Map<String, List<InstanceContainer>> activeMaps = new ConcurrentHashMap<>();
    private final java.util.Set<net.minestom.server.instance.Instance> ffaInstances = ConcurrentHashMap.newKeySet();
    private RegionManager regionManager;
    private InstanceContainer lobby;
    private Pos lobbySpawn = LOBBY_SPAWN;
    private Pos kitArenaSpawn = KIT_ARENA_SPAWN;
    
    // FFA SharedInstances for isolating players by Kit
    private final Map<PVPKit, net.minestom.server.instance.SharedInstance> ffaKitInstances = new ConcurrentHashMap<>();
    // 2-7: kit별 shared instance player count. 0이 되면 releaseKitInstance로 unregister.
    private final Map<PVPKit, java.util.concurrent.atomic.AtomicInteger> ffaPlayerCountPerKit =
            new ConcurrentHashMap<>();
    // 5-3: warm cache — release 후 5분 이내 재요청 시 즉시 재사용 (cold start 5-10초 절약).
    private static final long WARM_CACHE_TTL_MILLIS = 5 * 60 * 1000L;
    private final Map<PVPKit, Long> lastReleaseTimestamp = new ConcurrentHashMap<>();
    
    // Spawn points for Minecraft worlds.
    public static final Pos LOBBY_SPAWN = new Pos(584.5, 89.0, -39.5, -90f, 0f);
    public static final Pos PVP_ARENA_SPAWN = new Pos(0.5, 1.0, 0.5);
    public static final Pos KIT_ARENA_SPAWN = new Pos(311.5, 65.0, 497.5, 0f, 0f);
    
    // Kit-based instance load balancing
    private final Map<PVPKit, List<InstanceContainer>> kitInstances = new ConcurrentHashMap<>();
    private final Map<PVPKit, List<InstanceContainer>> duelInstances = new ConcurrentHashMap<>();
    private final Map<InstanceContainer, AtomicInteger> instancePlayerCount = new ConcurrentHashMap<>();
    private static final int MAX_PLAYERS_PER_INSTANCE = 50;
    private static final int MAX_INSTANCES_PER_KIT = 10;

    public void init(RegionManager regionManager) {
        this.regionManager = regionManager;
        
        // Automated instance player count tracking
        MinecraftServer.getGlobalEventHandler().addListener(net.minestom.server.event.instance.AddEntityToInstanceEvent.class, event -> {
            if (event.getEntity() instanceof Player && event.getInstance() instanceof InstanceContainer container) {
                onPlayerJoinInstance(container);
            }
        });
        MinecraftServer.getGlobalEventHandler().addListener(net.minestom.server.event.instance.RemoveEntityFromInstanceEvent.class, event -> {
            if (event.getEntity() instanceof Player && event.getInstance() instanceof InstanceContainer container) {
                onPlayerLeaveInstance(container);
            }
        });

        // Prefer the bundled schematics so the shaded JAR is actually standalone.
        // Existing Anvil folders remain a compatibility fallback for deployments
        // that intentionally replace the bundled maps.
        lobby = createSchematicInstance("/lobby.schematic", LOBBY_WORLD, true);
        instances.put("lobby", lobby);

        // Initialize Default FFA (Sword) from 'pvp_arena' folder
        InstanceContainer ffa = createFfaInstance();
        instances.put("ffa", ffa);
        instances.put("ffa_sword", ffa);
        ffaInstances.add(ffa);
    }

    /**
     * Loads an Anvil world from the specified directory path.
     * Extracts from resources if it doesn't exist locally.
     */
    private InstanceContainer loadAnvilInstance(String path) {
        java.io.File folder = new java.io.File(path);
        if (!folder.exists()) {
            System.out.println("[METEUS] Resource not found on disk, extracting: " + path);
            extractResource(path);
            if (!folder.exists()) {
                throw new IllegalStateException("World '" + path
                        + "' is neither present on disk nor bundled in the JAR");
            }
        }

        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        // Use LightingChunk for better lighting performance and to avoid black spots
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setChunkLoader(new org.qoneq.minestom.util.SafeAnvilLoader(Paths.get(path)));
        instance.setGenerator(unit -> {});
        
        instance.setTimeRate(0);
        instance.setTime(6000);
        
        configureExplosion(instance);

        // Pre-load chunks around spawn synchronously to prevent NPE on unloaded chunks
        Pos spawnPos = path.equals(LOBBY_WORLD) ? LOBBY_SPAWN : getKitArenaSpawn();
        preloadSpawnChunks(instance, spawnPos);
        
        org.qoneq.minestom.util.VanillaBlockUpdater.updateInstance(instance);

        return instance;
    }

    private InstanceContainer createSchematicInstance(String resourcePath, String fallbackWorld,
            boolean lobbyMap) {
        java.io.File fallback = new java.io.File(fallbackWorld);
        if (fallback.exists() && fallback.isDirectory()) {
            System.out.println("[METEUS] Found local Anvil map for " + fallbackWorld + ", using it instead of bundled schematic.");
            return loadAnvilInstance(fallbackWorld);
        }

        if (WorldManager.class.getResource(resourcePath) == null) {
            return loadAnvilInstance(fallbackWorld);
        }

        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setChunkLoader(new org.qoneq.minestom.util.SafeAnvilLoader(Paths.get(fallbackWorld)));
        instance.setGenerator(unit -> {});
        instance.setTimeRate(0);
        instance.setTime(6000);
        configureExplosion(instance);
        try {
            Pos computedSpawn = org.qoneq.minestom.util.SchematicLoader
                    .installFromResource(resourcePath, instance);
            if (lobbyMap) {
                lobbySpawn = LOBBY_SPAWN;
            } else {
                kitArenaSpawn = computedSpawn;
            }
            preloadSpawnChunks(instance, computedSpawn);
            
            org.qoneq.minestom.util.VanillaBlockUpdater.updateInstance(instance);
            
            // Save the newly loaded schematic to Anvil format right away
            instance.saveChunksToStorage().join();
            System.out.println("[METEUS] Saved schematic " + resourcePath + " to Anvil folder " + fallbackWorld);
            
            return instance;
        } catch (java.io.IOException | RuntimeException e) {
            MinecraftServer.getInstanceManager().unregisterInstance(instance);
            if (fallback.isDirectory()) {
                org.qoneq.minestom.util.SafeLog.warn(
                        "Failed to load " + resourcePath + "; using Anvil fallback", e);
                return loadAnvilInstance(fallbackWorld);
            }
            throw new IllegalStateException("Failed to initialize bundled world " + resourcePath, e);
        }
    }

    private void extractResource(String path) {
        try {
            java.net.URL resource = getClass().getClassLoader().getResource(path);
            if (resource == null) {
                System.err.println("[WARN] Resource folder not found in JAR: " + path);
                return;
            }

            java.net.URLConnection resConn = resource.openConnection();
            if (resConn instanceof java.net.JarURLConnection jarConn) {
                try (java.util.zip.ZipFile zipFile = jarConn.getJarFile()) {
                    java.util.Enumeration<? extends java.util.zip.ZipEntry> entries = zipFile.entries();
                    
                    int extractionWorkers = Math.clamp(
                            Runtime.getRuntime().availableProcessors() / 2, 1, 4);
                    try (var executor = java.util.concurrent.Executors.newFixedThreadPool(
                            extractionWorkers,
                            Thread.ofPlatform().daemon()
                                    .name("resource-extract-", 0).factory())) {
                        java.nio.file.Path extractionRoot = Paths.get("").toAbsolutePath().normalize();
                        java.util.List<java.util.concurrent.Future<?>> copies =
                                new java.util.ArrayList<>();
                        while (entries.hasMoreElements()) {
                            java.util.zip.ZipEntry entry = entries.nextElement();
                            String name = entry.getName();
                            
                            if (name.startsWith(path + "/") && !entry.isDirectory()) {
                                copies.add(executor.submit(() -> {
                                    try {
                                        java.nio.file.Path target = extractionRoot.resolve(name).normalize();
                                        if (!target.startsWith(extractionRoot)) {
                                            throw new java.io.IOException(
                                                    "Refusing archive entry outside extraction root: " + name);
                                        }
                                        if (java.nio.file.Files.exists(target)) return;
                                        
                                        java.nio.file.Files.createDirectories(target.getParent());
                                        try (java.io.InputStream is = zipFile.getInputStream(entry)) {
                                            java.nio.file.Files.copy(is, target, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                                        }
                                    } catch (java.io.IOException failure) {
                                        throw new java.io.UncheckedIOException(
                                                "Failed to extract " + name,
                                                failure);
                                    }
                                }));
                            }
                        }
                        for (java.util.concurrent.Future<?> copy : copies) {
                            try {
                                copy.get();
                            } catch (InterruptedException interrupted) {
                                Thread.currentThread().interrupt();
                                throw interrupted;
                            } catch (java.util.concurrent.ExecutionException failure) {
                                throw new java.io.IOException(
                                        "Resource extraction failed",
                                        failure.getCause());
                            }
                        }
                    }
                }
            } else {
                // Development environment (files are in target/classes)
                java.io.File sourceFolder = new java.io.File(resource.toURI());
                if (sourceFolder.exists()) {
                    copyFolder(sourceFolder.toPath(), Paths.get(path));
                }
            }
        } catch (Exception e) {
            System.err.println("[ERROR] Exception during extraction of " + path);
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    private void copyFolder(java.nio.file.Path source, java.nio.file.Path target) throws java.io.IOException {
        try (java.util.stream.Stream<java.nio.file.Path> paths =
                     java.nio.file.Files.walk(source)) {
            paths.forEach(s -> {
                try {
                    java.nio.file.Path d = target.resolve(source.relativize(s));
                    if (java.nio.file.Files.isDirectory(s)) {
                        java.nio.file.Files.createDirectories(d);
                    } else {
                        java.nio.file.Files.copy(s, d,
                                java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                    }
                } catch (java.io.IOException failure) {
                    throw new java.io.UncheckedIOException(failure);
                }
            });
        } catch (java.io.UncheckedIOException failure) {
            throw failure.getCause();
        }
    }

    private void preloadSpawnChunks(InstanceContainer instance, Pos spawn) {
        int radius = 8; // Load 17x17 chunks around spawn (272x272 blocks area)
        int centerX = (int) spawn.x() >> 4;
        int centerZ = (int) spawn.z() >> 4;

        java.util.List<java.util.concurrent.CompletableFuture<?>> loads =
                new java.util.ArrayList<>((radius * 2 + 1) * (radius * 2 + 1));
        for (int x = -radius; x <= radius; x++) {
            for (int z = -radius; z <= radius; z++) {
                loads.add(instance.loadChunk(centerX + x, centerZ + z));
            }
        }
        // Startup must not expose an incomplete lobby, but Minestom can generate
        // these chunks concurrently instead of serially blocking 169 times.
        java.util.concurrent.CompletableFuture.allOf(
                loads.toArray(java.util.concurrent.CompletableFuture[]::new)).join();
        System.out.println("[METEUS] Preloaded " + ((radius * 2 + 1) * (radius * 2 + 1)) + " chunks for instance (center: " + centerX + "," + centerZ + ")");
    }

    private void configureExplosion(Instance instance) {
        // Combat listeners are attached exactly once to the global event graph
        // in Main. Instance.eventNode() is already a mapped child of that graph;
        // adding the same feature set here would execute damage and item
        // listeners twice for every event.
        instance.setExplosionSupplier(new org.qoneq.minestom.combat.Vanilla121ExplosionSupplier());
    }

    private InstanceContainer createFfaInstance() {
        InstanceContainer ffa = createSchematicInstance(
                "/kit_arena.schematic", KIT_ARENA_WORLD, false);
        ffa.setTag(net.minestom.server.tag.Tag.Boolean("ffa"), true);
        return ffa;
    }

    /**
     * Get FFA instance with smart load balancing - distributes players evenly across instances.
     * 50 players max per instance, creates new instances as needed for even distribution.
     *
     * <p>2-7: refcount 기반 release. kit 인스턴스가 0명이면 1 tick 뒤 unregister.
     * 100개 kit을 동시에 쓰는 일은 없으므로 refcount만으로 충분.</p>
     */
    public net.minestom.server.instance.Instance getFfaInstance(PVPKit kit) {
        if (kit == null) return instances.get("ffa");

        // 2-7: count가 0이고 instance가 cache에 있으면 stale → release
        java.util.concurrent.atomic.AtomicInteger count = ffaPlayerCountPerKit.get(kit);
        if (count != null && count.get() <= 0 && ffaKitInstances.containsKey(kit)) {
            releaseKitInstance(kit);
        }

        return ffaKitInstances.computeIfAbsent(kit, k -> {
            InstanceContainer base = instances.get("ffa");
            net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
            shared.setTag(net.minestom.server.tag.Tag.Boolean("ffa"), true);
            shared.setTag(net.minestom.server.tag.Tag.String("kit"), kit.name());
            configureExplosion(shared);
            ffaInstances.add(shared);
            ffaPlayerCountPerKit.put(k, new java.util.concurrent.atomic.AtomicInteger(0));
            return shared;
        });
    }

    /**
     * 2-7: kit instance release. refcount가 0인 instance를 unregister.
     * 다음 getFfaInstance 호출 시 새로 생성됨.
     */
    public void releaseKitInstance(PVPKit kit) {
        net.minestom.server.instance.SharedInstance shared = ffaKitInstances.remove(kit);
        if (shared == null) return;
        ffaInstances.remove(shared);
        // instance가 등록 해제되려면 모든 player가 떠난 상태여야 함.
        // 안전하게 다음 tick에 unregister.
        MinecraftServer.getSchedulerManager().scheduleTask(() -> {
            if (shared.getPlayers().isEmpty()) {
                MinecraftServer.getInstanceManager().unregisterInstance(shared);
            }
            return net.minestom.server.timer.TaskSchedule.stop();
        }, net.minestom.server.timer.TaskSchedule.tick(1));
    }

    /**
     * 2-7: kit instance refcount 갱신. AddEntity/RemoveEntity 이벤트가
     * SharedInstance인 경우에도 동작하도록 listener에서 호출.
     */
    public void incrementKitPlayerCount(PVPKit kit) {
        ffaPlayerCountPerKit.computeIfAbsent(kit, k -> new java.util.concurrent.atomic.AtomicInteger(0))
                .incrementAndGet();
    }

    public void decrementKitPlayerCount(PVPKit kit) {
        java.util.concurrent.atomic.AtomicInteger count = ffaPlayerCountPerKit.get(kit);
        if (count != null) count.decrementAndGet();
    }


    /**
     * Creates a lightweight SharedInstance for non-map-damaging duels.
     * This ensures players in different duels don't see each other on the same map.
     */
    public net.minestom.server.instance.SharedInstance createDuelSharedInstance(PVPKit kit) {
        if (kit == null || kit.isMapDamaging()) {
            return null; // Caller should use InstancePoolManager for these
        }
        
        List<InstanceContainer> list = duelInstances.computeIfAbsent(kit, k -> new ArrayList<>());
        if (list.isEmpty()) {
            InstanceContainer inst = MinecraftServer.getInstanceManager().createInstanceContainer();
            inst.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
            inst.setGenerator(org.qoneq.minestom.util.DuelArenaGenerator.create());
            inst.setTimeRate(0);
            inst.setTime(6000);
            inst.setWorldBorder(inst.getWorldBorder().withCenter(0, 0).withDiameter(org.qoneq.minestom.util.DuelArenaGenerator.HALF * 2));
            configureExplosion(inst);
            preloadSpawnChunks(inst, PVP_ARENA_SPAWN);
            list.add(inst);
        }
        
        // Use the first container as the base for the SharedInstance
        InstanceContainer base = list.get(0);
        net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
        shared.setTag(net.minestom.server.tag.Tag.Boolean("duel"), true);
        configureExplosion(shared);
        return shared;
    }

    /**
     * Creates a lightweight SharedInstance of a circular platform for SUMO.
     */
    public net.minestom.server.instance.SharedInstance createSumoDuelSharedInstance(PVPKit kit) {
        if (kit == null || kit.isMapDamaging()) {
            return null; // Must use InstancePoolManager to prevent block sharing
        }

        List<InstanceContainer> list = duelInstances.computeIfAbsent(kit, k -> new ArrayList<>());
        if (list.isEmpty()) {
            InstanceContainer inst = MinecraftServer.getInstanceManager().createInstanceContainer();
            inst.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
            inst.setGenerator(org.qoneq.minestom.util.SumoArenaGenerator.create());
            inst.setTimeRate(0);
            inst.setTime(6000);
            inst.setWorldBorder(inst.getWorldBorder().withCenter(0, 0).withDiameter(200));
            configureExplosion(inst);
            // Spawn is around (0, 65, 0)
            preloadSpawnChunks(inst, new Pos(0, 65, 0));
            list.add(inst);
        }

        InstanceContainer base = list.get(0);
        net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
        shared.setTag(net.minestom.server.tag.Tag.Boolean("duel"), true);
        configureExplosion(shared);
        return shared;
    }
    
    /**
     * Track player joining an instance.
     */
    public void onPlayerJoinInstance(InstanceContainer instance) {
        instancePlayerCount.computeIfAbsent(instance, k -> new AtomicInteger(0)).incrementAndGet();
        // 2-7: kit refcount 갱신
        net.minestom.server.tag.Tag<String> kitTag = net.minestom.server.tag.Tag.String("kit");
        String kitName = instance.getTag(kitTag);
        if (kitName != null) {
            try {
                PVPKit kit = PVPKit.valueOf(kitName);
                incrementKitPlayerCount(kit);
            } catch (IllegalArgumentException ignored) { /* 미지의 kit 이름 */ }
        }
    }

    /**
     * Track player leaving an instance.
     */
    public void onPlayerLeaveInstance(InstanceContainer instance) {
        AtomicInteger count = instancePlayerCount.get(instance);
        if (count != null) {
            count.decrementAndGet();
        }
        // 2-7: kit refcount 감소
        net.minestom.server.tag.Tag<String> kitTag = net.minestom.server.tag.Tag.String("kit");
        String kitName = instance.getTag(kitTag);
        if (kitName != null) {
            try {
                PVPKit kit = PVPKit.valueOf(kitName);
                decrementKitPlayerCount(kit);
            } catch (IllegalArgumentException ignored) { /* 미지의 kit 이름 */ }
        }
    }
    
    /**
     * Get current player count for an instance.
     */
    public int getInstancePlayerCount(InstanceContainer instance) {
        return instancePlayerCount.getOrDefault(instance, new AtomicInteger(0)).get();
    }

    private InstanceContainer createFfaInstanceForKit(PVPKit kit) {
        InstanceContainer instance = createFfaInstance();
        instance.setTag(net.minestom.server.tag.Tag.Boolean("can_build"), kit.isMapDamaging());
        String key = "ffa_" + kit.name().toLowerCase() + "_" + System.currentTimeMillis();
        instances.put(key, instance);
        ffaInstances.add(instance);
        return instance;
    }

    /**
     * Mark an instance as being used for duels (players in this instance are in 1v1 duels).
     * This helps distinguish duel usage from FFA usage even on shared instances.
     */
    public void markInstanceAsDuel(InstanceContainer instance) {
        if (instance != null) {
            instance.setTag(net.minestom.server.tag.Tag.Boolean("duel_in_progress"), true);
        }
    }

    /**
     * Check if instance has an active duel in progress.
     */
    public boolean isDuelInProgress(net.minestom.server.instance.Instance instance) {
        if (instance == null) return false;
        Boolean tag = instance.getTag(net.minestom.server.tag.Tag.Boolean("duel_in_progress"));
        return tag != null && tag;
    }

    /**
     * Clear duel in progress tag from instance.
     */
    public void clearDuelMark(InstanceContainer instance) {
        if (instance != null) {
            instance.setTag(net.minestom.server.tag.Tag.Boolean("duel_in_progress"), false);
        }
    }

    public boolean isFfaInstance(net.minestom.server.instance.Instance instance) {
        if (instance == null) return false;
        return ffaInstances.contains(instance);
    }

    public boolean isDuelInstance(net.minestom.server.instance.Instance instance) {
        if (instance == null) return false;
        // Check if it's from the pool or marked as duel
        return isDuelInProgress(instance) || duelInstances.values().stream().anyMatch(l -> l.contains(instance));
    }

    public InstanceContainer getLobby() {
        return lobby;
    }

    public Pos getLobbySpawn() {
        return lobbySpawn;
    }

    public Pos getPvpArenaSpawn() {
        return PVP_ARENA_SPAWN;
    }

    public Pos getKitArenaSpawn() {
        return kitArenaSpawn;
    }

    public InstanceContainer getInstance(String name) {
        return instances.get(name.toLowerCase());
    }

    public InstanceContainer getAvailableMap(String kitName) {
        activeMaps.putIfAbsent(kitName, new ArrayList<>());

        for (InstanceContainer instance : activeMaps.get(kitName)) {
            if (instance.getPlayers().isEmpty()) {
                return instance;
            }
        }

        return createMapInstance(kitName);
    }

    private InstanceContainer createMapInstance(String kitName) {
        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setGenerator(org.qoneq.minestom.util.DuelArenaGenerator.create());
        instance.setTimeRate(0);
        instance.setTime(6000);
        instance.setWorldBorder(instance.getWorldBorder().withCenter(0, 0).withDiameter(org.qoneq.minestom.util.DuelArenaGenerator.HALF * 2));
        configureExplosion(instance);
        preloadSpawnChunks(instance, PVP_ARENA_SPAWN);
        activeMaps.get(kitName).add(instance);
        return instance;
    }

    public void deleteMap(InstanceContainer instance) {
        if (instance != null) {
            instancePlayerCount.remove(instance);
            MinecraftServer.getInstanceManager().unregisterInstance(instance);
            for (List<InstanceContainer> list : activeMaps.values()) {
                list.remove(instance);
            }
        }
    }

    public void removeInstanceTracking(Instance instance) {
        if (instance != null) {
            instancePlayerCount.remove(instance);
        }
    }

    public void setSpawnPoint(String mapName, Pos position) {
    }

    public void saveAllInstances() {
        for (InstanceContainer instance : instances.values()) {
            if (instance.getChunkLoader() != null) {
                System.out.println("[METEUS] Saving chunks for instance...");
                instance.saveChunksToStorage().join();
                System.out.println("[METEUS] Chunks saved.");
            }
        }
    }
}
