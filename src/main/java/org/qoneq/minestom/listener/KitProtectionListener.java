package org.qoneq.minestom.listener;

import net.minestom.server.coordinate.Point;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.event.player.PlayerBlockPlaceEvent;
import net.minestom.server.instance.Instance;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;

public class KitProtectionListener {
    public static void register(EventNode<Event> node) {
        node.addListener(PlayerBlockBreakEvent.class, event -> {
            // UHC/Crystal 키트는 블록 파괴 허용
            if (canBuild(event.getInstance())) {
                return;
            }
            // 로비가 아니면 블록 파괴 금지
            if (!isLobby(event.getInstance())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(Component.text("[!] ", NamedTextColor.RED)
                        .append(Component.text("맵 파괴가 금지되어 있습니다!", NamedTextColor.WHITE, TextDecoration.BOLD)));
            }
        });

        node.addListener(PlayerBlockPlaceEvent.class, event -> {
            // UHC/Crystal 키트는 블록 설치 허용
            if (canBuild(event.getInstance())) {
                return;
            }
            // 로비가 아니면 블록 설치 금지
            if (!isLobby(event.getInstance())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(Component.text("[!] ", NamedTextColor.RED)
                        .append(Component.text("맵에 블록을 설치할 수 없습니다!", NamedTextColor.WHITE, TextDecoration.BOLD)));
            }
        });
    }

    private static boolean isLobby(Instance instance) {
        // Simple check, can be improved with InstanceManager or tags
        if (instance == null) return false;
        net.minestom.server.tag.Tag<String> worldTypeTag = net.minestom.server.tag.Tag.String("world_type");
        return "lobby".equals(instance.getTag(worldTypeTag));
    }

    private static boolean canBuild(Instance instance) {
        // UHC/Crystal 키트는 can_build 태그가 true로 설정됨
        if (instance == null) return false;
        Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
        return canBuild != null && canBuild;
    }
}
