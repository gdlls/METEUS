package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class FastClimbCheck extends Check {
    
    public FastClimbCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.FAST_CLIMB, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        // 빠른 등반 체크 (사다리/덩굴 등반 속도 확인)
        if (!data.isOnClimbable()) return;
        
        double verticalSpeed = data.getLastVerticalSpeed();
        if (verticalSpeed <= 0) return; // 위로 이동 중이 아님
        
        // 사다리/덩굴의 최대 등반 속도는 약 0.1176 m/tick
        double maxClimbSpeed = 0.12; 
        
        if (verticalSpeed > maxClimbSpeed) {
            flag(data, 0.5, "Fast climb (vSpeed: " + String.format("%.2f", verticalSpeed) + ")");
        }
    }
}
