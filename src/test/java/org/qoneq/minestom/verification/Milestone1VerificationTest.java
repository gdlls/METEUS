package org.qoneq.minestom.verification;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.entity.projectile.ThrownEnderpearl;
import io.github.togar2.pvp.events.PrepareAttackEvent;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;

import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.AttackRange;
import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;
import org.jetbrains.annotations.NotNull;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;

import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;

public class Milestone1VerificationTest {

    private static InstanceContainer instance;

    @BeforeAll
    static void setupServer() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        instance = MinecraftServer.getInstanceManager().createInstanceContainer();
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
    @DisplayName("Check 1: SecurityManager Input & Username Validation")
    void testSecurityManagerValidation() {
        assertTrue(org.qoneq.minestom.security.SecurityManager.isValidUsername("Player123"));
        assertFalse(org.qoneq.minestom.security.SecurityManager.isValidUsername("Invalid Name!"));
        assertFalse(org.qoneq.minestom.security.SecurityManager.isValidUsername("ab"));

        assertTrue(org.qoneq.minestom.security.SecurityManager.isValidChat("Hello world!"));
        assertFalse(org.qoneq.minestom.security.SecurityManager.isValidChat("\u001b[31mRed text"));

        assertTrue(org.qoneq.minestom.security.SecurityManager.isValidCommand("/spawn"));
        assertFalse(org.qoneq.minestom.security.SecurityManager.isValidCommand("/op player; rm -rf /"));
    }

    @Test
    @DisplayName("Check 2: Continuous Environmental Damage I-Frame Bypass")
    void testContinuousEnvironmentalDamageIFrameBypass() {
        DamageTypeInfo starveInfo = DamageTypeInfo.of(DamageType.STARVE);
        DamageTypeInfo freezeInfo = DamageTypeInfo.of(DamageType.FREEZE);
        DamageTypeInfo voidInfo = DamageTypeInfo.of(DamageType.OUT_OF_WORLD);
        DamageTypeInfo crammingInfo = DamageTypeInfo.of(DamageType.CRAMMING);

        boolean voidBypasses = voidInfo.bypassesCooldown();
        boolean starveBypasses = starveInfo.bypassesCooldown();
        boolean crammingBypasses = crammingInfo.bypassesCooldown();
        boolean freezeBypasses = freezeInfo.bypassesCooldown();

        System.out.println("--- DamageTypeInfo.bypassesCooldown() Results ---");
        System.out.println("  OUT_OF_WORLD: " + voidBypasses);
        System.out.println("  STARVE: " + starveBypasses);
        System.out.println("  CRAMMING: " + crammingBypasses);
        System.out.println("  FREEZE: " + freezeBypasses);

        // Verification check:
        // OUT_OF_WORLD, STARVE, CRAMMING, FREEZE bypass cooldown (bypassesCooldown() returns true)
        assertTrue(voidBypasses, "OUT_OF_WORLD should return true for bypassesCooldown()");
        assertTrue(starveBypasses, "STARVE should return true for bypassesCooldown()");
        assertTrue(crammingBypasses, "CRAMMING should return true for bypassesCooldown()");
        assertTrue(freezeBypasses, "FREEZE should return true for bypassesCooldown()");
    }

    @Test
    @DisplayName("Check 3: Enderpearl Teleportation Fall Distance Reset & Self-Damage Synchrony")
    void testEnderpearlSynchronousExecution() {
        Player player = createDummyPlayer("PearlPlayer", new Pos(0, 100, 0));
        VanillaFallFeature fallFeature = new VanillaFallFeature(null);
        player.setTag(VanillaFallFeature.FALL_DISTANCE, 25.0);
        assertEquals(25.0, player.getTag(VanillaFallFeature.FALL_DISTANCE), 0.01);

        ThrownEnderpearl pearl = new ThrownEnderpearl(player, fallFeature);
        pearl.setInstance(instance, new Pos(0, 80, 0)).join();

        AtomicBoolean damageReceived = new AtomicBoolean(false);
        AtomicBoolean fallDistanceResetBeforeDamage = new AtomicBoolean(false);

        player.eventNode().addListener(EntityDamageEvent.class, event -> {
            damageReceived.set(true);
            Double currentFallDist = player.getTag(VanillaFallFeature.FALL_DISTANCE);
            if (currentFallDist != null && currentFallDist == 0.0) {
                fallDistanceResetBeforeDamage.set(true);
            }
        });

        // Trigger pearl hit synchronously
        pearl.onHit(null);

        assertTrue(damageReceived.get(), "Enderpearl hit must trigger self-damage on shooter");
        assertTrue(fallDistanceResetBeforeDamage.get(), "Fall distance must be reset to 0 BEFORE self-damage is applied synchronously");
        Double finalFallDist = player.getTag(VanillaFallFeature.FALL_DISTANCE);
        assertNotNull(finalFallDist, "Fall distance tag should exist");
        assertEquals(0.0, finalFallDist, 0.01, "Fall distance must end at 0 after enderpearl teleport");
    }
}
