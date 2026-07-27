package io.github.togar2.pvp.player;

import net.minestom.server.collision.Aerodynamics;

final class CombatMovementMath {
	static final double VANILLA_SLOW_FALLING_GRAVITY = 0.01;
	static final double VANILLA_LEVITATION_ACCELERATION = 0.05;
	static final double VANILLA_LEVITATION_APPROACH_FACTOR = 0.2;

	private CombatMovementMath() {
	}

	static Aerodynamics withSlowFallingGravity(Aerodynamics aerodynamics) {
		return aerodynamics.withGravity(Math.min(aerodynamics.gravity(), VANILLA_SLOW_FALLING_GRAVITY));
	}

	static double applyVanillaLevitationY(double postPhysicsYPerTick, int amplifier, double verticalAirResistance) {
		double drag = verticalAirResistance == 0 ? 1.0 : verticalAirResistance;
		double preDragY = postPhysicsYPerTick / drag;
		double targetY = VANILLA_LEVITATION_ACCELERATION * (amplifier + 1);
		return (preDragY + (targetY - preDragY) * VANILLA_LEVITATION_APPROACH_FACTOR) * drag;
	}
}
