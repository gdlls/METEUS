package org.qoneq.minestom.anticheat.compensated;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.network.packet.client.common.ClientKeepAlivePacket;
import net.minestom.server.network.packet.server.common.KeepAlivePacket;
import org.qoneq.minestom.anticheat.PlayerData;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 플레이어 핑을 추적하고 지연 보상을 계산하는 핸들러
 * Grim의 Latency 시스템을 참조하여 구현
 */
public class LatencyHandler {
    
    // 플레이어 UUID -> PlayerData 매핑 (RNCPManager로부터 주입)
    private Map<UUID, PlayerData> playerDataMap;
    
    // 지연 정보 저장을 위한 필드들
    private final Map<UUID, Map<Long, Long>> keepAliveSentTimes = new ConcurrentHashMap<>();
    private final Map<UUID, Integer> estimatedPings = new ConcurrentHashMap<>();
    private final Map<UUID, Integer> tickDelays = new ConcurrentHashMap<>();
    
    // 상수 정의
    private static final int MS_PER_TICK = 50;
    private static final int DEFAULT_TICK_DELAY = 1;
    private static final int MAX_KEEPALIVE_HISTORY = 100;
    
    public LatencyHandler() {
        // KeepAlive 발송 스케줄러 등록
        MinecraftServer.getSchedulerManager().buildTask(this::sendKeepAlives)
                .repeat(java.time.Duration.ofSeconds(1))
                .schedule();
    }
    
    /**
     * RNCPManager로부터 PlayerData 맵 주입
     */
    public void setPlayerDataMap(Map<UUID, PlayerData> map) {
        this.playerDataMap = map;
    }
    
    /**
     * 모든 플레이어에게 KeepAlive 패킷 발송
     */
    private void sendKeepAlives() {
        long now = System.currentTimeMillis();
        long id = now; // KeepAlive ID로 현재 시간 사용
        
        KeepAlivePacket packet = new KeepAlivePacket(id);
        
        for (Player player : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            UUID uuid = player.getUuid();
            
            // 발송 시간 기록
            keepAliveSentTimes.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>())
                    .put(id, now);
            
            // 오래된 기록 정리
            cleanupOldKeepAlives(uuid);
            
            player.sendPacket(packet);
        }
    }
    
    /**
     * KeepAlive 응답 처리
     */
    public void handleKeepAliveResponse(Player player, ClientKeepAlivePacket packet) {
        UUID uuid = player.getUuid();
        long id = packet.id();
        long now = System.currentTimeMillis();
        
        Map<Long, Long> sentTimes = keepAliveSentTimes.get(uuid);
        if (sentTimes == null) return;
        
        Long sentTime = sentTimes.remove(id);
        if (sentTime == null) return;
        
        // 왕복 시간 = 현재 - 발송 시간
        long roundTripTime = now - sentTime;
        
        // 핑 = 왕복 시간 / 2
        int ping = (int) (roundTripTime / 2);
        
        // 이전 핑과 부드럽게 보간 (EMA)
        Integer oldPing = estimatedPings.get(uuid);
        if (oldPing != null) {
            ping = (int) (oldPing * 0.7 + ping * 0.3);
        }
        
        estimatedPings.put(uuid, ping);
        
        // 틱 지연 계산 (핑 / 50ms)
        int tickDelay = (int) Math.ceil((double) ping / MS_PER_TICK);
        tickDelays.put(uuid, Math.max(DEFAULT_TICK_DELAY, tickDelay));
        
        // PlayerData 업데이트
        PlayerData data = getPlayerData(uuid);
        if (data != null) {
            data.setEstimatedPing(ping);
            data.setTickDelay(tickDelay);
        }
    }
    
    /**
     * 플레이어의 추정 핑 반환
     */
    public int getPing(UUID uuid) {
        return estimatedPings.getOrDefault(uuid, 50); // 기본 50ms
    }
    
    /**
     * 플레이어의 추정 핑 반환
     */
    public int getPing(Player player) {
        return getPing(player.getUuid());
    }
    
    /**
     * 클라이언트가 몇 틱 뒤져있는지 반환
     */
    public int getClientTickDelay(UUID uuid) {
        return tickDelays.getOrDefault(uuid, DEFAULT_TICK_DELAY);
    }
    
    /**
     * 클라이언트가 몇 틱 뒤져있는지 반환
     */
    public int getClientTickDelay(Player player) {
        return getClientTickDelay(player.getUuid());
    }
    
    /**
     * 특정 시점(틱 기준)의 클라이언트 시각 계산
     * 예: 현재 틱이 100이고 지연이 3이면, 클라이언트는 97틱을 보고 있음
     */
    public long getClientViewTick(UUID uuid, long serverTick) {
        return serverTick - getClientTickDelay(uuid);
    }
    
    /**
     * 핑 보정된 시간 계산
     * 이벤트 발생 시간에서 핑만큼 뺀 시간 = 클라이언트가 행동한 시간
     */
    public long getCompensatedTime(UUID uuid, long eventTime) {
        return eventTime - getPing(uuid);
    }
    
    /**
     * 플레이어 접속 종료 시 정리
     */
    public void cleanup(UUID uuid) {
        keepAliveSentTimes.remove(uuid);
        estimatedPings.remove(uuid);
        tickDelays.remove(uuid);
    }
    
    /**
     * 오래된 KeepAlive 기록 정리
     */
    private void cleanupOldKeepAlives(UUID uuid) {
        Map<Long, Long> sentTimes = keepAliveSentTimes.get(uuid);
        if (sentTimes == null) return;
        
        if (sentTimes.size() > MAX_KEEPALIVE_HISTORY) {
            // 가장 오래된 것들 제거
            long cutoff = System.currentTimeMillis() - 10000; // 10초 이상 된 것
            sentTimes.entrySet().removeIf(entry -> entry.getValue() < cutoff);
        }
    }
    
    /**
     * PlayerData 조회 (RNCPManager로부터 주입받은 맵 사용)
     */
    private PlayerData getPlayerData(UUID uuid) {
        if (playerDataMap == null) return null;
        return playerDataMap.get(uuid);
    }
}
