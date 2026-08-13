package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import net.minestom.server.tag.Tag;

public class AFKManager {
    private static final Tag<Boolean> AFK_STATUS = Tag.Boolean("afk_status").defaultValue(false);
    private static final Tag<Long> LAST_ACTIVITY = Tag.Long("last_activity").defaultValue(0L);
    private static final long AFK_TIMEOUT = 5 * 60 * 1000L; // 5 minutes
    private final OpManager opManager;
    private final PlayerDataManager playerDataManager;

    // 생성자에서 opManager 주입. setOpManager 후 초기화 race 방지.
    public AFKManager(OpManager opManager, PlayerDataManager playerDataManager) {
        this.opManager = opManager;
        this.playerDataManager = playerDataManager;
    }

    public void updateActivity(Player player) {
        long now = System.currentTimeMillis();
        long last = player.getTag(LAST_ACTIVITY);
        
        // Optimization: Only update map if at least 1 second has passed
        if (now - last > 1000) {
            player.setTag(LAST_ACTIVITY, now);
        }
        
        if (player.getTag(AFK_STATUS)) {
            setAFK(player, false);
        }
    }

    public void toggleAFK(Player player) {
        if (player.getTag(AFK_STATUS)) {
            setAFK(player, false);
        } else {
            setAFK(player, true);
        }
    }

    public void setAFK(Player player, boolean afk) {
        if (afk) {
            player.setTag(AFK_STATUS, true);
            player.sendMessage(Component.text("잠수 상태로 전환되었습니다.", NamedTextColor.YELLOW));
        } else {
            player.setTag(AFK_STATUS, false);
            player.sendMessage(Component.text("잠수 상태를 해제했습니다.", NamedTextColor.GREEN));
        }
    }

    public boolean isAFK(Player player) {
        return player.getTag(AFK_STATUS);
    }

    public void checkAFK() {
        long now = System.currentTimeMillis();
        for (Player player : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (opManager != null && playerDataManager != null
                    && opManager.hasModeratorPermission(player, playerDataManager))
                continue; // 운영진(MOD 이상)은 AFK 추방 면제

            long last = player.getTag(LAST_ACTIVITY);
            if (last == 0L) last = now; // 처음엔 킥 방지
            
            if (now - last > AFK_TIMEOUT && !player.getTag(AFK_STATUS)) {
                player.kick(Component.text("§c[AFK] 5분 이상 움직임이 없어 서버에서 추방되었습니다.", NamedTextColor.RED));
            }
        }
    }

    public void onDisconnect(Player player) {
        // Tag is automatically GC'd when player object is removed
    }
}
