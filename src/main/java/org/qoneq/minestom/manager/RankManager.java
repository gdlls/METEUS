package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.model.PlayerStats;
import java.util.UUID;

public class RankManager {
    private final PlayerDataManager playerDataManager;
    private final NameTagManager nameTagManager;
    private final ScoreboardManager scoreboardManager;

    public RankManager(PlayerDataManager playerDataManager, NameTagManager nameTagManager,
            ScoreboardManager scoreboardManager) {
        this.playerDataManager = playerDataManager;
        this.nameTagManager = nameTagManager;
        this.scoreboardManager = scoreboardManager;
    }

    public Rank getPlayerRank(UUID uuid) {
        return playerDataManager.getStats(uuid).getRank();
    }

    public void setPlayerRank(UUID uuid, Rank rank) {
        PlayerStats stats = playerDataManager.getStats(uuid);
        stats.setRank(rank);
        updatePlayerDisplay(uuid);
        
        // Update permission level immediately
        Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
        if (player != null) {
            int level = 0;
            if (rank.isAtLeastAdmin()) level = 4;
            else if (rank.isAtLeastModerator()) level = 2;
            
            player.setPermissionLevel(level);
            player.refreshCommands();
        }
    }

    public Component getFormattedRankPrefix(Rank rank) {
        return rank.getPrefixComponent();
    }

    public void updatePlayerDisplay(UUID uuid) {
        Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
        if (player == null)
            return;

        nameTagManager.updateNameTag(player);
        scoreboardManager.update(player);
    }

    public PlayerDataManager getPlayerDataManager() {
        return playerDataManager;
    }
}
