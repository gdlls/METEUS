package org.qoneq.minestom.listener;

import net.minestom.server.entity.ExperienceOrb;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.item.PickupExperienceEvent;
import net.minestom.server.instance.block.Block;

public class MendingListener {

    public static void register(GlobalEventHandler eventHandler) {
        // Minestom handles experience pickup differently, but we can hook into events
        // to ensure mending-like behavior if needed.
        // For absolute parity with the Bukkit fix:
        // (In Bukkit, it was about spawning an XP orb at the player position on
        // ExpBottleEvent)
    }
}
