package io.github.togar2.pvp.enchantment;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.BeforeAll;

import net.minestom.server.MinecraftServer;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.entity.EntityType;
import io.github.togar2.pvp.enchantment.enchantments.DamageEnchantment;

import static org.junit.jupiter.api.Assertions.*;

/**
 * 31-1 fix 검증: Smite와 Bane of Arthropods 인챈트가 vanilla 1.21.11
 * EntityType 분류에 따라 정확히 보너스 데미지를 주는지 확인.
 *
 * <p>이전 togar2 구현은 Sharpness만 DamageEnchantment으로 등록해서
 * Smite V 검으로 좀비를 때려도 +12.5 데미지 보너스가 0이었다.</p>
 */
public class SmiteBaneRegistrationTest {

    @BeforeAll
    static void setup() {
        if (MinecraftServer.process() == null) {
            MinecraftServer.init();
        }
        CombatEnchantments.registerAll();
    }

    @Test
    void smite_isRegistered() {
        CombatEnchantment smite = CombatEnchantments.get(Enchantment.SMITE);
        assertNotNull(smite, "Smite must be registered in CombatEnchantments");
        assertTrue(smite instanceof DamageEnchantment, "Smite must be a DamageEnchantment");
    }

    @Test
    void baneOfArthropods_isRegistered() {
        CombatEnchantment bane = CombatEnchantments.get(Enchantment.BANE_OF_ARTHROPODS);
        assertNotNull(bane, "Bane of Arthropods must be registered");
        assertTrue(bane instanceof DamageEnchantment, "Bane must be a DamageEnchantment");
    }

    @Test
    void fireProtection_isRegistered() {
        CombatEnchantment fp = CombatEnchantments.get(Enchantment.FIRE_PROTECTION);
        assertNotNull(fp, "Fire Protection must be registered");
    }

    @Test
    void projectileProtection_isRegistered() {
        CombatEnchantment pp = CombatEnchantments.get(Enchantment.PROJECTILE_PROTECTION);
        assertNotNull(pp, "Projectile Protection must be registered");
    }

    @Test
    void sharpness_isRegistered() {
        // 회귀 검증: Sharpness는 원래 잘 등록되어 있었음.
        CombatEnchantment sharpness = CombatEnchantments.get(Enchantment.SHARPNESS);
        assertNotNull(sharpness, "Sharpness must remain registered");
        assertTrue(sharpness instanceof DamageEnchantment, "Sharpness must be a DamageEnchantment");
    }

    @Test
    void smite_givesBonusVsUndead() throws Exception {
        // Smite V vs zombie: +12.5 bonus
        // CombatTargetCache는 thread-local이라 reflection으로 우회.
        var smite = CombatEnchantments.get(Enchantment.SMITE);
        assertNotNull(smite);
        // undead/arthropod 판정은 reflection으로 호출 (package-private).
        java.lang.reflect.Method isUndead = DamageEnchantment.class
                .getDeclaredMethod("isUndead", net.minestom.server.entity.LivingEntity.class);
        isUndead.setAccessible(true);
        // 1.21.11 zombie: minecraft:zombie
        var zombie = makeLiving(EntityType.ZOMBIE);
        assertTrue((Boolean) isUndead.invoke(null, zombie), "zombie is undead");
        var skeleton = makeLiving(EntityType.SKELETON);
        assertTrue((Boolean) isUndead.invoke(null, skeleton), "skeleton is undead");
        var drowned = makeLiving(EntityType.DROWNED);
        assertTrue((Boolean) isUndead.invoke(null, drowned), "drowned is undead");
        var wither = makeLiving(EntityType.WITHER);
        assertTrue((Boolean) isUndead.invoke(null, wither), "wither is undead");
        var witherSkeleton = makeLiving(EntityType.WITHER_SKELETON);
        assertTrue((Boolean) isUndead.invoke(null, witherSkeleton), "wither_skeleton is undead");
        var phantom = makeLiving(EntityType.PHANTOM);
        assertTrue((Boolean) isUndead.invoke(null, phantom), "phantom is undead");
        var bogged = makeLiving(EntityType.BOGGED);
        assertTrue((Boolean) isUndead.invoke(null, bogged), "bogged is undead");
        // Non-undead
        var player = makeLiving(EntityType.PLAYER);
        assertFalse((Boolean) isUndead.invoke(null, player), "player is NOT undead");
        var creeper = makeLiving(EntityType.CREEPER);
        assertFalse((Boolean) isUndead.invoke(null, creeper), "creeper is NOT undead");
        var piglin = makeLiving(EntityType.PIGLIN);
        assertFalse((Boolean) isUndead.invoke(null, piglin), "piglin is NOT undead");
    }

