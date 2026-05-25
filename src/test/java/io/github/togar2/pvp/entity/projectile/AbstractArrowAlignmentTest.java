package io.github.togar2.pvp.entity.projectile;

import net.minestom.server.coordinate.Vec;
import org.junit.Test;

import static org.junit.Assert.assertEquals;

public class AbstractArrowAlignmentTest {
	private static final double EPSILON = 1.0E-12;

	@Test
	public void punchKnockbackUsesVanillaStrengthAndYImpulse() {
		Vec knockback = AbstractArrow.calculatePunchKnockback(new Vec(1, 2, 0), 1, 0.0);

		assertEquals(12.0, knockback.x(), EPSILON);
		assertEquals(2.0, knockback.y(), EPSILON);
		assertEquals(0.0, knockback.z(), EPSILON);
	}

	@Test
	public void punchKnockbackRespectsTargetKnockbackResistance() {
		Vec knockback = AbstractArrow.calculatePunchKnockback(new Vec(1, 0, 0), 2, 0.5);

		assertEquals(12.0, knockback.x(), EPSILON);
		assertEquals(2.0, knockback.y(), EPSILON);
		assertEquals(0.0, knockback.z(), EPSILON);
	}

	@Test
	public void punchKnockbackDoesNotApplyVerticalImpulseWhenHorizontalIsCancelled() {
		Vec knockback = AbstractArrow.calculatePunchKnockback(new Vec(1, 0, 0), 1, 1.0);

		assertEquals(Vec.ZERO, knockback);
	}
}
