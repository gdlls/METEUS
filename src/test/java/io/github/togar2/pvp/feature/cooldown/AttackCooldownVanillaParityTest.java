package io.github.togar2.pvp.feature.cooldown;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

/**
 * Verifies {@link VanillaAttackCooldownFeature#calculateAttackCooldownProgress} against
 * vanilla 1.21.11 {@code Player.getAttackStrengthScale}:
 *
 * <pre>scale = clamp((attackStrengthTicker + 0.5F) / getCurrentItemAttackStrengthDelay(), 0, 1)
 * getCurrentItemAttackStrengthDelay() = (int)(1.0 / ATTACK_SPEED * 20.0)</pre>
 *
 * The delay is INT-truncated in vanilla, which matters for non-integer attack speeds
 * (e.g. mace = 1.6 -&gt; 12.5 -&gt; 12 ticks).
 */
public class AttackCooldownVanillaParityTest {

    @Test
    @DisplayName("Integer attack speed: delay is exact and matches vanilla")
    void testIntegerAttackSpeed() {
        // Sword attack speed 4.0 -> delay = (int)(1/4.0 * 20) = 5
        assertEquals(0.1, VanillaAttackCooldownFeature.calculateAttackCooldownProgress(0, 4.0), 1e-9,
                "t=0: (0 + 0.5)/5 = 0.1");
        assertEquals(0.9, VanillaAttackCooldownFeature.calculateAttackCooldownProgress(4, 4.0), 1e-9,
                "t=4: (4 + 0.5)/5 = 0.9");
        assertEquals(1.0, VanillaAttackCooldownFeature.calculateAttackCooldownProgress(5, 4.0), 1e-9,
                "t=5: (5 + 0.5)/5 clamped to 1.0");
    }

    @Test
    @DisplayName("Non-integer attack speed (mace 1.6): vanilla keeps the float delay 12.5 (no int truncation)")
    void testMaceFloatDelay() {
        // Vanilla getCurrentItemAttackStrengthDelay() = (float)(1.0 / 1.6 * 20.0) = 12.5f.
        // getAttackStrengthScale(0.5F) = clamp((ticker + 0.5) / 12.5, 0, 1).
        double maceProgressAt11 = VanillaAttackCooldownFeature.calculateAttackCooldownProgress(11, 1.6);
        double expectedVanilla = (11 + 0.5) / 12.5; // 11.5/12.5 = 0.92

        assertEquals(expectedVanilla, maceProgressAt11, 1e-9,
                "Mace delay must be the vanilla float 12.5, NOT int-truncated to 12");

        // (12 + 0.5)/12.5 = 1.0 exactly -> fully charged at t=12
        assertEquals(1.0, VanillaAttackCooldownFeature.calculateAttackCooldownProgress(12, 1.6), 1e-9,
                "Mace is fully charged at t=12 with the 12.5 float delay");
        // t=11 is NOT yet full charge under the float delay
        assertTrue(maceProgressAt11 < 1.0, "t=11 must not be fully charged under the float delay");
    }
}
