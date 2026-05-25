package org.qoneq.minestom.anticheat.check.combat;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class VelocityCheck extends Check {
    
    private static final long VELOCITY_WINDOW = 5000; // 5초
    
    public VelocityCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.VELOCITY, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        double[] velocity = data.getVelocity();
        long lastVelTime = data.getLastVelocityTime();
        long now = System.currentTimeMillis();
        
        if (now - lastVelTime > VELOCITY_WINDOW) return;
        
        double horizontalVel = Math.sqrt(velocity[0] * velocity[0] + velocity[2] * velocity[2]);
        double verticalVel = Math.abs(velocity[1]);
        
        if (subType.equals("A")) {
            checkHorizontal(data, horizontalVel);
        } else if (subType.equals("B")) {
            checkVertical(data, verticalVel);
        }
    }
    
    private void checkHorizontal(PlayerData data, double horizontalVel) {
        // 수평 넉백 무시 체크
        if (horizontalVel > 0.3 && data.getLastHorizontalSpeed() < 0.1) {
            flag(data, 0.5, "Horizontal velocity ignored");
        }
    }
    
    private void checkVertical(PlayerData data, double verticalVel) {
        // 수직 넉백 무시 체크
        if (verticalVel > 0.3 && data.getLastVerticalSpeed() < 0.1 && !data.isOnGround()) {
            flag(data, 0.5, "Vertical velocity ignored");
        }
    }
}
