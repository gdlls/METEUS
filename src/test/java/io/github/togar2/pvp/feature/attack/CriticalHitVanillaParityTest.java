package io.github.togar2.pvp.feature.attack;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

/**
 * Verifies {@link VanillaCriticalFeature} against vanilla 1.21.11 {@code Player.canCriticalAttack}:
 *
 * <pre>fallDistance > 0 && !onGround && !onClimbable && !inWater && !isMobilityRestricted
 *     && !isPassenger && target instanceof LivingEntity && !isSprinting</pre>
 *
 * For a {@link net.minestom.server.entity.Player}, {@code isMobilityRestricted()} ==
 * {@code hasEffect(BLINDNESS)}, which is what the implementation checks. Note vanilla does NOT
 * allow crits while sprinting.
 */
public class CriticalHitVanillaParityTest {

    // signature: (strongAttack, hasFallDistance, onGround, onClimbable, inWater, blindness, isPassenger, isSprinting)
    private static boolean crit(boolean... args) {
        return VanillaCriticalFeature.meetsModernCriticalConditions(
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7]);
    }

    @Test
    @DisplayName("Full vanilla critical conditions produce a critical")
    void testFullCriticalConditions() {
        assertTrue(crit(true, true, false, false, false, false, false, false));
    }

    @Test
    @DisplayName("Each vanilla exclusion individually cancels the critical")
    void testExclusions() {
        // strongAttack
        assertFalse(crit(false, true, false, false, false, false, false, false), "weak attack cannot crit");
        // fallDistance > 0
        assertFalse(crit(true, false, false, false, false, false, false, false), "no fall distance cannot crit");
        // !onGround
        assertFalse(crit(true, true, true, false, false, false, false, false), "grounded cannot crit");
        // !onClimbable
        assertFalse(crit(true, true, false, true, false, false, false, false), "climbing cannot crit");
        // !inWater
        assertFalse(crit(true, true, false, false, true, false, false, false), "in water cannot crit");
        // !blindness (vanilla isMobilityRestricted for players)
        assertFalse(crit(true, true, false, false, false, true, false, false), "blinded cannot crit");
        // !isPassenger
        assertFalse(crit(true, true, false, false, false, false, true, false), "passenger cannot crit");
        // !isSprinting (vanilla also excludes sprinting)
        assertFalse(crit(true, true, false, false, false, false, false, true), "sprinting cannot crit");
    }

    @Test
    @DisplayName("Critical damage multiplier is 1.5x")
    void testDamageMultiplier() {
        VanillaCriticalFeature feature = new VanillaCriticalFeature(null);
        assertEquals(15.0f, feature.applyToDamage(10.0f), 1e-6f, "Critical must multiply base damage by 1.5");
    }
}
