package org.qoneq.minestom.verification;

import io.github.togar2.pvp.player.CombatPlayerImpl;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.qoneq.minestom.util.PlayerUtils;

import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;

import static org.junit.jupiter.api.Assertions.*;

public class ChunkTeleportNpeTest {

    private static InstanceContainer unloadedInstance;

    @BeforeAll
    static void setupServer() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        unloadedInstance = MinecraftServer.getInstanceManager().createInstanceContainer();
        unloadedInstance.setGenerator(unit -> {});
    }

    @AfterAll
    static void stopServer() {
        MinecraftServer.stopCleanly();
    }

    private CombatPlayerImpl createCombatPlayer(String name, Pos spawnPos) {
        PlayerConnection fakeConnection = new PlayerConnection() {
            @Override
            public void sendPacket(SendablePacket packet) {}
            @Override
            public SocketAddress getRemoteAddress() {
                return new InetSocketAddress("127.0.0.1", 12345);
            }
        };
        GameProfile profile = new GameProfile(UUID.randomUUID(), name);
        CombatPlayerImpl player = new CombatPlayerImpl(fakeConnection, profile);
        player.setInstance(unloadedInstance, spawnPos).join();
        player.setGameMode(GameMode.SURVIVAL);
        return player;
    }

    @Test
    @DisplayName("[NPE Fix Test] CombatPlayerImpl movementTick on Unloaded Chunk (593, 88, -40)")
    void testCombatPlayerMovementTickOnUnloadedChunk() {
        Pos targetPos = new Pos(593.0, 88.0, -40.0);
        CombatPlayerImpl player = createCombatPlayer("TestPlayer_NPE", targetPos);

        // Verify that ticking movement on an unloaded chunk does NOT throw NullPointerException: Unloaded chunk
        assertDoesNotThrow(() -> {
            player.tick(System.currentTimeMillis());
        }, "Ticking entity on unloaded chunk (593,88,-40) should not throw NPE!");

        assertDoesNotThrow(() -> {
            boolean onGround = player.isOnGroundAfterTicks(5);
            assertFalse(onGround, "isOnGroundAfterTicks should return false safely on unloaded chunk");
        }, "isOnGroundAfterTicks on unloaded chunk should not throw NPE!");
    }

    @Test
    @DisplayName("[NPE Fix Test] PlayerUtils.teleportOrSetInstance safe chunk load invocation")
    void testPlayerUtilsTeleportOrSetInstanceUnloadedChunk() {
        Pos targetPos = new Pos(593.0, 88.0, -40.0);
        InstanceContainer newInstance = MinecraftServer.getInstanceManager().createInstanceContainer();
        newInstance.setGenerator(unit -> {});
        newInstance.loadChunk(targetPos).join();

        CombatPlayerImpl player = createCombatPlayer("TestPlayer_TP", new Pos(0, 80, 0));

        assertDoesNotThrow(() -> {
            CompletableFuture<Void> future = PlayerUtils.teleportOrSetInstance(player, newInstance, targetPos);
            assertNotNull(future, "teleportOrSetInstance returned future should not be null");
        }, "PlayerUtils.teleportOrSetInstance should invoke safe chunk loading without throwing NPE!");
    }
}
