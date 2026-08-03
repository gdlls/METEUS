package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import java.time.temporal.ChronoUnit;

public class PlayTimeManager {
    private final PlayerDataManager playerDataManager;
    private final Map<UUID, Long> loginTimes = new ConcurrentHashMap<>();
    private long lastMonthlyReset = System.currentTimeMillis();

    private final net.minestom.server.timer.Task updateTask;

    public PlayTimeManager(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;

        // Update every minute
        this.updateTask = MinecraftServer.getSchedulerManager().buildTask(this::updateAll)
                .repeat(1, ChronoUnit.MINUTES)
                .schedule();
    }

    public void shutdown() {
        if (updateTask != null && updateTask.isAlive()) {
            updateTask.cancel();
        }
    }

    public void onLogin(Player player) {
        loginTimes.put(player.getUuid(), System.currentTimeMillis());
    }

    public void onDisconnect(Player player) {
        updatePlayer(player);
        loginTimes.remove(player.getUuid());
    }

    private void updateAll() {
        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(this::updatePlayer);
        checkMonthlyReset();
    }

    private void updatePlayer(Player player) {
        Long loginTime = loginTimes.get(player.getUuid());
        if (loginTime == null)
            return;

        long now = System.currentTimeMillis();
        long duration = now - loginTime;

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.addPlayTime(duration);

        // Reset login time to current to avoid double counting
        loginTimes.put(player.getUuid(), now);
    }

    private void checkMonthlyReset() {
        long now = System.currentTimeMillis();
        if (now - lastMonthlyReset > TimeUnit.DAYS.toMillis(30)) {
            // In a real scenario, this would reset on the 1st of each month
            // For now, 30 days interval as in the old plugin
            lastMonthlyReset = now;
            // Resetting for all (cached) players
            // For offline players, we'd need a DB query, but usually monthly playtime
            // is for active competition
        }
    }
}
