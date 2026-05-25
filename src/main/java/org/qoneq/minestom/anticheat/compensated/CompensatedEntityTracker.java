package org.qoneq.minestom.anticheat.compensated;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.util.MathUtil;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Grim 스타일 엔티티 위치 지연보상 추적기
 * 클라이언트가 본 위치 기준으로 거리 계산
 */
public class CompensatedEntityTracker {
    
    private final Map<UUID, Deque<EntityPositionSnapshot>> entityHistories = new ConcurrentHashMap<>();
    private long currentServerTick = 0;
    private static final int MAX_HISTORY_TICKS = 30;
    private LatencyHandler latencyHandler;
    
    public CompensatedEntityTracker() {
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            currentServerTick++;
            cleanupOldHistory();
        }).repeat(java.time.Duration.ofMillis(50)).schedule();
    }
    
    public void setLatencyHandler(LatencyHandler latencyHandler) {
        this.latencyHandler = latencyHandler;
    }
    
    public void recordPosition(Entity entity, Pos position) {
        UUID uuid = entity.getUuid();
        Deque<EntityPositionSnapshot> history = entityHistories.computeIfAbsent(
            uuid, k -> new ArrayDeque<>(MAX_HISTORY_TICKS)
        );
        
        history.addLast(new EntityPositionSnapshot(position, currentServerTick, System.currentTimeMillis()));
        while (history.size() > MAX_HISTORY_TICKS) {
            history.removeFirst();
        }
    }
    
    public Pos getCompensatedPosition(Player viewer, Entity target, Long serverTick) {
        if (latencyHandler == null) return target.getPosition();
        
        Deque<EntityPositionSnapshot> history = entityHistories.get(target.getUuid());
        if (history == null || history.isEmpty()) return target.getPosition();
        
        long baseTick = serverTick != null ? serverTick : currentServerTick;
        int delay = latencyHandler.getClientTickDelay(viewer);
        long clientViewTick = Math.max(0, baseTick - delay);
        
        EntityPositionSnapshot closest = null;
        long closestTickDiff = Long.MAX_VALUE;
        
        for (EntityPositionSnapshot snapshot : history) {
            long diff = Math.abs(snapshot.serverTick - clientViewTick);
            if (diff < closestTickDiff) {
                closestTickDiff = diff;
                closest = snapshot;
            }
        }
        
        return closest != null ? closest.position : target.getPosition();
    }
    
    public double getCompensatedDistance(Player viewer, Entity target) {
        Pos viewerPos = viewer.getPosition();
        Pos targetPos = getCompensatedPosition(viewer, target, null);
        double viewerEyeY = viewerPos.y() + viewer.getEyeHeight();
        double targetEyeY = targetPos.y() + (target instanceof Player ? 1.62 : 1.0);
        double dx = viewerPos.x() - targetPos.x();
        double dy = viewerEyeY - targetEyeY;
        double dz = viewerPos.z() - targetPos.z();
        return Math.sqrt(dx * dx + dy * dy + dz * dz);
    }
    
    public double getCompensatedHorizontalDistance(Player viewer, Entity target) {
        Pos viewerPos = viewer.getPosition();
        Pos targetPos = getCompensatedPosition(viewer, target, null);
        return MathUtil.getHorizontalDistance(viewerPos.x() - targetPos.x(), viewerPos.z() - targetPos.z());
    }
    
    public void removeEntity(UUID uuid) {
        entityHistories.remove(uuid);
    }
    
    private void cleanupOldHistory() {
        long cutoffTick = currentServerTick - MAX_HISTORY_TICKS;
        for (Deque<EntityPositionSnapshot> history : entityHistories.values()) {
            history.removeIf(s -> s.serverTick < cutoffTick);
        }
    }
    
    private static class EntityPositionSnapshot {
        final Pos position;
        final long serverTick;
        final long timestamp;
        
        EntityPositionSnapshot(Pos position, long serverTick, long timestamp) {
            this.position = position;
            this.serverTick = serverTick;
            this.timestamp = timestamp;
        }
    }
}
