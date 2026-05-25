package org.qoneq.minestom.manager;

import net.minestom.server.entity.Player;
import org.qoneq.minestom.model.PlayerStats;

public class EconomyManager {
    private final PlayerDataManager playerDataManager;
    private final ScoreboardManager scoreboardManager;

    public EconomyManager(PlayerDataManager playerDataManager, ScoreboardManager scoreboardManager) {
        this.playerDataManager = playerDataManager;
        this.scoreboardManager = scoreboardManager;
    }

    private void updateDisplay(Player player) {
        if (scoreboardManager != null) {
            scoreboardManager.updateScoreboard(player);
        }
    }

    public void addCoins(Player player, int amount) {
        if (amount < 0)
            return;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.addCoins(amount);
        updateDisplay(player);
    }

    public void setCoins(Player player, int amount) {
        if (amount < 0)
            amount = 0;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.setCoins(amount);
        updateDisplay(player);
    }

    public void removeCoins(Player player, int amount) {
        if (amount < 0)
            return;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.removeCoins(amount);
        updateDisplay(player);
    }

    public void addTokens(Player player, int amount) {
        if (amount < 0)
            return;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.addTokens(amount);
        updateDisplay(player);
    }

    public void setTokens(Player player, int amount) {
        if (amount < 0)
            amount = 0;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.setTokens(amount);
        updateDisplay(player);
    }

    public void removeTokens(Player player, int amount) {
        if (amount < 0)
            return;
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.removeTokens(amount);
        updateDisplay(player);
    }

    public int getCoins(Player player) {
        return playerDataManager.getStats(player.getUuid()).getCoins();
    }

    public boolean hasEnoughCoins(Player player, int amount) {
        return getCoins(player) >= amount;
    }

    public int getTokens(Player player) {
        return playerDataManager.getStats(player.getUuid()).getTokens();
    }

    public boolean hasEnoughTokens(Player player, int amount) {
        return getTokens(player) >= amount;
    }
}
