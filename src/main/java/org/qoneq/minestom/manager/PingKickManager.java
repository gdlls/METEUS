package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.listener.CombatListener;

import java.time.Duration;

public class PingKickManager {
    private final CombatListener combatListener;
    private final OpManager opManager;

    public PingKickManager(CombatListener combatListener, OpManager opManager) {
        this.combatListener = combatListener;
        this.opManager = opManager;
        startTask();
    }

    private void startTask() {
        MinecraftServer.getSchedulerManager().buildTask(this::checkPings)
                .repeat(Duration.ofSeconds(5))
                .schedule();
    }

    private final java.util.Queue<Double> pingHistory = new java.util.concurrent.ConcurrentLinkedQueue<>();
    private static final int HISTORY_SIZE = 5; // 5 seconds (task repeats every 5s)

    private void checkPings() {
        var onlinePlayers = MinecraftServer.getConnectionManager().getOnlinePlayers();
        if (onlinePlayers.isEmpty())
            return;

        double currentTotal = 0;
        for (Player p : onlinePlayers)
            currentTotal += p.getLatency();
        double currentAvg = currentTotal / onlinePlayers.size();
        
        pingHistory.add(currentAvg);
        if (pingHistory.size() > HISTORY_SIZE) {
            pingHistory.poll();
        }

        double historyTotal = 0;
        for (double p : pingHistory) historyTotal += p;
        double avgPing = historyTotal / pingHistory.size();
        
        // 100ms 차이 날 때만 작동하도록 변경
        int limit = (int) (avgPing + 100);

        for (Player player : onlinePlayers) {
            if (opManager.isOp(player))
                continue; // OP는 면제

            if (player.getLatency() > limit) {
                if (combatListener.isInCombat(player)) {
                    // 전투 중이면 즉시 패배 처리 (낙사 위장 등 방지)
                    combatListener.forceLoss(player);
                } else {
                    player.kick(Component.text("[Ping] 핑이 너무 높습니다.\n", NamedTextColor.RED)
                            .append(Component.text(
                                    "당신: " + player.getLatency() + "ms / 서버 평균(10s): " + (int) avgPing + "ms\n",
                                    NamedTextColor.GRAY))
                            .append(Component.text("(허용 범위: " + limit + "ms 이하)", NamedTextColor.GRAY)));
                }
            }
        }
    }
}
