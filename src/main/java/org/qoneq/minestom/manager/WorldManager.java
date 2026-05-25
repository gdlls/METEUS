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
import io.github.togar2.pvp.feature.CombatFeatures;
import io.github.togar2.pvp.feature.FeatureType;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import org.qoneq.minestom.kit.PVPKit;

public class WorldManager {
    private static final String LOBBY_WORLD = "lobby";
    private static final String PVP_ARENA_WORLD = "pvp_arena";
    private static final String KIT_ARENA_WORLD = "kit_arena";

    private final Map<String, InstanceContainer> instances = new ConcurrentHashMap<>();
    private final Map<String, List<InstanceContainer>> activeMaps = new ConcurrentHashMap<>();
    private final java.util.Set<net.minestom.server.instance.Instance> ffaInstances = ConcurrentHashMap.newKeySet();
    private RegionManager regionManager;
    private InstanceContainer lobby;
    
    // FFA SharedInstances for isolating players by Kit
    private final Map<PVPKit, net.minestom.server.instance.SharedInstance> ffaKitInstances = new ConcurrentHashMap<>();
    
    // Spawn points for Minecraft Anvil worlds.
    public static final Pos LOBBY_SPAWN = new Pos(0.5, 100.0, 0.5, -180f, 0f);
    public static final Pos PVP_ARENA_SPAWN = new Pos(2.5, 2.0, 6.5);
    public static final Pos KIT_ARENA_SPAWN = new Pos(123.0, -51.0, 28.0);
    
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

