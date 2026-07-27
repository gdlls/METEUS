package io.github.togar2.pvp.utils;

import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.Vec;

import java.util.Random;

public final class VanillaProjectileMath {
	public static final double PROJECTILE_UNCERTAINTY = 0.0172275D;
	public static final double ARROW_GRAVITY = 0.05D;
	public static final double AIR_DRAG = 0.99D;
	public static final double WATER_DRAG = 0.6D;
	public static final double WATER_DRAG_THROWN = 0.8D;
	public static final double BOW_MAX_POWER = 3.0D;
	public static final double CROSSBOW_ARROW_POWER = 3.15D;
	public static final double CROSSBOW_FIREWORK_POWER = 1.6D;
	public static final double PROJECTILE_EYE_Y_OFFSET = 0.10000000149011612D;

	private VanillaProjectileMath() {
	}

	public static double bowPower(long ticks) {
		// vanilla BowItem.getPowerForTime(): float math
		float seconds = (float) ticks / 20.0F;
		float power = (seconds * seconds + seconds * 2.0F) / 3.0F;
		return Math.min(power, 1.0F);
	}

	public static Vec rotationVector(float pitch, float yaw) {
		double pitchRadians = pitch * 0.017453292D;
		double yawRadians = -yaw * 0.017453292D;
		double yawCos = Math.cos(yawRadians);
		double yawSin = Math.sin(yawRadians);
		double pitchCos = Math.cos(pitchRadians);
		double pitchSin = Math.sin(pitchRadians);
		return new Vec(yawSin * pitchCos, -pitchSin, yawCos * pitchCos);
	}

	public static Vec projectileRotationVector(float pitch, float yaw, float yBias) {
		double pitchRadians = pitch * 0.017453292D;
		double biasedPitchRadians = (pitch + yBias) * 0.017453292D;
		double yawRadians = -yaw * 0.017453292D;
		double yawCos = Math.cos(yawRadians);
		double yawSin = Math.sin(yawRadians);
		double pitchCos = Math.cos(pitchRadians);
		double biasedPitchSin = Math.sin(biasedPitchRadians);
		return new Vec(yawSin * pitchCos, -biasedPitchSin, yawCos * pitchCos);
	}

	public static Vec rotateAroundAxis(Vec vector, Vec axis, double degrees) {
		double angle = Math.toRadians(degrees);
		double cos = Math.cos(angle);
		double sin = Math.sin(angle);
		double dot = axis.dot(vector);
		return vector.mul(cos)
				.add(axis.cross(vector).mul(sin))
				.add(axis.mul(dot * (1.0D - cos)));
	}

	public static Vec shootVector(double dx, double dy, double dz, double power, double divergence, Random random) {
		double length = Math.sqrt(dx * dx + dy * dy + dz * dz);
		dx /= length;
		dy /= length;
		dz /= length;

		double uncertainty = PROJECTILE_UNCERTAINTY * divergence;
		dx += triangle(random, 0.0D, uncertainty);
		dy += triangle(random, 0.0D, uncertainty);
		dz += triangle(random, 0.0D, uncertainty);

		double multiplier = ServerFlag.SERVER_TICKS_PER_SECOND * power;
		return new Vec(dx * multiplier, dy * multiplier, dz * multiplier);
	}

	public static Vec addShooterVelocity(Vec projectileVelocity, Vec shooterActualVelocity,
	                                     Vec shooterVelocity, boolean shooterOnGround) {
		return projectileVelocity.add(
				shooterActualVelocity.x(),
				shooterOnGround ? 0.0D : shooterVelocity.y(),
				shooterActualVelocity.z()
		);
	}

	public static double triangle(Random random, double mode, double deviation) {
		return mode + deviation * (random.nextDouble() - random.nextDouble());
	}
}
