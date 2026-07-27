package io.github.togar2.pvp.player;

public final class VanillaPlayerRules {
	private VanillaPlayerRules() {
	}

	/**
	 * Vanilla Player.setRemainingFireTicks(): invulnerable players keep at most 1 fire tick.
	 */
	public static int getAppliedFireTicks(int requestedTicks, boolean invulnerablePlayer) {
		return invulnerablePlayer ? Math.min(requestedTicks, 1) : requestedTicks;
	}
}
