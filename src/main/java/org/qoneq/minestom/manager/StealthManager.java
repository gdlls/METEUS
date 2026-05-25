package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

public class StealthManager {
    private final PlayerDataManager playerDataManager;
    private final Set<UUID> stealthedPlayers;

    public StealthManager(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
        this.stealthedPlayers = new HashSet<>();
    }

    public void toggleStealth(Player player) {
        boolean currentState = isStealthed(player);
        setStealth(player, !currentState);
    }

    public void setStealth(Player player, boolean stealth) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.setStealthed(stealth);

        if (stealth) {
            stealthedPlayers.add(player.getUuid());
            player.sendMessage(Component.text("§b[!] 은신(Stealth) 모드가 활성화되었습니다."));
            player.sendMessage(Component.text("§7이제 다른 플레이어들에게 보이지 않으며 탭 리스트에서도 숨겨집니다."));
        } else {
            stealthedPlayers.remove(player.getUuid());
            player.sendMessage(Component.text("§e[!] 은신(Stealth) 모드가 비활성화되었습니다."));
        }

        // Update database
        playerDataManager.save(player.getUuid());
    }

    public boolean isStealthed(Player player) {
        return stealthedPlayers.contains(player.getUuid());
    }

    public boolean isStealth(UUID uuid) {
        return stealthedPlayers.contains(uuid);
    }
}
