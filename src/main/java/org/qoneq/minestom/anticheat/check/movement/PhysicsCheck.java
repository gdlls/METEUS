package org.qoneq.minestom.anticheat.check.movement;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.prediction.PredictionEngine;

public class PhysicsCheck extends Check {
    
    public PhysicsCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.PHYSICS, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkPhysicsPrediction(data);
        }
    }
    
    private void checkPhysicsPrediction(PlayerData data) {
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        if (System.currentTimeMillis() - data.getLastTeleportTime() < 1000) return; // 텔레포트 직후 무시
        if (data.getPlayer().getInstance() == null) return; // 월드 로딩 중 무시

        Player player = data.getPlayer();
        Pos lastPos = last.getPosition();
        Pos currentPos = current.getPosition();
        
        // 이전 위치에서의 속도 추정 (더 정확한 데이터가 있다면 PlayerData에서 가져옴)
        double velX = currentPos.x() - lastPos.x();
        double velY = currentPos.y() - lastPos.y();
        double velZ = currentPos.z() - lastPos.z();
        
        // PredictionEngine을 사용하여 이전 위치에서 현재 위치로의 물리 이동 시뮬레이션
        PredictionEngine.PredictionResult result = PredictionEngine.predict(
                player, lastPos, velX, velY, velZ, currentPos);
        
        int ping = player.getLatency();
        // 물리 엔진 기반이므로 불필요한 배수(2.0) 여유를 제거하여 극강의 정확도 보장
        double maxAllowedOffset = PredictionEngine.getMaxAllowedOffset(ping);
        
        if (result.totalOffset > maxAllowedOffset) {
            flag(data, Math.min(result.totalOffset / maxAllowedOffset, 5.0), 
                "Exact Physics deviation: offset=" + String.format("%.4f", result.totalOffset) + 
                ", max=" + String.format("%.4f", maxAllowedOffset));
            
            // Setback 플래그 설정 (SetbackHandler가 처리하도록)
            data.setCheckData("needsSetback", true);
            data.setCheckData("setbackReason", "Exact Physics deviation offset: " + String.format("%.4f", result.totalOffset));
        } else {
            // 유효한 이동이면 플래그 해제
            data.setCheckData("needsSetback", false);
        }
    }
}
