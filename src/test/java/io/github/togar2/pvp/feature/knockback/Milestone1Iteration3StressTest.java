package io.github.togar2.pvp.feature.knockback;

import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import io.github.togar2.pvp.feature.attack.VanillaAttackFeature;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.EntityCreature;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.instance.InstanceContainer;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

public class Milestone1Iteration3StressTest {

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

    @Test
    @DisplayName("Stress Test 1: Attack Cooldown Math & Damage Scaling")
    public void testAttackCooldownMath() {
        // Attack speed = 4.0 (Sword). Full cooldown = 20 / 4.0 = 5 ticks.
        double attackSpeed = 4.0;

        // Tick 0 (just attacked): time = 0 ticks. Progress = (0 + 0.5) / 5.0 = 0.1
        double progress0 = (0 + 0.5) / (20.0 / attackSpeed);
        assertEquals(0.1, progress0, 0.0001);
        double damageFactor0 = 0.2 + progress0 * progress0 * 0.8;
        assertEquals(0.208, damageFactor0, 0.0001);

        // Tick 2: time = 2 ticks. Progress = (2 + 0.5) / 5.0 = 0.5
        double progress2 = (2 + 0.5) / (20.0 / attackSpeed);
        assertEquals(0.5, progress2, 0.0001);
        double damageFactor2 = 0.2 + progress2 * progress2 * 0.8;
        assertEquals(0.4, damageFactor2, 0.0001);

        // Tick 5: time = 5 ticks. Progress = (5 + 0.5) / 5.0 = 1.1 -> clamped to 1.0
        double progress5 = Math.min(1.0, (5 + 0.5) / (20.0 / attackSpeed));
        assertEquals(1.0, progress5, 0.0001);
        double damageFactor5 = 0.2 + progress5 * progress5 * 0.8;
        assertEquals(1.0, damageFactor5, 0.0001);

        // Verify charge threshold for strong attack (> 0.9)
        assertTrue(progress5 > VanillaAttackFeature.CHARGED_ATTACK_THRESHOLD);
        assertFalse(progress2 > VanillaAttackFeature.CHARGED_ATTACK_THRESHOLD);
    }

    @Test
    @DisplayName("Stress Test 2: Knockback Scaling & KB Resistance Curves")
    public void testKnockbackResistanceScaling() {
        EntityCreature attacker = new EntityCreature(EntityType.ZOMBIE);
        attacker.setInstance(instance, new Pos(0, 60, 0, 0, 0)); // Facing south (+Z)

        // Test 0%, 25%, 50%, 75%, 100% resistance
        double[] resistances = {0.0, 0.25, 0.5, 0.75, 1.0};
        double previousZVelocity = Double.MAX_VALUE;

        VanillaKnockbackFeature kbFeature = new VanillaKnockbackFeature(null);

        for (double res : resistances) {
            EntityCreature target = new EntityCreature(EntityType.ZOMBIE);
            target.setInstance(instance, new Pos(0, 60, 1.0));
            target.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(res);

            boolean applied = kbFeature.applyAttackKnockback(attacker, target, 1);
            if (res == 1.0) {
                assertFalse(applied, "100% KB resistance should prevent knockback from applying");
            } else {
                assertTrue(applied, "Knockback should apply for resistance < 1.0");
                double zVel = target.getVelocity().z();
                assertTrue(zVel < previousZVelocity, "Knockback velocity must strictly decrease as KB resistance increases");
                previousZVelocity = zVel;
            }
        }
    }

    @Test
    @DisplayName("Stress Test 3: Ground vs Airborne Knockback Vertical Velocity Math")
    public void testGroundVsAirborneKnockbackMath() {
        // Vanilla vertical parameters: vertical = 0.4, verticalLimit = 0.4
        double vertical = 0.4;
        double verticalLimit = 0.4;

        // Ground target with current Y velocity = 0.0 -> Y velocity becomes min(0.4, 0/2 + 0.4) = 0.4
        double groundY = VanillaKnockbackFeature.calculateModernVerticalVelocity(0.0, vertical, verticalLimit, true);
        assertEquals(0.4, groundY, 0.0001, "Ground target should receive vertical knockback 0.4");

        // Airborne target with falling velocity Y = -1.5 -> Y velocity must remain -1.5
        double airY = VanillaKnockbackFeature.calculateModernVerticalVelocity(-1.5, vertical, verticalLimit, false);
        assertEquals(-1.5, airY, 0.0001, "Airborne target Y velocity must be preserved (-1.5)");
    }

    @Test
    @DisplayName("Stress Test 4: Mace Smash Damage Math Formula Verification")
    public void testMaceSmashDamageMath() {
        // Fall distance 1.5m -> 4.0 * 1.5 = 6.0
        assertEquals(6.0f, VanillaAttackFeature.calculateMaceSmashDamage(1.5f), 0.001f);

        // Fall distance 3.0m -> 4.0 * 3.0 = 12.0
        assertEquals(12.0f, VanillaAttackFeature.calculateMaceSmashDamage(3.0f), 0.001f);

        // Fall distance 5.0m -> 12.0 + 2.0 * (5 - 3) = 16.0
        assertEquals(16.0f, VanillaAttackFeature.calculateMaceSmashDamage(5.0f), 0.001f);

        // Fall distance 8.0m -> 12.0 + 2.0 * 5 = 22.0
        assertEquals(22.0f, VanillaAttackFeature.calculateMaceSmashDamage(8.0f), 0.001f);

        // Fall distance 12.0m -> 22.0 + 1.0 * (12 - 8) = 26.0
        assertEquals(26.0f, VanillaAttackFeature.calculateMaceSmashDamage(12.0f), 0.001f);
    }

    @Test
    @DisplayName("Stress Test 5: Wind Charge Deflection & Velocity Scaling")
    public void testWindChargeDeflection() {
        EntityCreature shooter = new EntityCreature(EntityType.ZOMBIE);
        shooter.setInstance(instance, new Pos(0, 60, 0));

        WindChargeProjectile projectile = new WindChargeProjectile(shooter);
        projectile.setInstance(instance, new Pos(0, 60, 0));

        // Initial no-deflect ticks (5 ticks by default)
        assertFalse(projectile.canBeDeflected(), "Wind charge should not be deflectable immediately after spawn");

        // Tick 5 times to clear noDeflectTicks
        for (int i = 0; i < 5; i++) {
            projectile.tick(System.currentTimeMillis());
        }

        assertTrue(projectile.canBeDeflected(), "Wind charge should be deflectable after 5 ticks");

        EntityCreature deflector = new EntityCreature(EntityType.PLAYER);
        deflector.setInstance(instance, new Pos(0, 60, 0, 90.0f, 0.0f)); // Facing West (-X)

        boolean deflected = projectile.deflect(deflector);
        assertTrue(deflected, "Deflection should succeed");

        assertEquals(deflector, projectile.getShooter(), "Deflector becomes new shooter");
        Vec newVel = projectile.getVelocity();

        // Direction vector for yaw = 90 is (-1, 0, 0). Speed set to 20.0 units (1 block/tick)
        assertEquals(-20.0, newVel.x(), 0.01, "Deflected velocity X should be -20.0 (1 block/tick in -X direction)");
        assertEquals(0.0, newVel.y(), 0.01);
        assertEquals(0.0, newVel.z(), 0.01);
    }
}
