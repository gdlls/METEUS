package com.andrei1058.bedwars.support.paper;

import org.bukkit.entity.ArmorStand;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;

/**
 * Stops server-side ticking of BedWars' own static hologram and generator
 * display stands (Paper {@code ArmorStand#setCanTick}).
 *
 * <p>These stands are invisible markers without gravity; BedWars changes them
 * only through their name, head pose and equipment, which Paper still sends
 * for non-ticking stands. Ticking them did no visible work, yet generator
 * holograms exist once per loaded language for every generator, so thousands
 * of them ran the full living-entity tick in busy arenas (about a sixth of the
 * main thread at 128 players). On servers without the API this is a no-op.
 */
public final class StaticArmorStands {
    private static final MethodHandle SET_CAN_TICK = find();

    private StaticArmorStands() {
    }

    private static MethodHandle find() {
        try {
            return MethodHandles.publicLookup().findVirtual(ArmorStand.class, "setCanTick",
                    MethodType.methodType(void.class, boolean.class));
        } catch (ReflectiveOperationException | RuntimeException absent) {
            return null;
        }
    }

    /** Applies to marker stands without gravity only; anything else keeps ticking. */
    public static void freeze(ArmorStand stand) {
        if (SET_CAN_TICK == null || stand == null || !stand.isMarker() || stand.hasGravity()) return;
        try {
            SET_CAN_TICK.invoke(stand, false);
        } catch (Throwable ignored) {
            // Keep the vanilla behaviour if the call is refused.
        }
    }
}
