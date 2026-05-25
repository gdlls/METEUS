package org.qoneq.minestom.anticheat.prediction;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.PlayerData;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Grim 스타일 위치 되돌리기(Setback) 핸들러
 * 예측 오차가 클 때 안전한 위치로 텔레포트
 */
public class SetbackHandler {
    
    // 플레이어 UUID → 안전한 위치 (히스토리의 유효한 위치)
    private final Map<UUID, Pos> safePositions = new ConcurrentHashMap<>();
    
    // 마지막 setback 시간 (쿨다운용)
    private final Map<UUID, Long> lastSetbackTimes = new ConcurrentHashMap<>();
    
    // Setback 쿨다운 (밀리초)
    private static final long SETBACK_COOLDOWN_MS = 500;
    
    /**
     * 플레이어의 현재 위치를 안전한 위치로 기록
     */
    public void recordSafePosition(Player player, PlayerData data) {
        UUID uuid = player.getUuid();
        
        // 유효한 위치만 기록 (지면에 있고, 큰 속도가 아닐 때)
        if (player.isOnGround() && isValidSpeed(data)) {
            Pos current = player.getPosition();
            safePositions.put(uuid, current);
        }
    }
    
    /**
     * Setback이 필요한지 확인 및 실행
     */
    public boolean checkAndExecuteSetback(Player player, PlayerData data) {
        UUID uuid = player.getUuid();
        
        // setback 플래그 확인
        Boolean needsSetback = (Boolean) data.getCheckData("needsSetback");
        if (needsSetback == null || !needsSetback) {
            return false;
        }
        
        // 쿨다운 확인
        Long lastSetback = lastSetbackTimes.get(uuid);
        if (lastSetback != null) {
            if (System.currentTimeMillis() - lastSetback < SETBACK_COOLDOWN_MS) {
                // 쿨다운 중 - 플래그는 제거하되 setback은 수행하지 않음
                data.setCheckData("needsSetback", false);
                return false;
            }
        }
        
        // 안전한 위치 가져오기
        Pos safePos = safePositions.get(uuid);
        if (safePos == null) {
            // 안전한 위치가 없으면 현재 위치에서 지면으로
            safePos = findGroundPosition(player);
        }
        
        // Setback 실행
        executeSetback(player, data, safePos);
        return true;
    }
    
    /**
     * Setback 강제 실행
     */
    public void executeSetback(Player player, PlayerData data, Pos targetPosition) {
        UUID uuid = player.getUuid();
        
        // 위치 텔레포트
        player.teleport(targetPosition);
        
        // 속도 초기화
        data.setVelocity(0, 0, 0);
        
        // 플래그 제거
        data.setCheckData("needsSetback", false);
        
        // 시간 기록
        lastSetbackTimes.put(uuid, System.currentTimeMillis());
        
        // 디버그 메시지
        String reason = (String) data.getCheckData("setbackReason");
        System.out.println("[RNCP] Setback executed for " + player.getUsername() + 
            (reason != null ? " - " + reason : ""));
    }
    
    /**
     * 플레이어 데이터 정리
     */
    public void cleanup(UUID uuid) {
        safePositions.remove(uuid);
        lastSetbackTimes.remove(uuid);
    }
    
    /**
     * 속도가 유효한지 확인 (너무 빠르지 않은지)
     */
    private boolean isValidSpeed(PlayerData data) {
        double speed = data.getLastHorizontalSpeed();
        return speed < 0.8; // 기본 달리기 속도보다 크게 허용
    }
    
    /**
     * 지면 위치 찾기 (fallback)
     */
    private Pos findGroundPosition(Player player) {
        Pos current = player.getPosition();
        // 현재 위치의 지면으로
        return new Pos(current.x(), Math.floor(current.y()), current.z(), current.yaw(), current.pitch());
    }
}
