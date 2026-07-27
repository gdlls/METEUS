package io.github.togar2.pvp.utils;

import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.Player;
import net.minestom.server.tag.Tag;

/**
 * vanilla ServerPlayer.getKnownMovement(): the movement the client reported THIS tick.
 * <p>
 * Vanilla stores the delta accepted from the latest movement packet and resets
 * it to zero when a client tick ends without movement. Keeping this separately
 * avoids treating Minestom's server-side velocity as client movement.
 */
public final class KnownMovement {
	public static final Tag<Vec> VALUE = Tag.Transient("vanillaKnownMovement");
	public static final Tag<Boolean> RECEIVED_THIS_TICK = Tag.Transient("vanillaReceivedMovementThisTick");

	private KnownMovement() {
	}

	/** Latest accepted client movement in blocks per client tick. */
	public static Vec value(Entity entity) {
		if (entity instanceof Player player) {
			Vec movement = player.getTag(VALUE);
			return movement == null ? Vec.ZERO : movement;
		}
		return entity.getPosition().asVec().sub(entity.getPreviousPosition().asVec());
	}

	public static void record(Player player, Vec movement) {
		player.setTag(VALUE, movement);
		player.setTag(RECEIVED_THIS_TICK, true);
	}

	public static void clientTickEnded(Player player) {
		if (!Boolean.TRUE.equals(player.getTag(RECEIVED_THIS_TICK)))
			player.setTag(VALUE, Vec.ZERO);
		player.setTag(RECEIVED_THIS_TICK, false);
	}

	/**
	 * The player's REAL velocity in Minestom per-second units, derived from the client's per-tick
	 * position delta (vanilla getKnownMovement). Minestom keeps no authoritative velocity for
	 * client-driven players — {@code getVelocity()} holds whatever was last set (a lingering
	 * knockback, or accumulated server-side gravity), which corrupts the {@code velocity/2} term in
	 * the knockback formula. Feeding this real velocity in makes a standing player read ~0, so each
	 * hit produces a clean vanilla knockback instead of a compounded / garbage one.
	 */
	public static Vec realVelocity(Player player) {
		return value(player).mul(ServerFlag.SERVER_TICKS_PER_SECOND);
	}
}
