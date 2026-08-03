package io.github.togar2.pvp.feature.explosion;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

/**
 * Verifies the explosion damage formula against vanilla 1.21.11
 * {@code ExplosionDamageCalculator.getEntityDamageAmount}:
 *
 * <pre>doubleRadius = radius * 2.0
 * dist = sqrt(distanceToSqr) / doubleRadius
 * pow  = (1 - dist) * exposure
 * damage = (pow * pow + pow) / 2.0 * 7.0 * doubleRadius + 1.0</pre>
 *
 * The supplier uses a local {@code strength = getStrength() * 2.0} (i.e. doubleRadius) for both
 * the distance normalization and the 7x multiplier, matching vanilla exactly.
 */
public class ExplosionDamageVanillaParityTest {

    /** Vanilla formula with doubleRadius. */
    private static double vanillaDamage(double radius, double euclideanDist, double exposure) {
        double doubleRadius = radius * 2.0;
        double dist = euclideanDist / doubleRadius;
        double pow = (1.0 - dist) * exposure;
        return (pow * pow + pow) / 2.0 * 7.0 * doubleRadius + 1.0;
    }

    /** Current helper: (impact*impact + impact) / 2 * 7 * maxDistance + 1, with maxDistance = doubleRadius. */
    private static double currentDamage(double radius, double euclideanDist, double exposure) {
        double doubleRadius = radius * 2.0;
        double dist = euclideanDist / doubleRadius;
        double impact = (1.0 - dist) * exposure;
        return VanillaExplosionSupplier.calculateExplosionDamage(impact, doubleRadius);
    }

    @Test
    @DisplayName("TNT (radius 4): damage matches vanilla at several distances, full exposure")
    void testTntFullExposure() {
        double radius = 4.0;
        double exposure = 1.0;
        for (double d : new double[]{0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 7.9}) {
            double expected = vanillaDamage(radius, d, exposure);
            double actual = currentDamage(radius, d, exposure);
            assertEquals(expected, actual, 1e-6, "TNT damage at d=" + d + " must match vanilla");
        }
    }

    @Test
    @DisplayName("Partial exposure (0.5) halves the pow term consistently with vanilla")
    void testPartialExposure() {
        double radius = 4.0;
        double exposure = 0.5;
        assertEquals(vanillaDamage(radius, 2.0, exposure), currentDamage(radius, 2.0, exposure), 1e-6);
        assertEquals(vanillaDamage(radius, 4.0, exposure), currentDamage(radius, 4.0, exposure), 1e-6);
    }

    @Test
    @DisplayName("At distance == doubleRadius the damage floor is 1.0 (pow = 0)")
    void testRangeEdge() {
        // dist = doubleRadius -> dist/doubleRadius = 1 -> pow = 0 -> damage = 1.0
        double radius = 4.0;
        assertEquals(1.0, vanillaDamage(radius, radius * 2.0, 1.0), 1e-9);
        assertEquals(1.0, currentDamage(radius, radius * 2.0, 1.0), 1e-9);
    }
}
