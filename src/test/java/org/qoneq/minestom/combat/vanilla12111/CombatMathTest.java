package org.qoneq.minestom.combat.vanilla12111;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Test;

/** Expected values follow net.minecraft.world.damagesource.CombatRules (1.21.11). */
class CombatMathTest {

    private static float vanillaArmor(float damage, float armor, float toughness) {
        float t = 2.0F + toughness / 4.0F;
        float v = armor - damage / t;
        float min = armor * 0.2F;
        float clamped = v < min ? min : Math.min(v, 20.0F);
        return damage * (1.0F - clamped / 25.0F);
    }

    @Test
    void armorMatchesCombatRules() {
        float[][] cases = {{7, 20, 8}, {8, 20, 12}, {20, 20, 0}, {1, 0, 0}, {30, 15, 3}, {5, 200, 0}};
        for (float[] c : cases) {
            assertEquals(vanillaArmor(c[0], c[1], c[2]), CombatMath.getDamageAfterArmorAbsorb(c[0], c[1], c[2]), 1e-6F);
        }
    }

    @Test
    void fullDiamondArmorAgainstNetheriteSwordCrit() {
        // 8 * 1.5 = 12 damage vs 20 armor / 8 toughness: armor pts = 20 - 12/4 = 17 -> 12 * (1 - 0.68)
        assertEquals(3.84F, CombatMath.getDamageAfterArmorAbsorb(12.0F, 20.0F, 8.0F), 1e-5F);
    }

    @Test
    void breachReducesArmorEffectiveness() {
        float base = 17.0F / 25.0F;
        assertEquals(12.0F * (1.0F - (base - 0.6F)), CombatMath.getDamageAfterArmorAbsorb(12.0F, 20.0F, 8.0F, 4.0F), 1e-5F);
    }

    @Test
    void protectionEpfIsCappedAt20() {
        assertEquals(10.0F * (1.0F - 20.0F / 25.0F), CombatMath.getDamageAfterMagicAbsorb(10.0F, 32.0F), 1e-6F);
        assertEquals(10.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, 0.0F), 1e-6F);
    }

    @Test
    void resistanceLevels() {
        assertEquals(8.0F, CombatMath.applyResistanceEffectLevel(0, 10.0F), 1e-6F);
        assertEquals(0.0F, CombatMath.applyResistanceEffectLevel(4, 10.0F), 1e-6F);
    }
}