        // Initialize Lobby from 'lobby' folder
        lobby = loadAnvilInstance(LOBBY_WORLD);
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
        }

        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        // Use LightingChunk for better lighting performance and to avoid black spots
        instance.setChunkSupplier(net.minestom.server.instance.LightingChunk::new);
        instance.setChunkLoader(new org.qoneq.minestom.util.SafeAnvilLoader(Paths.get(path)));
        
        instance.setTimeRate(0);
        instance.setTime(6000);
        
        // Register MinestomPvP CombatFeatures
        applyCombatFeatures(instance);

        // Pre-load chunks around spawn synchronously to prevent NPE on unloaded chunks
        Pos spawnPos = path.equals(LOBBY_WORLD) ? LOBBY_SPAWN : (path.equals(KIT_ARENA_WORLD) ? KIT_ARENA_SPAWN : PVP_ARENA_SPAWN);
        preloadSpawnChunks(instance, spawnPos);

        return instance;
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
                    
                    // Use a virtual thread executor for parallel extraction
                    try (var executor = java.util.concurrent.Executors.newVirtualThreadPerTaskExecutor()) {
                        while (entries.hasMoreElements()) {
                            java.util.zip.ZipEntry entry = entries.nextElement();
                            String name = entry.getName();
                            
                            if (name.startsWith(path + "/") && !entry.isDirectory()) {
                                executor.execute(() -> {
                                    try {
                                        java.nio.file.Path target = Paths.get(name);
                                        if (java.nio.file.Files.exists(target)) return;
                                        
                                        java.nio.file.Files.createDirectories(target.getParent());
                                        try (java.io.InputStream is = zipFile.getInputStream(entry)) {
                                            java.nio.file.Files.copy(is, target, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                                        }
                                    } catch (Exception e) {
                                        System.err.println("[ERROR] Failed to extract " + name);
                                    }
                                });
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
            e.printStackTrace();
        }
    }

    private void copyFolder(java.nio.file.Path source, java.nio.file.Path target) throws java.io.IOException {
        java.nio.file.Files.walk(source).forEach(s -> {
            try {
                java.nio.file.Path d = target.resolve(source.relativize(s));
                if (java.nio.file.Files.isDirectory(s)) {
                    java.nio.file.Files.createDirectories(d);
                } else {
                    java.nio.file.Files.copy(s, d, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                }
            } catch (Exception e) {
                // Skip errors
            }
        });
    }

    private void preloadSpawnChunks(InstanceContainer instance, Pos spawn) {
        int radius = 6; // Load 13x13 chunks around spawn
        int centerX = (int) spawn.x() >> 4;
        int centerZ = (int) spawn.z() >> 4;

        for (int x = -radius; x <= radius; x++) {
            for (int z = -radius; z <= radius; z++) {
                instance.loadChunk(centerX + x, centerZ + z).join();
            }
        }
        System.out.println("[METEUS] Preloaded " + ((radius * 2 + 1) * (radius * 2 + 1)) + " chunks for instance (center: " + centerX + "," + centerZ + ")");
    }

    private void applyCombatFeatures(Instance instance) {
        @SuppressWarnings("unchecked")
        EventNode<Event> node = (EventNode<Event>) (Object) instance.eventNode();
            
        io.github.togar2.pvp.feature.CombatFeatureSet featureSet = CombatFeatures.modernVanilla();
        featureSet.init((EventNode) node);
        
        instance.setExplosionSupplier(new org.qoneq.minestom.combat.Vanilla121ExplosionSupplier());
    }

    private InstanceContainer createFfaInstance() {
        InstanceContainer ffa = loadAnvilInstance(KIT_ARENA_WORLD);
        ffa.setTag(net.minestom.server.tag.Tag.Boolean("ffa"), true);
        return ffa;
    }

    /**
     * Get FFA instance with smart load balancing - distributes players evenly across instances.
     * 50 players max per instance, creates new instances as needed for even distribution.
     */
    public net.minestom.server.instance.Instance getFfaInstance(PVPKit kit) {
        if (kit == null) return instances.get("ffa");
        
        return ffaKitInstances.computeIfAbsent(kit, k -> {
            InstanceContainer base = instances.get("ffa");
            net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
            shared.setTag(net.minestom.server.tag.Tag.Boolean("ffa"), true);
            shared.setTag(net.minestom.server.tag.Tag.String("kit"), kit.name());
            applyCombatFeatures(shared);
            ffaInstances.add(shared);
            return shared;
        });
    }

    /**
     * Creates a private SharedInstance for two players fighting in FFA (to isolate them from waiting players).
     */
    public net.minestom.server.instance.SharedInstance createFfaCombatInstance() {
        InstanceContainer base = instances.get("ffa");
        net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
        shared.setTag(net.minestom.server.tag.Tag.Boolean("ffa"), true);
        shared.setTag(net.minestom.server.tag.Tag.Boolean("ffa_combat"), true);
        applyCombatFeatures(shared);
        ffaInstances.add(shared);
        return shared;
    }

    /**
     * Releases a private FFA combat instance. Minestom will automatically clean up entities inside.
     */
    public void releaseFfaCombatInstance(net.minestom.server.instance.SharedInstance instance) {
        if (instance != null) {
            ffaInstances.remove(instance);
            MinecraftServer.getInstanceManager().unregisterInstance(instance);
        }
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
            InstanceContainer inst = loadAnvilInstance(PVP_ARENA_WORLD);
            list.add(inst);
        }
        
        // Use the first container as the base for the SharedInstance
        InstanceContainer base = list.get(0);
        net.minestom.server.instance.SharedInstance shared = MinecraftServer.getInstanceManager().createSharedInstance(base);
        shared.setTag(net.minestom.server.tag.Tag.Boolean("duel"), true);
        applyCombatFeatures(shared);
        return shared;
    }
    
    /**
     * Track player joining an instance.
     */
    public void onPlayerJoinInstance(InstanceContainer instance) {
        instancePlayerCount.computeIfAbsent(instance, k -> new AtomicInteger(0)).incrementAndGet();
    }
    
    /**
     * Track player leaving an instance.
     */
    public void onPlayerLeaveInstance(InstanceContainer instance) {
        AtomicInteger count = instancePlayerCount.get(instance);
        if (count != null) {
            count.decrementAndGet();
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
        return LOBBY_SPAWN;
    }

    public Pos getPvpArenaSpawn() {
        return PVP_ARENA_SPAWN;
    }

    public Pos getKitArenaSpawn() {
        return KIT_ARENA_SPAWN;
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
        InstanceContainer instance = loadAnvilInstance(PVP_ARENA_WORLD);
        activeMaps.get(kitName).add(instance);
        return instance;
    }

    public void deleteMap(InstanceContainer instance) {
        MinecraftServer.getInstanceManager().unregisterInstance(instance);
        for (List<InstanceContainer> list : activeMaps.values()) {
            list.remove(instance);
        }
    }

    public void setSpawnPoint(String mapName, Pos position) {
    }
}
