package org.qoneq.minestom.manager;

import net.minestom.server.entity.Player;

public interface DisconnectHandler {
    /**
     * Called when a player disconnects from the server.
     * Managers should implement this to clean up memory, queues, pending invites, and active sessions.
     * 
     * @param player The player who disconnected.
     */
    void onDisconnect(Player player);
}
