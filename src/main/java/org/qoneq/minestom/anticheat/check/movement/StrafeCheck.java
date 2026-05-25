package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class StrafeCheck extends Check {
    
    public StrafeCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.STRAFE, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkStrafeSpeed(data);
        } else if (subType.equals("B")) {
            checkStrafeEfficiency(data);
        }
    }
    
    private void checkStrafeSpeed(PlayerData data) {
        // 스트레프 속도 체크
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        double deltaX = current.getPosition().x() - last.getPosition().x();
        double deltaZ = current.getPosition().z() - last.getPosition().z();
        double horizontalSpeed = Math.sqrt(deltaX * deltaX + deltaZ * deltaZ);
        
        // 시선 방향과 이동 방향이 다른데 속도가 높음
        if (data.getRotationHistory().size() >= 2) {
            double expectedSpeed = 0.1; // 기본값
            
            if (horizontalSpeed > expectedSpeed * 1.5) {
                flag(data, 0.5, "Strafe speed: " + horizontalSpeed);
            }
        }
    }
    
    private void checkStrafeEfficiency(PlayerData data) {
        // 스트레프 효율 체크 (이동 방향과 시선 방향 각도 계산)
        if (data.getLocationHistory().size() < 2) return;
        
        var history = new java.util.ArrayList<>(data.getLocationHistory());
        var last = history.get(history.size() - 1);
        var prev = history.get(history.size() - 2);
        
        double dx = last.getPosition().x() - prev.getPosition().x();
        double dz = last.getPosition().z() - prev.getPosition().z();
        double horizontalSpeed = Math.sqrt(dx * dx + dz * dz);
        
        if (horizontalSpeed < 0.15) return; // 속도가 낮을 때는 체크 제외
        
        float moveYaw = (float) Math.toDegrees(Math.atan2(-dx, dz));
        float lookYaw = last.getPosition().yaw();
        
        float diff = org.qoneq.minestom.anticheat.util.MathUtil.getAngleDifference(moveYaw, lookYaw);
        
        // 스트레핑(옆으로 걷기)은 보통 90도 근처
        // 만약 90도 근처인데 속도가 스프린트 속도에 가깝다면 문제 (보통 옆으로 걸을 땐 느려짐)
        if (diff > 80.0f && diff < 100.0f) {
            if (data.getPlayer().isSprinting()) {
                flag(data, 0.4, "High speed strafe (Sprinting at 90 degrees)");
            }
        }
    }
}
