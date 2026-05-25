package org.qoneq.minestom.listener;

import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import org.qoneq.minestom.manager.WorldManager;

/**
 * Item interaction listener.
 * Crystal placement, Respawn Anchor, and Crossbow are all handled by MinestomPvP's
 * VanillaExplosiveFeature and VanillaCrossbowFeature (registered per-instance).
 * Fluid bucket handling is done in GeneralProtectionListener.
 */
public class ItemInteractionListener {
    private final WorldManager worldManager;
    private org.qoneq.minestom.listener.CombatListener combatListener;

    public ItemInteractionListener(WorldManager worldManager) {
        this.worldManager = worldManager;
    }

    public void setCombatListener(org.qoneq.minestom.listener.CombatListener combatListener) {
        this.combatListener = combatListener;
    }

    public void register(EventNode<Event> node) {
        // All item interactions are now handled by:
        // - MinestomPvP VanillaExplosiveFeature (End Crystal, Respawn Anchor)
        // - MinestomPvP VanillaCrossbowFeature (Crossbow)
        // - MinestomPvP VanillaMiscProjectileFeature (Wind Charge)
        // - GeneralProtectionListener (Water/Lava buckets)
    }
}