    @Test
    void bane_givesBonusVsArthropod() throws Exception {
        java.lang.reflect.Method isArthropod = DamageEnchantment.class
                .getDeclaredMethod("isArthropod", net.minestom.server.entity.LivingEntity.class);
        isArthropod.setAccessible(true);
        // 1.21.11 arthropods
        assertTrue((Boolean) isArthropod.invoke(null, makeLiving(EntityType.SPIDER)), "spider is arthropod");
        assertTrue((Boolean) isArthropod.invoke(null, makeLiving(EntityType.CAVE_SPIDER)), "cave_spider is arthropod");
        assertTrue((Boolean) isArthropod.invoke(null, makeLiving(EntityType.BEE)), "bee is arthropod");
        assertTrue((Boolean) isArthropod.invoke(null, makeLiving(EntityType.SILVERFISH)), "silverfish is arthropod");
        assertTrue((Boolean) isArthropod.invoke(null, makeLiving(EntityType.ENDERMITE)), "endermite is arthropod");
        // Non-arthropod
        assertFalse((Boolean) isArthropod.invoke(null, makeLiving(EntityType.PLAYER)), "player is NOT arthropod");
        assertFalse((Boolean) isArthropod.invoke(null, makeLiving(EntityType.ZOMBIE)), "zombie is NOT arthropod");
        assertFalse((Boolean) isArthropod.invoke(null, makeLiving(EntityType.SKELETON)), "skeleton is NOT arthropod");
    }

    @Test
    void bane_slownessDuration_isCorrect() {
        // vanilla 1.21.11 Bane of Arthropods postHit:
        //   - spider/cave_spider: 20*level ticks (level 비례)
        //   - bee/silverfish/endermite: 80 ticks (4초 고정)
        // amplifier는 항상 3 (Slowness IV).
        assertEquals(3, DamageEnchantment.BANE_SLOWNESS_AMPLIFIER, "Slowness IV 고정");

        // Spider formula
        assertEquals(20, DamageEnchantment.baneSlownessDurationTicks(1, EntityType.SPIDER),
                "Bane I spider: 1초");
        assertEquals(40, DamageEnchantment.baneSlownessDurationTicks(2, EntityType.SPIDER),
                "Bane II spider: 2초");
        assertEquals(80, DamageEnchantment.baneSlownessDurationTicks(4, EntityType.SPIDER),
                "Bane IV spider: 4초");
        assertEquals(20, DamageEnchantment.baneSlownessDurationTicks(1, EntityType.CAVE_SPIDER),
                "Bane I cave_spider: 1초 (20 ticks)");

        // Non-spider formula (고정 80)
        assertEquals(80, DamageEnchantment.baneSlownessDurationTicks(1, EntityType.BEE),
                "Bane I bee: 4초 고정");
        assertEquals(80, DamageEnchantment.baneSlownessDurationTicks(5, EntityType.SILVERFISH),
                "Bane V silverfish: 4초 고정");
        assertEquals(80, DamageEnchantment.baneSlownessDurationTicks(1, EntityType.ENDERMITE),
                "Bane I endermite: 4초 고정");

        // level 0 → 0
        assertEquals(0, DamageEnchantment.baneSlownessDurationTicks(0, EntityType.SPIDER),
                "Bane 0 → 0");
    }

    /**
     * Build a dummy {@code LivingEntity} with just an entity type, sufficient
     * for the static isUndead / isArthropod checks. We never call
     * {@code setInstance}, so no Minestom scheduler is touched.
     */
    private static net.minestom.server.entity.LivingEntity makeLiving(EntityType type) {
        return new net.minestom.server.entity.LivingEntity(type) {
            @Override
            public void update(long time) { /* no-op for unit test */ }
        };
    }
}
