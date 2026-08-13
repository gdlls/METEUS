package org.qoneq.minestom.listener;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.event.EventFilter;
import net.minestom.server.event.EventListener;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerCommandEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerBlockInteractEvent;
import net.minestom.server.event.player.PlayerUseItemEvent;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class RuleAgreementListener {

    public static void register(GlobalEventHandler globalEventHandler, PlayerDataManager playerDataManager) {
        EventNode<net.minestom.server.event.Event> node = EventNode.all("rule-agreement");

        // Spawn event: Send rules if not agreed
        node.addListener(PlayerSpawnEvent.class, event -> {
            if (event.isFirstSpawn()) {
                Player player = event.getPlayer();
                // Delay sending rules slightly so it appears after welcome messages
                net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> {
                    if (player.isOnline()) {
                        PlayerStats stats = playerDataManager.getStats(player.getUuid());
                        if (stats != null && !stats.hasAgreedToRules()) {
                            net.minestom.server.MinecraftServer.getCommandManager().execute(player, "rules");
                            player.sendMessage(Component.text(""));
                            player.sendMessage(Component.text("[여기를 클릭해 규칙에 동의해 게임을 시작하세요]")
                                    .color(NamedTextColor.YELLOW)
                                    .decorate(net.kyori.adventure.text.format.TextDecoration.BOLD)
                                    .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/agree")));
                        }
                    }
                }).delay(net.minestom.server.timer.TaskSchedule.tick(20)).schedule();
            }
        });

        // Block movement
        node.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats != null && !stats.hasAgreedToRules()) {
                event.setCancelled(true);
            }
        });

        // Block chat
        node.addListener(PlayerChatEvent.class, event -> {
            Player player = event.getPlayer();
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats != null && !stats.hasAgreedToRules()) {
                event.setCancelled(true);
                player.sendMessage(Component.text("[여기를 클릭해 규칙에 동의해 게임을 시작하세요]")
                        .color(NamedTextColor.YELLOW)
                        .decorate(net.kyori.adventure.text.format.TextDecoration.BOLD)
                        .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/agree")));
            }
        });

        // Block commands except /agree, /rules, /동의, /규칙
        node.addListener(PlayerCommandEvent.class, event -> {
            Player player = event.getPlayer();
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats != null && !stats.hasAgreedToRules()) {
                String cmd = event.getCommand().toLowerCase();
                if (!cmd.startsWith("agree") && !cmd.startsWith("동의") && !cmd.startsWith("rules") && !cmd.startsWith("규칙")) {
                    event.setCancelled(true);
                    player.sendMessage(Component.text("[여기를 클릭해 규칙에 동의해 게임을 시작하세요]")
                            .color(NamedTextColor.YELLOW)
                            .decorate(net.kyori.adventure.text.format.TextDecoration.BOLD)
                            .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/agree")));
                }
            }
        });

        // Block interactions
        node.addListener(PlayerBlockInteractEvent.class, event -> {
            Player player = event.getPlayer();
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats != null && !stats.hasAgreedToRules()) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerUseItemEvent.class, event -> {
            Player player = event.getPlayer();
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats != null && !stats.hasAgreedToRules()) {
                event.setCancelled(true);
            }
        });

        globalEventHandler.addChild(node);
    }
}
