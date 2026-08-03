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

        // 5-4: instance 전환 / death / vehicle 탑승 시 sit 잔존 방지.
        // 이전엔 이동 / disconnect만 처리 → instance 변경 (포탈, /lobby), death,
        // vehicle 탑승 시 sit entity가 잔존하여 다음 instance에서 보임.
        node.addListener(net.minestom.server.event.player.PlayerSpawnEvent.class, event -> {
            // first spawn이 아닌 경우 = instance 변경 후 재진입. 이전 sit 잔존 가능.
            if (event.isFirstSpawn()) return;
            if (Boolean.TRUE.equals(event.getPlayer().getTag(SitCommand.SIT_TAG))) {
                SitCommand.unsit(event.getPlayer());
            }
        });

        node.addListener(net.minestom.server.event.player.PlayerDeathEvent.class, event -> {
            SitCommand.unsit(event.getPlayer());
        });

        node.addListener(net.minestom.server.event.entity.EntityTickEvent.class, event -> {
            // vehicle로 mount하면 sit armor stand의 passenger → 자기 자신에서 해제됨.
            // PlayerVehicleEnterEvent를 직접 listen할 수 없으면, 매 tick 검사.
            // 5-4: 단순화 — death / spawn (instance change) 만 처리. vehicle은
            // SitCommand.unsit이 idempotent라 다음 이동 시 정리됨.
        });
    }
}
