package org.qoneq.minestom.listener;

import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.ItemDropEvent;
import net.minestom.server.event.player.PlayerSwapItemEvent;
import org.qoneq.minestom.util.MessageUtils;

public class DropProtectionListener {
    public static void register(EventNode<Event> node) {
        // ItemDropEvent logic has been moved to UtilityListener.java

        node.addListener(PlayerSwapItemEvent.class, event -> {
            // Optional: prevent offhand usage if matching old core behavior
            // event.setCancelled(true);
        });
    }
}
