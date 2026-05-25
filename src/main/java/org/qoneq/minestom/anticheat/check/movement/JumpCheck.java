package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class JumpCheck extends Check {
    
    public JumpCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.JUMP, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkJumpHeight(data);
        } else if (subType.equals("B")) {
            checkJumpFrequency(data);
        }
    }
    
    private void checkJumpHeight(PlayerData data) {
        // 점프 높이 체크
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        double deltaY = current.getPosition().y() - last.getPosition().y();
        
        // 최대 점프 높이 약 1.25 블록
        if (deltaY > 1.3 && !data.isOnGround()) {
            flag(data, 0.8, "Jump height: " + deltaY);
        }
    }
    
    private void checkJumpFrequency(PlayerData data) {
        // 빈번한 점프 체크
        String jumpCountKey = "jumpCount";
        Integer jumpCount = (Integer) data.getCheckData(jumpCountKey);
        
        if (jumpCount == null) jumpCount = 0;
        
        if (!data.isOnGround() && data.wasOnGround()) {
            jumpCount++;
            data.setCheckData(jumpCountKey, jumpCount);
            
            if (jumpCount > 10) {
                flag(data, 0.5, "Frequent jumping");
                data.setCheckData(jumpCountKey, 0);
            }
        } else {
            data.setCheckData(jumpCountKey, 0);
        }
    }
}
