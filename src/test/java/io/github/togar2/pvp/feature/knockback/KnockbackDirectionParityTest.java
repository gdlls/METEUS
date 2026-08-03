package io.github.togar2.pvp.feature.knockback;

import io.github.togar2.pvp.entity.projectile.FireworkRocketEntity;
import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.EntityCreature;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

/**
 * Direct verification of the vanilla damage-knockback *direction* selection
 * ({@code VanillaKnockbackFeature.computeDamageKnockbackDirection}) against 1.21.11:
 *
 * <ul>
 *   <li>Firework rocket overrides {@code calculateHorizontalHurtKnockbackDirection} to
 *       {@code (target - rocket)}, which {@code LivingEntity.hurt} negates - so the knockback
 *       direction is {@code (rocket - target)} i.e. away from the rocket's position.</li>
 *   <li>Generic projectiles use the direct projectile's motion: direction {@code -velocity}.</li>
 *   <li>Melee / source-position damage uses {@code source - target}.</li>
 * </ul>
 */
public class KnockbackDirectionParityTest {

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
    @DisplayName("Firework rocket knockback pushes away from the rocket's position, not its velocity")
    public void testFireworkKnockbackUsesPositionOffset() {
        EntityCreature shooter = new EntityCreature(EntityType.PLAYER);
        shooter.setInstance(instance, new Pos(0, 60, 1));
        // Rocket is at (0, 60, 1); give it a velocity purely along +Z so a naive
        // -velocity direction would point -Z. Vanilla must push -X (away from rocket) instead.
        FireworkRocketEntity rocket = new FireworkRocketEntity(shooter, ItemStack.of(Material.FIREWORK_ROCKET), false);
        rocket.setInstance(instance, new Pos(0, 60, 1));
        rocket.setVelocity(new Vec(0, 0, 4));
        // Rocket velocity +Z -> generic -velocity would be (0, 0, -4).

        EntityCreature target = new EntityCreature(EntityType.ZOMBIE);
        target.setInstance(instance, new Pos(2, 60, 1)); // East of the rocket

        Damage damage = new Damage(DamageType.FIREWORKS, rocket, shooter, null, 1.0f);
        Vec direction = VanillaKnockbackFeature.computeDamageKnockbackDirection(damage, target);

        assertNotNull(direction, "Firework damage must produce a knockback direction");
        // Direction = rocket - target = (0 - 2, 0, 1 - 1) = (-2, 0, 0): away from rocket (-X).
        assertEquals(-2.0, direction.x(), 1e-9, "Firework knockback must push away from the rocket position (-X)");
        assertEquals(0.0, direction.z(), 1e-9, "Firework knockback must have no Z component");
        assertFalse(direction.z() < -1e-9, "Firework must NOT use the naive -velocity direction here");
    }

    @Test
    @DisplayName("Generic projectiles use the direct projectile motion (-velocity)")
    public void testProjectileKnockbackUsesVelocity() {
        EntityCreature shooter = new EntityCreature(EntityType.ZOMBIE);
        shooter.setInstance(instance, new Pos(0, 60, 0));
        WindChargeProjectile projectile = new WindChargeProjectile(shooter);
        projectile.setInstance(instance, new Pos(0, 60, 0));
        projectile.setVelocity(new Vec(3.0, 0, -4.0));

        EntityCreature target = new EntityCreature(EntityType.ZOMBIE);
        target.setInstance(instance, new Pos(2, 60, 0));

        Damage damage = new Damage(DamageType.WIND_CHARGE, projectile, shooter, null, 1.0f);
        Vec direction = VanillaKnockbackFeature.computeDamageKnockbackDirection(damage, target);

        assertNotNull(direction, "Projectile damage must produce a knockback direction");
        assertEquals(-3.0, direction.x(), 1e-9, "Generic projectile knockback direction.x must be -velocity.x");
        assertEquals(4.0, direction.z(), 1e-9, "Generic projectile knockback direction.z must be -velocity.z");
    }

    @Test
    @DisplayName("Melee / source-position damage knocks back from source toward target")
    public void testMeleeKnockbackUsesSourcePosition() {
        Pos sourcePosition = new Pos(4, 60, 4);
        EntityCreature target = new EntityCreature(EntityType.ZOMBIE);
        target.setInstance(instance, new Pos(2, 60, 2));

        // No direct source entity; direction must fall back to the explicit source position.
        Damage damage = new Damage(DamageType.PLAYER_ATTACK, null, null, sourcePosition, 1.0f);
        Vec direction = VanillaKnockbackFeature.computeDamageKnockbackDirection(damage, target);

        assertNotNull(direction, "Melee damage must produce a knockback direction");
        assertEquals(2.0, direction.x(), 1e-9, "Melee knockback direction.x must be source.x - target.x");
        assertEquals(2.0, direction.z(), 1e-9, "Melee knockback direction.z must be source.z - target.z");
    }
}
