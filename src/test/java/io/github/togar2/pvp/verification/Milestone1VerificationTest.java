package io.github.togar2.pvp.verification;

import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import io.github.togar2.pvp.events.EntityKnockbackEvent;
import io.github.togar2.pvp.feature.attack.AttackValues;
import io.github.togar2.pvp.feature.attack.VanillaAttackFeature;
import io.github.togar2.pvp.feature.attack.VanillaSweepingFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.knockback.VanillaKnockbackFeature;
import net.minestom.server.MinecraftServer;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.collision.CollisionUtils;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityCreature;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.block.Block;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import java.util.Collection;
import java.util.UUID;

import static org.junit.jupiter.api.Assertions.*;

public class Milestone1VerificationTest {

    private static InstanceContainer instance;

    @BeforeAll
    public static void setupServer() {
        MinecraftServer server = MinecraftServer.init();
        instance = MinecraftServer.getInstanceManager().createInstanceContainer();
    }

    @AfterAll
    public static void stopServer() {
        MinecraftServer.stopCleanly();
    }

    /**
     * Objective 1: Sweeping edge hits entities up to 3.0 blocks away without truncation.
     */
    @Test
    @DisplayName("Verification 1: Sweeping edge hits entities up to 3.0 blocks away without truncation")
    public void testSweepingEdgeDistance() {
        FeatureConfiguration config = new FeatureConfiguration();
        VanillaSweepingFeature sweepingFeature = new VanillaSweepingFeature(config);
        sweepingFeature.initDependencies();

        EntityCreature attacker = new EntityCreature(EntityType.ZOMBIE);
        attacker.setInstance(instance, new Pos(0, 60, 0));
        attacker.setItemInMainHand(ItemStack.of(Material.DIAMOND_SWORD));

        EntityCreature mainTarget = new EntityCreature(EntityType.ZOMBIE);
        mainTarget.setInstance(instance, new Pos(0, 60, 2.0));

        // Entity at 2.9 blocks distance from attacker
        EntityCreature target29 = new EntityCreature(EntityType.ZOMBIE);
        target29.setInstance(instance, new Pos(0, 60, 2.9));

        // Entity at 2.999 blocks distance from attacker
        EntityCreature target2999 = new EntityCreature(EntityType.ZOMBIE);
        target2999.setInstance(instance, new Pos(0, 60, 2.999));

        // Entity at 3.001 blocks distance from attacker
        EntityCreature target3001 = new EntityCreature(EntityType.ZOMBIE);
        target3001.setInstance(instance, new Pos(0, 60, 3.001));

        Collection<LivingEntity> affected = sweepingFeature.applySweeping(attacker, mainTarget, 7.0f, 1.0);

        assertTrue(affected.contains(target29), "Entity at 2.9 blocks should be hit by sweeping attack");
        assertTrue(affected.contains(target2999), "Entity at 2.999 blocks should be hit by sweeping attack without truncation");
        assertFalse(affected.contains(target3001), "Entity beyond 3.0 blocks (3.001) should NOT be hit by sweeping attack");
    }

    /**
     * Objective 2: Block occlusion prevents hitting entities behind solid blocks.
     */
    @Test
    @DisplayName("Verification 2: Block occlusion prevents hitting entities behind solid blocks")
    public void testBlockOcclusion() {
        Pos attackerEye = new Pos(0, 61.62, 0);
        Pos targetCenter = new Pos(0, 60.9, 2.5);
        Pos targetEye = new Pos(0, 61.62, 2.5);

        // Case A: Clear line of sight (AIR)
        instance.setBlock(0, 60, 1, Block.AIR);
        instance.setBlock(0, 61, 1, Block.AIR);

        boolean losClearCenter = CollisionUtils.isLineOfSightReachingShape(
                instance, null, attackerEye, targetCenter, new BoundingBox(0.05, 0.05, 0.05), targetCenter);
        boolean losClearEye = CollisionUtils.isLineOfSightReachingShape(
                instance, null, attackerEye, targetEye, new BoundingBox(0.05, 0.05, 0.05), targetEye);
        assertTrue(losClearCenter || losClearEye, "Line of sight should be open when no blocks obstruct");

        // Case B: Blocked line of sight (Solid block STONE placed at y=61, z=1)
        instance.setBlock(0, 61, 1, Block.STONE);
        boolean losBlockedCenter = CollisionUtils.isLineOfSightReachingShape(
                instance, null, attackerEye, targetCenter, new BoundingBox(0.05, 0.05, 0.05), targetCenter);
        boolean losBlockedEye = CollisionUtils.isLineOfSightReachingShape(
                instance, null, attackerEye, targetEye, new BoundingBox(0.05, 0.05, 0.05), targetEye);

        assertFalse(losBlockedCenter || losBlockedEye, "Solid block must obstruct line of sight and prevent attack");

        // Cleanup
        instance.setBlock(0, 61, 1, Block.AIR);
    }

