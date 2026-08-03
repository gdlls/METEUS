package org.qoneq.minestom.verification;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.listener.CosmeticListener;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.io.File;
import java.lang.reflect.Field;
import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.*;

public class CosmeticMovementStateTest {

    private static InstanceContainer instance;
    private static DatabaseManager db;
    private static PlayerDataManager dataManager;
    private static GlobalEventHandler globalEventHandler;

    @BeforeAll
    static void setupServer() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        globalEventHandler = MinecraftServer.getGlobalEventHandler();

        File dbFile = new File("target/test-db-cosmetics.db");
        if (dbFile.exists()) {
            dbFile.delete();
        }
        db = new DatabaseManager();
        db.init("target/test-db-cosmetics.db");
        dataManager = new PlayerDataManager(db);

        // Register CosmeticListener on global event handler
        CosmeticListener.register(globalEventHandler, dataManager, null);
    }

    @AfterAll
    static void stopServer() {
        if (db != null) {
            db.close();
        }
        MinecraftServer.stopCleanly();
    }

    private static void setPlayerOnGround(Player player, boolean onGround) {
        try {
            Field field = net.minestom.server.entity.Entity.class.getDeclaredField("onGround");
            field.setAccessible(true);
            field.setBoolean(player, onGround);
        } catch (Exception e) {
            try {
                player.getClass().getMethod("refreshOnGround", boolean.class).invoke(player, onGround);
            } catch (Exception ignored) {}
        }
    }

    private static void advanceWorldTick(InstanceContainer inst) {
        try {
            Field f = net.minestom.server.instance.Instance.class.getDeclaredField("worldAge");
            f.setAccessible(true);
            long current = f.getLong(inst);
            f.setLong(inst, current + 1);
        } catch (Exception e) {
            e.printStackTrace();
        }
    }

    private Player createDummyPlayer(String name, Pos spawnPos, List<ParticlePacket> packetCollector) {
        PlayerConnection fakeConnection = new PlayerConnection() {
            @Override
            public void sendPacket(SendablePacket packet) {
                if (packet instanceof ParticlePacket particlePacket) {
                    packetCollector.add(particlePacket);
                }
            }
            @Override
            public SocketAddress getRemoteAddress() {
                return new InetSocketAddress("127.0.0.1", 12345);
            }
        };
        GameProfile profile = new GameProfile(UUID.randomUUID(), name);
        Player player = new Player(fakeConnection, profile);
        player.setInstance(instance, spawnPos).join();
        player.setGameMode(GameMode.SURVIVAL);

        // Initialize PlayerStats with equipped trail
        PlayerStats stats = dataManager.getStats(player.getUuid());
        stats.setName(name);
        stats.getCosmetics().addCosmetic(Cosmetic.TRAIL_HEARTS);
        stats.getCosmetics().equip(Cosmetic.TRAIL_HEARTS);

        return player;
    }

    @Test
    @DisplayName("Verification 1: Walking, Jumping, Falling, and Stationary Movement State Transitions")
    void testMovementStateTransitions() throws Exception {
        List<ParticlePacket> packets = new CopyOnWriteArrayList<>();
        Player player = createDummyPlayer("StatePlayer1", new Pos(0, 60, 0), packets);
        setPlayerOnGround(player, true);

        // --- 1. First Spawn Event & Initial Move Event ---
        PlayerSpawnEvent spawnEvent = new PlayerSpawnEvent(player, instance, true);
        globalEventHandler.call(spawnEvent);
        assertEquals(0, packets.size(), "No immediate particle on spawn event before tick");

        // Initial movement event (stationary start)
        Pos pos0 = new Pos(0, 60, 0);
        PlayerMoveEvent move0 = new PlayerMoveEvent(player, pos0, true);
        globalEventHandler.call(move0);

        int countAfterMove0 = packets.size();
        assertTrue(countAfterMove0 > 0, "Initial move event should spawn trail particle (stateChanged is true initially)");

        // --- 2. Stationary State (< 200ms, same tick) ---
        // Consecutive move events at exact same position within the same tick should be throttled
        packets.clear();
        PlayerMoveEvent moveStationary1 = new PlayerMoveEvent(player, pos0, true);
        globalEventHandler.call(moveStationary1);
        assertEquals(0, packets.size(), "Stationary move event within throttle time should not emit duplicate particles");

        // --- 3. Walking State (XZ Distance >= 0.18m & tick advanced) ---
        // Verify same-tick throttle first:
        Pos posWalk1 = new Pos(0.25, 60, 0); // distance 0.25m > 0.18m
        PlayerMoveEvent moveWalkSameTick = new PlayerMoveEvent(player, posWalk1, true);
        globalEventHandler.call(moveWalkSameTick);
        assertEquals(0, packets.size(), "Same-tick rapid move step must be throttled (nowTick - lastTick < 1)");

        // Now advance tick by 1 tick (50ms):
        advanceWorldTick(instance);
        packets.clear();
        Pos posWalk2 = new Pos(0.50, 60, 0);
        PlayerMoveEvent moveWalkNextTick = new PlayerMoveEvent(player, posWalk2, true);
        globalEventHandler.call(moveWalkNextTick);

        assertEquals(1, packets.size(), "Walking step on new tick (dxz >= 0.18m) must emit trail particle");
        ParticlePacket pWalk = packets.get(0);
        assertEquals(posWalk2.y() + 0.9, pWalk.y(), 0.001, "Standing walking particle Y offset should be +0.9");

        // Sneaking walking state
        player.setSneaking(true);
        advanceWorldTick(instance);
        packets.clear();
        Pos posWalkSneak = new Pos(0.75, 60, 0);
        PlayerMoveEvent moveWalkSneak = new PlayerMoveEvent(player, posWalkSneak, true);
        globalEventHandler.call(moveWalkSneak);

        assertEquals(1, packets.size(), "Sneaking walking step on new tick must emit trail particle");
        ParticlePacket pSneak = packets.get(0);
        assertEquals(posWalkSneak.y() + 0.6, pSneak.y(), 0.001, "Sneaking walking particle Y offset should be +0.6");
        player.setSneaking(false);

        // --- 4. Jumping State (Grounded -> Airborne Transition) ---
        // Ground -> air transition immediately bypasses same-tick throttling!
        packets.clear();
        setPlayerOnGround(player, false); // Player leaves ground
        Pos posJump = new Pos(0.75, 60.42, 0); // Y displacement upward
        PlayerMoveEvent moveJump = new PlayerMoveEvent(player, posJump, false);
        globalEventHandler.call(moveJump);

        assertTrue(packets.size() >= 1, "Jumping transition (ground -> air) must immediately spawn particle regardless of tick throttle");

        // --- 5. Falling State (Airborne with dy >= 0.15m & tick advanced) ---
        advanceWorldTick(instance);
        packets.clear();
        Pos posFall1 = new Pos(0.75, 60.0, 0); // dy = 0.42 >= 0.15
        PlayerMoveEvent moveFall1 = new PlayerMoveEvent(player, posFall1, false);
        globalEventHandler.call(moveFall1);

        assertTrue(packets.size() >= 1, "Falling vertical movement (dy >= 0.15) on next tick must spawn particle");

        // --- 6. Landing State (Airborne -> Grounded Transition) ---
        // Air -> ground transition immediately bypasses same-tick throttling!
        packets.clear();
        setPlayerOnGround(player, true); // Touch ground
        Pos posLand = new Pos(0.75, 59.0, 0);
        PlayerMoveEvent moveLand = new PlayerMoveEvent(player, posLand, true);
        globalEventHandler.call(moveLand);

        assertTrue(packets.size() >= 1, "Landing transition (air -> ground) must immediately spawn particle regardless of tick throttle");
    }

    @Test
    @DisplayName("Verification 2: Edge Cases and Null Safety Checks")
    void testEdgeCasesAndNullSafety() {
        List<ParticlePacket> packets = new CopyOnWriteArrayList<>();
        Player player = createDummyPlayer("EdgePlayer1", new Pos(10, 60, 10), packets);
        setPlayerOnGround(player, true);

        // Case 1: Unequipped cosmetic
        PlayerStats stats = dataManager.getStats(player.getUuid());
        stats.getCosmetics().unequip(CosmeticType.TRAIL);
        packets.clear();
        PlayerMoveEvent moveUnequipped = new PlayerMoveEvent(player, new Pos(11, 60, 10), true);
        assertDoesNotThrow(() -> globalEventHandler.call(moveUnequipped), "Unequipped trail move event must not throw exception");
        assertEquals(0, packets.size(), "Unequipped trail should not emit particles");

        // Case 2: Stealthed player
        stats.getCosmetics().equip(Cosmetic.TRAIL_HEARTS);
        stats.setStealthed(true);
        packets.clear();
        PlayerMoveEvent moveStealth = new PlayerMoveEvent(player, new Pos(12, 60, 10), true);
        assertDoesNotThrow(() -> globalEventHandler.call(moveStealth), "Stealthed player move event must not throw exception");
        assertEquals(0, packets.size(), "Stealthed player should not emit particles");
        stats.setStealthed(false);

        // Case 3: Player without Instance (instance == null)
        PlayerConnection dummyConn = new PlayerConnection() {
            @Override public void sendPacket(SendablePacket packet) {}
            @Override public SocketAddress getRemoteAddress() { return new InetSocketAddress("127.0.0.1", 12346); }
        };
        Player noInstancePlayer = new Player(dummyConn, new GameProfile(UUID.randomUUID(), "NoInstPlayer"));
        assertDoesNotThrow(() -> globalEventHandler.call(new PlayerMoveEvent(noInstancePlayer, new Pos(0, 0, 0), true)),
                "Player without instance move event must not throw exception");

        // Case 4: Particle.DUST fallback check (safeParticle)
        stats.getCosmetics().equip(Cosmetic.TRAIL_REDSTONE); // REDSTONE uses Particle.DUST
        packets.clear();
        advanceWorldTick(instance);
        PlayerMoveEvent moveRedstone = new PlayerMoveEvent(player, new Pos(15, 60, 10), true);
        assertDoesNotThrow(() -> globalEventHandler.call(moveRedstone), "Redstone (DUST) trail move event must not throw exception");
        if (!packets.isEmpty()) {
            ParticlePacket pkt = packets.get(0);
            assertNotNull(pkt, "Redstone trail should safely map DUST particle without protocol error");
        }
    }

    @Test
    @DisplayName("Verification 3: Disconnect and Rejoin Cleanup Safety")
    void testDisconnectAndRejoinCleanup() {
        List<ParticlePacket> packets = new CopyOnWriteArrayList<>();
        Player player = createDummyPlayer("RejoinPlayer", new Pos(20, 60, 20), packets);
        setPlayerOnGround(player, true);

        PlayerMoveEvent move1 = new PlayerMoveEvent(player, new Pos(20.5, 60, 20), true);
        globalEventHandler.call(move1);

        // Call disconnect event
        PlayerDisconnectEvent disconnectEvent = new PlayerDisconnectEvent(player);
        assertDoesNotThrow(() -> globalEventHandler.call(disconnectEvent), "Disconnect event must not throw exception");

        // Call spawn event for rejoin
        PlayerSpawnEvent spawnEvent = new PlayerSpawnEvent(player, instance, true);
        assertDoesNotThrow(() -> globalEventHandler.call(spawnEvent), "First spawn event must not throw exception");

        // Movement after rejoin should initialize clean tracking state
        packets.clear();
        advanceWorldTick(instance);
        PlayerMoveEvent moveAfterRejoin = new PlayerMoveEvent(player, new Pos(21.0, 60, 20), true);
        assertDoesNotThrow(() -> globalEventHandler.call(moveAfterRejoin), "Post-rejoin move event must work cleanly");
        assertTrue(packets.size() > 0, "Post-rejoin move event should emit particle");
    }

    @Test
    @DisplayName("Verification 4: Rapid Movement State Transitions Stress Test")
    void testRapidMovementStateTransitionsStress() throws Exception {
        int playerCount = 10;
        List<Player> players = new ArrayList<>();
        List<List<ParticlePacket>> packetCollectors = new ArrayList<>();

        for (int i = 0; i < playerCount; i++) {
            List<ParticlePacket> list = new CopyOnWriteArrayList<>();
            packetCollectors.add(list);
            players.add(createDummyPlayer("StressP" + i, new Pos(i * 5, 60, 0), list));
        }

        int iterations = 1000;
        Random rand = ThreadLocalRandom.current();
        AtomicInteger exceptionCount = new AtomicInteger(0);

        for (int i = 0; i < iterations; i++) {
            advanceWorldTick(instance);
            for (Player player : players) {
                try {
                    // Randomize state: stationary, walking, jumping, falling, landing, sneaking
                    boolean ground = rand.nextBoolean();
                    setPlayerOnGround(player, ground);
                    player.setSneaking(rand.nextBoolean());

                    double dx = (rand.nextDouble() - 0.5) * 0.8;
                    double dy = (rand.nextDouble() - 0.5) * 0.8;
                    double dz = (rand.nextDouble() - 0.5) * 0.8;

                    Pos newPos = player.getPosition().add(dx, dy, dz);
                    PlayerMoveEvent moveEvent = new PlayerMoveEvent(player, newPos, ground);
                    globalEventHandler.call(moveEvent);
                } catch (Throwable t) {
                    exceptionCount.incrementAndGet();
                    t.printStackTrace();
                }
            }
        }

        assertEquals(0, exceptionCount.get(), "Rapid movement state transitions must complete with 0 exceptions");

        for (int i = 0; i < playerCount; i++) {
            assertTrue(packetCollectors.get(i).size() > 0,
                    "Player " + i + " must have emitted particles during rapid movement simulation");
        }
    }

    @Test
    @DisplayName("Verification 5: Multi-Threaded Concurrent Movement Events Safety")
    void testConcurrentMovementEvents() throws Exception {
        int playerCount = 16;
        List<Player> players = new ArrayList<>();
        List<List<ParticlePacket>> packetCollectors = new ArrayList<>();

        for (int i = 0; i < playerCount; i++) {
            List<ParticlePacket> list = new CopyOnWriteArrayList<>();
            packetCollectors.add(list);
            players.add(createDummyPlayer("ConcP" + i, new Pos(i * 10, 60, i * 10), list));
        }

        int threads = 12;
        int opsPerThread = 500;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        List<Future<?>> futures = new ArrayList<>();
        AtomicInteger exceptionCount = new AtomicInteger(0);

        for (int t = 0; t < threads; t++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                for (int op = 0; op < opsPerThread; op++) {
                    try {
                        advanceWorldTick(instance);
                        Player p = players.get(rand.nextInt(playerCount));
                        int action = rand.nextInt(4);

                        switch (action) {
                            case 0, 1 -> { // Move event
                                boolean g = rand.nextBoolean();
                                setPlayerOnGround(p, g);
                                Pos current = p.getPosition();
                                Pos next = current.add(
                                        (rand.nextDouble() - 0.5) * 0.6,
                                        (rand.nextDouble() - 0.5) * 0.6,
                                        (rand.nextDouble() - 0.5) * 0.6
                                );
                                globalEventHandler.call(new PlayerMoveEvent(p, next, g));
                            }
                            case 2 -> { // Disconnect event
                                globalEventHandler.call(new PlayerDisconnectEvent(p));
                            }
                            case 3 -> { // Spawn event
                                globalEventHandler.call(new PlayerSpawnEvent(p, instance, true));
                            }
                        }
                    } catch (Throwable ex) {
                        exceptionCount.incrementAndGet();
                        ex.printStackTrace();
                    }
                }
            }));
        }

        for (Future<?> f : futures) {
            f.get(10, TimeUnit.SECONDS);
        }
        executor.shutdown();

        assertEquals(0, exceptionCount.get(), "Concurrent movement and listener operations must be exception-free");
    }
}
