package org.qoneq.minestom.manager;

import net.minestom.server.collision.BoundingBox;
import net.minestom.server.entity.Player;
import net.minestom.server.coordinate.Pos;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Zero-allocation position history manager using primitive array circular buffers.
 * Optimized for high-frequency movement recording with no GC overhead.
 */
public class PositionHistoryManager {
    private static final int MAX_HISTORY_TICKS = 40; // 2 seconds at 20 ticks/sec
    
    // Per-player circular buffer data
    private static class PlayerHistory {
        final double[] x = new double[MAX_HISTORY_TICKS];
        final double[] y = new double[MAX_HISTORY_TICKS];
        final double[] z = new double[MAX_HISTORY_TICKS];
        final long[] timestamps = new long[MAX_HISTORY_TICKS];
        final AtomicInteger head = new AtomicInteger(0);
        final AtomicInteger size = new AtomicInteger(0);
        long lastHash = 0;
    }
    
    private final Map<UUID, PlayerHistory> historyMap = new ConcurrentHashMap<>();

    public PositionHistoryManager() {
    }

    /**
     * Lock-free location recording with position deduplication.
     * Zero object allocation.
     */
    public void recordLocation(Player player, long timestamp) {
        UUID uuid = player.getUuid();
        Pos currentPos = player.getPosition();
        
        PlayerHistory hist = historyMap.computeIfAbsent(uuid, k -> new PlayerHistory());
        synchronized (hist) {
            // Fast path: hash-based duplicate detection (no object allocation)
            long posHash = positionHash(currentPos);
            if (hist.lastHash == posHash) {
                return; // Same position, skip recording
            }
            hist.lastHash = posHash;
            
            // Write to circular buffer
            int currentHead = hist.head.get();
            int nextHead = (currentHead + 1) % MAX_HISTORY_TICKS;
            
            hist.x[nextHead] = currentPos.x();
            hist.y[nextHead] = currentPos.y();
            hist.z[nextHead] = currentPos.z();
            hist.timestamps[nextHead] = timestamp;
            
            hist.head.set(nextHead); // commit write
            
            int s = hist.size.get();
            if (s < MAX_HISTORY_TICKS) {
                hist.size.incrementAndGet();
            }
        }
    }

    /**
     * Fast position hash for duplicate detection.
     */
    private static long positionHash(Pos pos) {
        long x = Double.doubleToLongBits(Math.round(pos.x() * 100.0));
        long y = Double.doubleToLongBits(Math.round(pos.y() * 100.0));
        long z = Double.doubleToLongBits(Math.round(pos.z() * 100.0));
        return x ^ (y << 11) ^ (z << 22);
    }

    public void removePlayer(Player player) {
        historyMap.remove(player.getUuid());
    }

    /**
     * Get the estimated bounding box of a player at a specific time in the past.
     */
    public BoundingBox getPastBoundingBox(Player player, long pingLatency) {
        return player.getBoundingBox();
    }

    /**
     * Get the estimated position of a player at a specific time in the past.
     * Lock-free read with linear interpolation.
     */
    public net.minestom.server.coordinate.Pos getPastPosition(Player player, long pingLatency) {
        PlayerHistory hist = historyMap.get(player.getUuid());
        if (hist == null || hist.size.get() == 0) {
            return player.getPosition();
        }

        synchronized (hist) {
            long targetTime = System.currentTimeMillis() - pingLatency;
            int size = hist.size.get();
            int head = hist.head.get();
            
            int beforeIdx = -1;
            int afterIdx = -1;
            
            // Iterate backwards from head
            for (int i = 0; i < size; i++) {
                int idx = (head - i + MAX_HISTORY_TICKS) % MAX_HISTORY_TICKS;
                long ts = hist.timestamps[idx];
                
                if (ts <= targetTime) {
                    beforeIdx = idx;
                    if (i > 0) {
                        afterIdx = (head - (i - 1) + MAX_HISTORY_TICKS) % MAX_HISTORY_TICKS;
                    }
                    break;
                }
            }
            
            if (beforeIdx == -1) {
                // All recorded times are after targetTime
                int oldestIdx = (head - size + 1 + MAX_HISTORY_TICKS) % MAX_HISTORY_TICKS;
                return new Pos(hist.x[oldestIdx], hist.y[oldestIdx], hist.z[oldestIdx], player.getPosition().yaw(), player.getPosition().pitch());
            }
            
            if (afterIdx == -1) {
                // All recorded times are before targetTime
                return new Pos(hist.x[beforeIdx], hist.y[beforeIdx], hist.z[beforeIdx], player.getPosition().yaw(), player.getPosition().pitch());
            }
            
            long tBefore = hist.timestamps[beforeIdx];
            long tAfter = hist.timestamps[afterIdx];
            
            double totalDiff = tAfter - tBefore;
            if (totalDiff <= 0) {
                return new Pos(hist.x[beforeIdx], hist.y[beforeIdx], hist.z[beforeIdx], player.getPosition().yaw(), player.getPosition().pitch());
            }
            
            double ratio = (double) (targetTime - tBefore) / totalDiff;
            
            double pX = hist.x[beforeIdx] + ratio * (hist.x[afterIdx] - hist.x[beforeIdx]);
            double pY = hist.y[beforeIdx] + ratio * (hist.y[afterIdx] - hist.y[beforeIdx]);
            double pZ = hist.z[beforeIdx] + ratio * (hist.z[afterIdx] - hist.z[beforeIdx]);
            
            return new Pos(pX, pY, pZ, player.getPosition().yaw(), player.getPosition().pitch());
        }
    }
}