    /**
     * Objective 3: Wind charge knockback respects target knockback resistance.
     */
    @Test
    @DisplayName("Verification 3: Wind charge knockback respects target knockback resistance")
    public void testWindChargeKnockbackResistance() {
        EntityCreature shooter = new EntityCreature(EntityType.ZOMBIE);
        shooter.setInstance(instance, new Pos(0, 60, 0));

        // Target with 0.0 knockback resistance
        EntityCreature target0Res = new EntityCreature(EntityType.ZOMBIE);
        target0Res.setInstance(instance, new Pos(0, 60, 1.0));
        target0Res.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(0.0);

        // Target with 0.5 (50%) knockback resistance
        EntityCreature target50Res = new EntityCreature(EntityType.ZOMBIE);
        target50Res.setInstance(instance, new Pos(0, 60, 1.0));
        target50Res.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(0.5);

        // Target with 1.0 (100%) knockback resistance
        EntityCreature target100Res = new EntityCreature(EntityType.ZOMBIE);
        target100Res.setInstance(instance, new Pos(0, 60, 1.0));
        target100Res.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(1.0);

        // Spawn wind charge at (0, 60, 0)
        WindChargeProjectile windCharge = new WindChargeProjectile(shooter);
        windCharge.setInstance(instance, new Pos(0, 60, 0));

        // Execute explode logic via onHit
        windCharge.onHit(target0Res);

        Vec vel0 = target0Res.getVelocity();
        Vec vel50 = target50Res.getVelocity();
        Vec vel100 = target100Res.getVelocity();

        assertTrue(vel0.length() > 0, "Target with 0% KB resistance should receive knockback");
        assertTrue(vel50.length() > 0 && vel50.length() < vel0.length(), "Target with 50% KB resistance should receive halved knockback");
        assertEquals(0.0, vel100.length(), 0.0001, "Target with 100% KB resistance must receive ZERO knockback");
    }

    /**
     * Objective 4: Extra knockback calculates velocity halving properly.
     */
    @Test
    @DisplayName("Verification 4: Extra knockback calculates velocity halving properly")
    public void testExtraKnockbackVelocityHalving() {
        FeatureConfiguration config = new FeatureConfiguration();
        VanillaKnockbackFeature knockbackFeature = new VanillaKnockbackFeature(config);

        EntityCreature attacker = new EntityCreature(EntityType.ZOMBIE);
        attacker.setInstance(instance, new Pos(0, 60, 0));

        EntityCreature target = new EntityCreature(EntityType.ZOMBIE);
        target.setInstance(instance, new Pos(0, 60, 1.0));
        target.getAttribute(Attribute.KNOCKBACK_RESISTANCE).setBaseValue(0.0);

        // Set initial velocity on target before extra knockback
        Vec initialVelocity = new Vec(2.0, 0.0, 0.0);
        target.setVelocity(initialVelocity);

        // Apply extra knockback (level 1) along +Z direction (yaw = 180 -> dx = 0, dz = 1)
        boolean applied = knockbackFeature.applyAttackKnockback(attacker, target, 1);
        assertTrue(applied, "Extra knockback should be applied successfully");

        Vec resultingVelocity = target.getVelocity();

        // Extra knockback must halve the target's existing velocity.x (2.0 / 2.0 = 1.0)
        assertEquals(1.0, resultingVelocity.x(), 0.0001, "Target initial velocity X (2.0) must be halved to 1.0 during extra knockback calculation");
    }
}
