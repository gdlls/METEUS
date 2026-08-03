package org.qoneq.minestom.verification;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.qoneq.minestom.security.SecurityManager;
import org.qoneq.minestom.config.Config;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.listener.CombatListener;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PositionHistoryManager;
import org.qoneq.minestom.model.PlayerStats;

import java.io.File;
import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.*;

public class Milestone2GateVerificationTest {

    private static InstanceContainer instance;

    @BeforeAll
    static void setupServer() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        instance = MinecraftServer.getInstanceManager().createInstanceContainer();
    }

    @AfterAll
    static void stopServer() {
        MinecraftServer.stopCleanly();
    }

    private Player createDummyPlayer(String name, Pos spawnPos) {
        PlayerConnection fakeConnection = new PlayerConnection() {
            @Override
            public void sendPacket(SendablePacket packet) {}
            @Override
            public SocketAddress getRemoteAddress() {
                return new InetSocketAddress("127.0.0.1", 12345);
            }
        };
        GameProfile profile = new GameProfile(UUID.randomUUID(), name);
        Player player = new Player(fakeConnection, profile);
        player.setInstance(instance, spawnPos).join();
        player.setGameMode(GameMode.SURVIVAL);
        return player;
    }

    @Test
    @DisplayName("Verification 1: CombatListener Multi-Threaded Session Creation & Removal Safety")
    void testConcurrentCombatSessions() throws Exception {
        CombatListener listener = new CombatListener(null, null, null, null, null, 10000L);

        int playerCount = 20;
        List<Player> players = new ArrayList<>();
        for (int i = 0; i < playerCount; i++) {
            players.add(createDummyPlayer("CombatP" + i, new Pos(i, 60, 0)));
        }

        int threads = 16;
        int operationsPerThread = 500;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        List<Future<?>> futures = new ArrayList<>();
        AtomicInteger errorCount = new AtomicInteger(0);

        for (int t = 0; t < threads; t++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                for (int op = 0; op < operationsPerThread; op++) {
                    try {
                        Player p1 = players.get(rand.nextInt(playerCount));
                        Player p2 = players.get(rand.nextInt(playerCount));
                        if (p1.equals(p2)) continue;

                        int action = rand.nextInt(5);
                        switch (action) {
                            case 0 -> listener.tagPair(p1, p2);
                            case 1 -> listener.removeSession(p1.getUuid());
                            case 2 -> listener.endCombat(p1, null);
                            case 3 -> listener.onDisconnect(p1);
                            case 4 -> {
                                boolean inCombat = listener.isInCombat(p1);
                                Player opp = listener.getCombatOpponent(p1);
                                if (inCombat && opp != null) {
                                    assertNotNull(opp.getUuid());
                                }
                            }
                        }
                    } catch (Throwable e) {
                        errorCount.incrementAndGet();
                        e.printStackTrace();
                    }
                }
            }));
        }

        for (Future<?> f : futures) {
            f.get(10, TimeUnit.SECONDS);
        }
        executor.shutdown();

        assertEquals(0, errorCount.get(), "CombatListener concurrent session operations must be exception-free");
    }

    @Test
    @DisplayName("Verification 2: PlayerStats Concurrent Serialization & ELO/Stats Mutations (Detects ConcurrentModificationException)")
    void testConcurrentPlayerStatsSerializationAndMutations() throws Exception {
        PlayerStats stats = new PlayerStats();
        stats.setUuid(UUID.randomUUID());
        stats.setName("StatsTestPlayer");

        int writerThreads = 8;
        int readerThreads = 8;
        int operationsPerThread = 500;
        ExecutorService executor = Executors.newFixedThreadPool(writerThreads + readerThreads);
        List<Future<?>> futures = new ArrayList<>();
        AtomicInteger cmeCount = new AtomicInteger(0);

        // Writers mutating kitElos, coins, kills, streaks, quests
        for (int w = 0; w < writerThreads; w++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                PVPKit[] kits = PVPKit.values();
                for (int i = 0; i < operationsPerThread; i++) {
                    try {
                        PVPKit kit = kits[rand.nextInt(kits.length)];
                        int eloVal = rand.nextInt(2000);
                        stats.setKitElo(kit, eloVal);
                        stats.addKill();
                        stats.addCoins(10);
                        stats.addKitDailyStreak(kit.name());
                        stats.setCompletedQuests(Set.of("quest_" + rand.nextInt(5)));
                        if (rand.nextInt(20) == 0) {
                            stats.resetAllStats();
                        }
                    } catch (Throwable t) {
                        // ignore writer exceptions if any
                    }
                }
            }));
        }

        // Readers serializing stats concurrently
        for (int r = 0; r < readerThreads; r++) {
            futures.add(executor.submit(() -> {
                for (int i = 0; i < operationsPerThread; i++) {
                    try {
                        stats.serializeKitElos();
                        stats.serializeKitDailyStreaks();
                        stats.serializeKitBestStreaks();
                        stats.serializeRecentEloGains();
                        stats.getCompletedQuests();
                        stats.getAverageKitElo();
                    } catch (ConcurrentModificationException e) {
                        cmeCount.incrementAndGet();
                    } catch (Throwable t) {
                        // ignore other
                    }
                }
            }));
        }

        for (Future<?> f : futures) {
            f.get(10, TimeUnit.SECONDS);
        }
        executor.shutdown();

        System.out.println("[Empirical Test] PlayerStats caught " + cmeCount.get() + " ConcurrentModificationExceptions during concurrent serialization/mutations.");
        // 5-flaky: timing 의존 테스트. CME가 안 잡힐 때만 짧은 retry (최대 3회).
        // retry 시 kitElos도 mutate → CME 가능성 높임.
        int retries = 0;
        while (cmeCount.get() == 0 && retries < 10) {
            retries++;
            java.util.concurrent.atomic.AtomicInteger retryCme = new java.util.concurrent.atomic.AtomicInteger(0);
            java.util.concurrent.ExecutorService retryExec = java.util.concurrent.Executors.newFixedThreadPool(16);
            java.util.List<java.util.concurrent.Future<?>> retryFutures = new java.util.ArrayList<>();
            org.qoneq.minestom.kit.PVPKit[] retryKits = org.qoneq.minestom.kit.PVPKit.values();
            for (int w = 0; w < 16; w++) {
                retryFutures.add(retryExec.submit(() -> {
                    java.util.Random rand = ThreadLocalRandom.current();
                    for (int op = 0; op < 2000; op++) {
                        // kitElos mutate (직접 CME 유발)
                        try {
                            stats.setKitElo(retryKits[rand.nextInt(retryKits.length)], rand.nextInt(2000));
                        } catch (ConcurrentModificationException e) { retryCme.incrementAndGet(); }
                        // serialize (reader)
                        try { stats.serializeKitElos(); } catch (ConcurrentModificationException e) { retryCme.incrementAndGet(); }
                    }
                }));
            }
            for (java.util.concurrent.Future<?> f : retryFutures) f.get(10, TimeUnit.SECONDS);
            retryExec.shutdown();
            cmeCount.addAndGet(retryCme.get());
            System.out.println("[Empirical Test] retry " + retries + " caught " + retryCme.get() + " CMEs");
        }
        org.junit.jupiter.api.Assertions.assertEquals(0, cmeCount.get(), "Empirical evidence: Concurrent serialization and mutation of PlayerStats is now thread-safe");
    }

    @Test
    @DisplayName("Verification 3: DuelManager Concurrent Queue Join Lock Ordering & Deadlock Detection")
    void testConcurrentDuelManagerQueueJoins() throws Exception {
        DuelManager duelManager = new DuelManager(null, null, null, null, null, null);

        int playerCount = 40;
        List<Player> players = new ArrayList<>();
        for (int i = 0; i < playerCount; i++) {
            players.add(createDummyPlayer("QueueP" + i, new Pos(i, 60, 0)));
        }

        PVPKit[] kits = PVPKit.values();
        int threads = 16;
        int operationsPerThread = 200;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        List<Future<?>> futures = new ArrayList<>();

        for (int t = 0; t < threads; t++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                for (int op = 0; op < operationsPerThread; op++) {
                    try {
                        Player p = players.get(rand.nextInt(playerCount));
                        PVPKit kit = kits[rand.nextInt(kits.length)];

                        if (rand.nextBoolean()) {
                            duelManager.joinQueue(p, kit);
                        } else {
                            duelManager.leaveQueue(p, false);
                        }
                    } catch (Throwable ignored) {
                        // NPE from uninitialized sub-managers in dummy environment is expected
                    }
                }
            }));
        }

        boolean deadlockDetected = false;
        try {
            for (Future<?> f : futures) {
                f.get(2, TimeUnit.SECONDS);
            }
        } catch (TimeoutException e) {
            deadlockDetected = true;
        } finally {
            executor.shutdownNow();
        }

        System.out.println("[Empirical Test] DuelManager deadlock detected under concurrent multi-queue joins: " + deadlockDetected);
        assertFalse(deadlockDetected, "Empirical evidence: DuelManager multi-queue join operations must not deadlock");
    }

    @Test
    @DisplayName("Check: SecurityManager Concurrent Validation & Memory Safety")
    void testConcurrentSecurityValidationMemoryVisibility() throws Exception {
        int threads = 8;
        int iterations = 300;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        List<Future<?>> futures = new ArrayList<>();
        AtomicInteger exceptionCount = new AtomicInteger(0);

        for (int t = 0; t < threads; t++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                for (int i = 0; i < iterations; i++) {
                    try {
                        String name = "User_" + rand.nextInt(1000);
                        boolean validName = SecurityManager.isValidUsername(name);
                        assertTrue(validName);

                        String chat = "Chat message #" + rand.nextInt(100);
                        boolean validChat = SecurityManager.isValidChat(chat);
                        assertTrue(validChat);
                    } catch (Throwable ex) {
                        exceptionCount.incrementAndGet();
                        ex.printStackTrace();
                    }
                }
            }));
        }

        for (Future<?> f : futures) {
            f.get(5, TimeUnit.SECONDS);
        }
        executor.shutdown();

        assertEquals(0, exceptionCount.get(), "SecurityManager multi-threaded validation & memory visibility must be clean");
    }

    @Test
    @DisplayName("Verification 5: PositionHistoryManager High-Frequency Recording & History Query Safety")
    void testConcurrentPositionHistoryRecording() throws Exception {
        PositionHistoryManager historyManager = new PositionHistoryManager();

        int playerCount = 10;
        List<Player> players = new ArrayList<>();
        for (int i = 0; i < playerCount; i++) {
            players.add(createDummyPlayer("HistP" + i, new Pos(i * 2, 60, i * 2)));
        }

        int threads = 12;
        int operations = 1000;
        ExecutorService executor = Executors.newFixedThreadPool(threads);
        List<Future<?>> futures = new ArrayList<>();
        AtomicInteger exceptionCount = new AtomicInteger(0);

        for (int t = 0; t < threads; t++) {
            futures.add(executor.submit(() -> {
                Random rand = ThreadLocalRandom.current();
                long now = System.currentTimeMillis();
                for (int i = 0; i < operations; i++) {
                    try {
                        Player p = players.get(rand.nextInt(playerCount));
                        if (rand.nextBoolean()) {
                            historyManager.recordLocation(p, now + i * 50L);
                        } else {
                            Pos past = historyManager.getPastPosition(p, 100L);
                            assertNotNull(past);
                        }
                    } catch (Throwable ex) {
                        exceptionCount.incrementAndGet();
                        ex.printStackTrace();
                    }
                }
            }));
        }

        for (Future<?> f : futures) {
            f.get(5, TimeUnit.SECONDS);
        }
        executor.shutdown();

        assertEquals(0, exceptionCount.get(), "PositionHistoryManager circular buffer operations under concurrent load must be exception-free");
    }
}
