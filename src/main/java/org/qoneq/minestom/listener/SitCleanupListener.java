package org.qoneq.minestom.listener;

import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import org.qoneq.minestom.command.SitCommand;

public class SitCleanupListener {
    public static void register(EventNode<Event> node) {
        node.addListener(PlayerMoveEvent.class, event -> {
            var previous = event.getPlayer().getPosition();
            var current = event.getNewPosition();
            if (previous.x() == current.x() && previous.y() == current.y() && previous.z() == current.z()) {
                return;
            }
            if (Boolean.TRUE.equals(event.getPlayer().getTag(SitCommand.SIT_TAG))) {
                SitCommand.unsit(event.getPlayer());
            }
        });

        node.addListener(PlayerDisconnectEvent.class, event -> {
            SitCommand.unsit(event.getPlayer());
        });


        node.addListener(net.minestom.server.event.player.PlayerSpawnEvent.class, event -> {

            if (event.isFirstSpawn()) return;
            if (Boolean.TRUE.equals(event.getPlayer().getTag(SitCommand.SIT_TAG))) {
                SitCommand.unsit(event.getPlayer());
            }
        });

        node.addListener(net.minestom.server.event.player.PlayerDeathEvent.class, event -> {
            SitCommand.unsit(event.getPlayer());
        });


    }
}
