package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class BoatFlyCheck extends Check {
    
    public BoatFlyCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.BOAT_FLY, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkBoatFlight(data);
        } else if (subType.equals("B")) {
            checkBoatSpeed(data);
        }
    }
    
    // 보트 최대 속도 (바닐라)
    private static final double MAX_BOAT_SPEED = 8.0;
    private static final double MAX_BOAT_SPEED_ICE = 40.0;  // 얼음 위
    
    private void checkBoatFlight(PlayerData data) {
        // 보트 플라이트 체크 (보트 타고 공중으로 날아감)
        if (data.getVehicle() == null) return;
        
        // 엔티티가 보트인지 확인
        String entityType = data.getVehicle().getEntityType().name();
        if (!entityType.contains("BOAT") && !entityType.contains("CHEST_BOAT")) return;
        
        // 공중 체크 (보트가 지면에 없음)
        double verticalSpeed = data.getLastVerticalSpeed();
        if (verticalSpeed > 0.5 && !data.isOnGround()) {
            flag(data, 1.0, "Boat flying: " + verticalSpeed);
        }
    }
    
    private void checkBoatSpeed(PlayerData data) {
        // 보트 속도 체크
        if (data.getVehicle() == null) return;
        
        String entityType = data.getVehicle().getEntityType().name();
        if (!entityType.contains("BOAT") && !entityType.contains("CHEST_BOAT")) return;
        
        double speed = data.getLastHorizontalSpeed();
        double maxSpeed = data.isOnGround() ? MAX_BOAT_SPEED : MAX_BOAT_SPEED_ICE;
        
        // 보트 속도 제한 초과
        if (speed > maxSpeed) {
            flag(data, 0.8, String.format("Boat speed: %.2f > %.2f", speed, maxSpeed));
        }
    }
}
