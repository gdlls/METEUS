package io.github.togar2.pvp.enchantment;

/**
 * 1.21.11 vanilla net.minecraft.world.level.FeatherFallingCalc — the safe-fall-distance boost
 * applied by the Feather Falling enchantment per level. Used to extend the player's
 * {@code SAFE_FALL_DISTANCE} attribute at fall-damage time so the effective safe distance
 * matches vanilla exactly.
 *
 * <pre>
 *  level 0 → 0
 *  level 1 → 2
 *  level 2 → 3
 *  level 3 → 4
 *  level 4 → 5
 *  level 5+ → 6   (vanilla Feather Falling caps at level V but data values higher still apply)
 * </pre>
 */
public final class FeatherFallingCalc {
	private FeatherFallingCalc() {
	}

	public static int get(int level) {
		if (level <= 0) return 0;
		return switch (level) {
			case 1 -> 2;
			case 2 -> 3;
			case 3 -> 4;
			case 4 -> 5;
			default -> 6;
		};
	}
}
