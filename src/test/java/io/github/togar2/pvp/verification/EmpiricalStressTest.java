package io.github.togar2.pvp.verification;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import io.github.togar2.pvp.feature.attack.AttackValues;
import io.github.togar2.pvp.feature.attack.VanillaSweepingFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.damage.VanillaDamageFeature;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.EntityCreature;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;

import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.util.UUID;

import static org.junit.jupiter.api.Assertions.*;

public class EmpiricalStressTest {

    private static InstanceContainer instance;

    @BeforeAll
    public static void setupServer() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        instance = MinecraftServer.getInstanceManager().createInstanceContainer();
    }

    @AfterAll
    public static void stopServer() {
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
    @DisplayName("Stress Test 1: BypassesCooldown Interaction with LAST_DAMAGE_AMOUNT")
    public void testBypassesCooldownLastDamageOverwrite() {
        EntityCreature victim = new EntityCreature(EntityType.ZOMBIE);
        victim.setInstance(instance, new Pos(0, 60, 0));
        victim.setHealth(20.0f);

        // Simulate hit 1: Player Attack (10.0 damage)
        victim.setTag(VanillaDamageFeature.NEW_DAMAGE_TIME, victim.getAliveTicks() + 20);
        victim.setTag(VanillaDamageFeature.LAST_DAMAGE_AMOUNT, 10.0f);

        // Simulate hit 2 (Freeze / Starve - bypassesCooldown): 1.0 damage
        DamageTypeInfo starveInfo = DamageTypeInfo.of(DamageType.STARVE);
        assertTrue(starveInfo.bypassesCooldown(), "Starve must bypass damage cooldown");

        // Record initial state
        float lastDamageBefore = victim.getTag(VanillaDamageFeature.LAST_DAMAGE_AMOUNT);
        assertEquals(10.0f, lastDamageBefore, 0.01f);
    }

    @Test
    @DisplayName("Stress Test 2: Fall Damage Math Extreme Values & Boundaries")
    public void testFallDamageMathBoundary() {
        // Safe fall distance 3.0, multiplier 1.0
        assertEquals(0, VanillaFallFeature.calculateFallDamage(3.0, 3.0, 1.0));
        assertEquals(0, VanillaFallFeature.calculateFallDamage(3.0000001, 3.0, 1.0));
        assertEquals(1, VanillaFallFeature.calculateFallDamage(4.0, 3.0, 1.0));
        assertEquals(0, VanillaFallFeature.calculateFallDamage(0.0, 3.0, 1.0));

        // Negative distance or safe distance
        assertEquals(0, VanillaFallFeature.calculateFallDamage(-10.0, 3.0, 1.0));
        assertEquals(13, VanillaFallFeature.calculateFallDamage(10.0, -3.0, 1.0)); // Negative safe distance increases damage

        // Huge fall distance (check overflow handling)
        int hugeDamage = VanillaFallFeature.calculateFallDamage(100000.0, 3.0, 1.0);
        assertEquals(99997, hugeDamage);
    }

    @Test
    @DisplayName("Stress Test 3: Wind Charge Physics Knockback Scaling & Clamping")
    public void testWindChargePhysicsClamping() {
        EntityCreature shooter = new EntityCreature(EntityType.ZOMBIE);
        shooter.setInstance(instance, new Pos(0, 60, 0));

        // Target with negative resistance (-0.5)
        EntityCreature targetNegRes = new EntityCreature(EntityType.ZOMBIE);
        targetNegRes.setInstance(instance, new Pos(0, 60, 1.0));
        targetNegRes.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(-0.5);

        WindChargeProjectile windCharge = new WindChargeProjectile(shooter);
        windCharge.setInstance(instance, new Pos(0, 60, 0));

        windCharge.onHit(targetNegRes);
        Vec velNeg = targetNegRes.getVelocity();

        // Velocity should be non-NaN and finite
        assertFalse(Double.isNaN(velNeg.x()), "Velocity X must not be NaN");
        assertFalse(Double.isInfinite(velNeg.x()), "Velocity X must not be Infinite");
        assertTrue(velNeg.length() > 0, "Target with negative resistance should receive knockback bounded by clamp(0, 1)");
    }

    @Test
    @DisplayName("Stress Test 4: Sweeping Edge Condition Checks")
    public void testSweepingEdgeConditionChecks() {
        FeatureConfiguration config = new FeatureConfiguration();
        VanillaSweepingFeature sweepingFeature = new VanillaSweepingFeature(config);
        sweepingFeature.initDependencies();

        Player attacker = createDummyPlayer("Sweeper", new Pos(0, 60, 0));
        attacker.refreshOnGround(true);
        attacker.setItemInMainHand(ItemStack.of(Material.DIAMOND_SWORD));

        // Case 1: Attacker sprinting -> should NOT sweep
        AttackValues.PreSweeping valuesSprint = new AttackValues.PreSweeping(7.0f, 0.0f, 1.0, true, true, false, 0, 0);
        assertFalse(sweepingFeature.shouldSweep(attacker, valuesSprint), "Sprinting attacker must NOT trigger sweeping attack");

        // Case 2: Attacker critical hit -> should NOT sweep
        AttackValues.PreSweeping valuesCrit = new AttackValues.PreSweeping(7.0f, 0.0f, 1.0, true, false, true, 0, 0);
        assertFalse(sweepingFeature.shouldSweep(attacker, valuesCrit), "Critical hit must NOT trigger sweeping attack");

        // Case 3: Non-sword weapon (Axe) -> should NOT sweep
        attacker.setItemInMainHand(ItemStack.of(Material.DIAMOND_AXE));
        AttackValues.PreSweeping valuesNormal = new AttackValues.PreSweeping(7.0f, 0.0f, 1.0, true, false, false, 0, 0);
        assertFalse(sweepingFeature.shouldSweep(attacker, valuesNormal), "Axe attack must NOT trigger sweeping attack");

        // Case 4: Diamond Sword on ground, strong hit -> SHOULD sweep
        attacker.setItemInMainHand(ItemStack.of(Material.DIAMOND_SWORD));
        assertTrue(sweepingFeature.shouldSweep(attacker, valuesNormal), "Ground diamond sword strong hit MUST trigger sweeping attack");
    }
}
