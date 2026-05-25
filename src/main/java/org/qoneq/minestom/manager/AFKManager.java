package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class AFKManager {
    private final Set<UUID> afkPlayers = ConcurrentHashMap.newKeySet();
    private final Map<UUID, Long> lastActivity = new ConcurrentHashMap<>();
    private static final long AFK_TIMEOUT = 5 * 60 * 1000L; // 5 minutes
    private OpManager opManager;

    public void setOpManager(OpManager opManager) {
        this.opManager = opManager;
    }

    public void updateActivity(Player player) {
        long now = System.currentTimeMillis();
        long last = lastActivity.getOrDefault(player.getUuid(), 0L);
        
        // Optimization: Only update map if at least 1 second has passed
        if (now - last > 1000) {
            lastActivity.put(player.getUuid(), now);
        }
        
        if (afkPlayers.contains(player.getUuid())) {
            setAFK(player, false);
        }
    }

    public void toggleAFK(Player player) {
        if (afkPlayers.contains(player.getUuid())) {
            setAFK(player, false);
        } else {
            setAFK(player, true);
        }
    }

    public void setAFK(Player player, boolean afk) {
        if (afk) {
            afkPlayers.add(player.getUuid());
            player.sendMessage(Component.text("잠수 상태로 전환되었습니다.", NamedTextColor.YELLOW));
        } else {
            afkPlayers.remove(player.getUuid());
            player.sendMessage(Component.text("잠수 상태를 해제했습니다.", NamedTextColor.GREEN));
        }
    }

    public boolean isAFK(UUID uuid) {
        return afkPlayers.contains(uuid);
    }

    public boolean isAFK(Player player) {
        return isAFK(player.getUuid());
    }

    public void checkAFK() {
        long now = System.currentTimeMillis();
        for (Player player : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (opManager != null && opManager.isOp(player))
                continue; // OP는 면제

            long last = lastActivity.getOrDefault(player.getUuid(), now);
            if (now - last > AFK_TIMEOUT && !afkPlayers.contains(player.getUuid())) {
                player.kick(Component.text("§c[AFK] 5분 이상 움직임이 없어 서버에서 추방되었습니다.", NamedTextColor.RED));
            }
        }
    }

    public void onDisconnect(Player player) {
        afkPlayers.remove(player.getUuid());
        lastActivity.remove(player.getUuid());
    }
}
