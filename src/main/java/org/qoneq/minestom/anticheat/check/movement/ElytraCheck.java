package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

/**
 * 엘리트라 비행 핵 탐지 체크
 * ElytraFly, InfiniteFly 등 탐지
 */
public class ElytraCheck extends Check {
    
    // 바닐라 엘리트라 한계
    private static final double MAX_ELYTRA_SPEED = 40.0;  // m/s (불꽃 로켓 사용 시)
    private static final double MAX_NORMAL_ELYTRA_SPEED = 20.0;  // 불꽃 없이
    private static final double MAX_PITCH = 90.0;
    private static final double MIN_PITCH = -90.0;
    
    // 비행 시간 한계 (불꽃 없이)
    private static final long MAX_GLIDE_TIME_MS = 30000;  // 30초
    
    public ElytraCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.ELYTRA, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (!data.isElytraGliding()) return;
        
        if (subType.equals("A")) {
            checkSpeedLimit(data);
        } else if (subType.equals("B")) {
            checkPitchLimit(data);
        } else if (subType.equals("C")) {
            checkInfiniteFlight(data);
        }
    }
    
    /**
     * 속도 한계 체크 (ElytraFly 핵)
     */
    private void checkSpeedLimit(PlayerData data) {
        double speed = data.getLastHorizontalSpeed();
        double verticalSpeed = Math.abs(data.getLastVerticalSpeed());
        double totalSpeed = Math.sqrt(speed * speed + verticalSpeed * verticalSpeed);
        
        // 불꽃 로켓 사용 여부 확인 (근 3초 내 속도 급증)
        boolean recentBoost = hasRecentSpeedBoost(data);
        
        double maxSpeed = recentBoost ? MAX_ELYTRA_SPEED : MAX_NORMAL_ELYTRA_SPEED;
        
        if (totalSpeed > maxSpeed) {
            flag(data, 1.0, String.format("Elytra speed: %.2f > %.2f", totalSpeed, maxSpeed));
        }
    }
    
    /**
     * 비행 각도 체크 (비정상적인 pitch)
     */
    private void checkPitchLimit(PlayerData data) {
        double pitch = data.getLastRotation() != null ? data.getLastRotation().pitch() : 0;
        
        // 비정상적인 각도 (바닐라에서는 pitch가 -90~90 범위)
        if (pitch > MAX_PITCH || pitch < MIN_PITCH) {
            flag(data, 0.8, "Invalid pitch: " + pitch);
        }
        
        // 너무 급격한 pitch 변화 (aim assist)
        Double lastPitch = (Double) data.getCheckData("lastElytraPitch");
        if (lastPitch != null) {
            double pitchDelta = Math.abs(pitch - lastPitch);
            if (pitchDelta > 30) {
                flag(data, 0.3, "Pitch snap: " + pitchDelta);
            }
        }
        data.setCheckData("lastElytraPitch", pitch);
    }
    
    /**
     * 무한 비행 체크 (불꽃 없이 너무 오래 비행)
     */
    private void checkInfiniteFlight(PlayerData data) {
        Long glideStartTime = (Long) data.getCheckData("elytraGlideStart");
        
        if (glideStartTime == null) {
            data.setCheckData("elytraGlideStart", System.currentTimeMillis());
            return;
        }
        
        long glideTime = System.currentTimeMillis() - glideStartTime;
        
        // 불꽃 로켓 사용 시 리셋
        if (hasRecentSpeedBoost(data)) {
            data.setCheckData("elytraGlideStart", System.currentTimeMillis());
            return;
        }
        
        // 너무 오래 비행
        if (glideTime > MAX_GLIDE_TIME_MS) {
            flag(data, 0.5, "Long glide: " + (glideTime / 1000) + "s");
        }
    }
    
    /**
     * 최근 속도 부스트 확인 (불꽃 로켓 사용 감지)
     */
    private boolean hasRecentSpeedBoost(PlayerData data) {
        // 과거 3초 내 속도 급증이 있었는지
        String key = "lastElytraBoost";
        Long lastBoost = (Long) data.getCheckData(key);
        if (lastBoost == null) return false;
        return System.currentTimeMillis() - lastBoost < 3000;
    }
}
