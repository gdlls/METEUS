package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.item.Material;

import java.time.Duration;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.qoneq.minestom.listener.CombatListener;

public class EmergencyManager {
    private static final Logger LOGGER = LoggerFactory.getLogger(EmergencyManager.class);
    private final Map<UUID, Long> lastUse = new ConcurrentHashMap<>();
    private final long cooldownMs = 300000; // 5 minutes
    private double minTPS = 15.0;
    private int maxPing = 300;
    private final CombatListener combatListener;
    private final DuelManager duelManager;

    public EmergencyManager(CombatListener combatListener, DuelManager duelManager) {
        this.combatListener = combatListener;
        this.duelManager = duelManager;
        if (combatListener != null) {
            startMonitor();
        }
    }

    private long lastMonitorTime = System.currentTimeMillis();
    private double currentTps = 20.0;

    private void startMonitor() {
        // Disabled by request: removing automatic high ping kick and TPS-based combat cancellation.
        // We still keep the method empty if we want to add non-intrusive monitoring later.
    }

    public void useEmergency(Player player) {
        long now = System.currentTimeMillis();
        Long last = lastUse.get(player.getUuid());

        if (last != null && now - last < cooldownMs) {
            long remaining = (cooldownMs - (now - last)) / 1000;
            player.sendMessage(Component.text("긴급 아이템 쿨다운: " + remaining + "초 남음", NamedTextColor.RED));
            return;
        }

        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        lastUse.put(player.getUuid(), now);
        player.sendMessage(Component.text("긴급 아이템 사용: 체력이 회복되었습니다!", NamedTextColor.GREEN));
    }

    public void onDisconnect(Player player) {
        if (player != null) {
            lastUse.remove(player.getUuid());
        }
    }

    public void emergencyStopAll() {
        // Logic to stop all active duels/battles during shutdown
        // This will be called by Main or a shutdown listener
        LOGGER.info("Emergency stopping all games...");
    }
}
