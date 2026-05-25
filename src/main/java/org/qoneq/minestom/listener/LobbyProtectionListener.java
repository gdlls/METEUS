package org.qoneq.minestom.listener;

import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.event.player.PlayerBlockPlaceEvent;
import net.minestom.server.event.player.PlayerBlockInteractEvent;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.instance.Instance;
import org.qoneq.minestom.manager.WorldManager;

public class LobbyProtectionListener {
    private static Instance lobbyInstance;

    public static void register(EventNode<Event> node, WorldManager worldManager) {
        Instance lobby = worldManager.getLobby();
        lobbyInstance = lobby;

        node.addListener(PlayerBlockBreakEvent.class, event -> {
            if (event.getInstance() == lobby)
                event.setCancelled(true);
        });

        node.addListener(PlayerBlockPlaceEvent.class, event -> {
            // 봇 FFA 월드에서는 블럭 설치 허용
            if (worldManager.isFfaInstance(event.getInstance()))
                return;

            if (event.getInstance() == lobby)
                event.setCancelled(true);
        });

        node.addListener(PlayerBlockInteractEvent.class, event -> {
            if (event.getInstance() == lobby)
                event.setCancelled(true);
        });

        node.addListener(EntityDamageEvent.class, event -> {
            if (worldManager.isFfaInstance(event.getEntity().getInstance()))
                return;

            if (event.getEntity().getInstance() == lobby)
                event.setCancelled(true);
        });

        node.addListener(PlayerSpawnEvent.class, event -> {
            handleInvulnerability(event.getPlayer());
        });
    }

    private static void handleInvulnerability(Player player) {
        if (lobbyInstance != null && player.getInstance() == lobbyInstance) {
            player.setInvulnerable(true);
        } else {
            player.setInvulnerable(false);
        }
    }
}
