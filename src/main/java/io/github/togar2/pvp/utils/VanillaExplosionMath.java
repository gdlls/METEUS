package io.github.togar2.pvp.utils;

public final class VanillaExplosionMath {
	private VanillaExplosionMath() {
	}

	/**
	 * Vanilla client explosion sound pitch: (1.0 + (randA - randB) * 0.2) * 0.7
	 */
	public static float createExplosionSoundPitch(float randomA, float randomB) {
		return (1.0f + (randomA - randomB) * 0.2f) * 0.7f;
	}
}
