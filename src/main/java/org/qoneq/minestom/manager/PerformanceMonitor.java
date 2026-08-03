package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.ServerFlag;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.server.ServerTickMonitorEvent;

import java.time.Duration;

/**
 * Read-only capacity gauge. It observes the engine's per-tick timing and periodically logs the
 * real headroom metric — milliseconds-per-tick (MSPT) — next to the online player count.
 *
 * <p>Why MSPT and not just TPS: TPS only tells you whether the server is already overloaded
 * (it pins at the target until ticks exceed the budget). MSPT tells you <em>how much of each
 * tick's budget is actually being spent</em>, which is what predicts how many more players the
 * server can absorb. {@code 120 players @ 6ms/tick} means ~8x the budget is still free;
 * {@code 120 players @ 44ms/tick} means you are about to run out. This is the instrument that
 * turns "can we hold more players?" into a measured answer instead of a guess.
 *
 * <p>Purely observational: it only reads timings the engine already computes and never touches
 * gameplay, so it has no effect on play feel.
 */
public final class PerformanceMonitor {

    /** Per-tick budget in ms at the configured tick rate (50ms at the default 20 TPS). */
    private static final double TICK_BUDGET_MS = 1000.0 / ServerFlag.SERVER_TICKS_PER_SECOND;

    // Accumulated on the tick thread (both the monitor event and the report task run there);
    // guarded anyway so a future off-thread monitor can't corrupt the window.
    private static final Object lock = new Object();
    private static double sumMspt;
    private static double maxMspt;
    private static long sampleCount;
    private static String lastReport = "데이터 수집 중입니다...";

    /** Subscribes to the tick monitor and starts the periodic report. */
    public static void start(GlobalEventHandler handler, long reportEverySeconds) {
        handler.addListener(ServerTickMonitorEvent.class, event -> {
            double mspt = event.getTickMonitor().getTickTime();
            synchronized (lock) {
                sumMspt += mspt;
                if (mspt > maxMspt) maxMspt = mspt;
                sampleCount++;
            }
        });

        MinecraftServer.getSchedulerManager().buildTask(PerformanceMonitor::report)
                .delay(Duration.ofSeconds(reportEverySeconds))
                .repeat(Duration.ofSeconds(reportEverySeconds))
                .schedule();
    }

    private static void report() {
        double avg, max;
        long count;
        synchronized (lock) {
            if (sampleCount == 0) return;
            avg = sumMspt / sampleCount;
            max = maxMspt;
            count = sampleCount;
            sumMspt = 0;
            maxMspt = 0;
            sampleCount = 0;
        }
        int players = MinecraftServer.getConnectionManager().getOnlinePlayers().size();
        double usedPct = 100.0 * Math.min(avg, TICK_BUDGET_MS) / TICK_BUDGET_MS;
        double headroomPct = 100.0 - usedPct;
        lastReport = String.format(
                "[PERF] players=%d  avg=%.2fms  max=%.2fms  budget=%.0fms  used=%.0f%%  headroom=%.0f%%  (n=%d)",
                players, avg, max, TICK_BUDGET_MS, usedPct, headroomPct, count);
    }
    
    public static String getCurrentStats() {
        double avg, max;
        long count;
        synchronized (lock) {
            if (sampleCount == 0) return lastReport;
            avg = sumMspt / sampleCount;
            max = maxMspt;
            count = sampleCount;
        }
        int players = MinecraftServer.getConnectionManager().getOnlinePlayers().size();
        double usedPct = 100.0 * Math.min(avg, TICK_BUDGET_MS) / TICK_BUDGET_MS;
        double headroomPct = 100.0 - usedPct;
        return String.format(
                "[PERF] players=%d  avg=%.2fms  max=%.2fms  budget=%.0fms  used=%.0f%%  headroom=%.0f%%  (n=%d) (현재 진행중)",
                players, avg, max, TICK_BUDGET_MS, usedPct, headroomPct, count);
    }
}
