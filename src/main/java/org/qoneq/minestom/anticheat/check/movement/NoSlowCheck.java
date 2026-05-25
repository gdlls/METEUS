package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class NoSlowCheck extends Check {
    
    public NoSlowCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.NO_SLOW, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkSneakSpeed(data);
        } else if (subType.equals("B")) {
            checkItemSlow(data);
        } else if (subType.equals("C")) {
            checkWebSlow(data);
        }
    }
    
    private void checkSneakSpeed(PlayerData data) {
        // 웅크리기 상태에서 속도 저하 무시 체크
        if (!data.getPlayer().isSneaking()) return;
        
        double speed = data.getLastHorizontalSpeed();
        
        if (speed > 0.05) { // 웅크리기 시 너무 빠름
            flag(data, 0.5, "Sneak speed: " + speed);
        }
    }
    
    private void checkItemSlow(PlayerData data) {
        // 아이템 사용 시 속도 저하 무시 체크
        if (!data.getPlayer().isUsingItem()) return;
        
        double speed = data.getLastHorizontalSpeed();
        // 아이템 사용 중에도 80% 이상 속도 유지
        if (speed > 0.08) {
            flag(data, 0.5, "Item use speed: " + speed);
        }
    }
    
    private void checkWebSlow(PlayerData data) {
        // 거미줄에서 속도 저하 무시 체크
        if (!data.isInCobweb()) return;
        
        double speed = data.getLastHorizontalSpeed();
        double vSpeed = Math.abs(data.getLastVerticalSpeed());
        
        // 거미줄에서 거의 멈춰야 함
        if (speed > 0.02 || vSpeed > 0.1) {
            flag(data, 0.8, "Web slow bypass: h=" + speed + " v=" + vSpeed);
        }
    }
}
