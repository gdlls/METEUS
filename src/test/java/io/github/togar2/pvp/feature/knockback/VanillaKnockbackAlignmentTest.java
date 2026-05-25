package io.github.togar2.pvp.feature.knockback;

import org.junit.Test;

import java.lang.reflect.Field;

import static org.junit.Assert.assertEquals;

public class VanillaKnockbackAlignmentTest {
	private static final double EPSILON = 1.0E-12;

	@Test
	public void modernAirborneKnockbackKeepsVerticalVelocity() {
		assertEquals(-3.25, VanillaKnockbackFeature.calculateModernVerticalVelocity(-3.25, 8.0, 8.0, false), EPSILON);
		assertEquals(4.5, VanillaKnockbackFeature.calculateModernVerticalVelocity(4.5, 8.0, 8.0, false), EPSILON);
	}

	@Test
	public void modernGroundedKnockbackUsesVanillaVerticalFormula() {
		assertEquals(7.0, VanillaKnockbackFeature.calculateModernVerticalVelocity(-2.0, 8.0, 8.0, true), EPSILON);
	}

	@Test
	public void modernGroundedKnockbackCapsVerticalVelocity() {
		assertEquals(8.0, VanillaKnockbackFeature.calculateModernVerticalVelocity(4.0, 8.0, 8.0, true), EPSILON);
	}

	@Test
	public void directionRandomizationThresholdMatchesVanillaJava() throws Exception {
		Field field = VanillaKnockbackFeature.class.getDeclaredField("MIN_DIRECTION_LENGTH_SQUARED");
		field.setAccessible(true);

		assertEquals(9.999999747378752E-6, field.getDouble(null), EPSILON);
	}
}
