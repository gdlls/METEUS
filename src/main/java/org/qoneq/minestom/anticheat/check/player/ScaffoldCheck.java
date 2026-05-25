package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class ScaffoldCheck extends Check {
    
    public ScaffoldCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.SCAFFOLD, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkScaffoldRotation(data);
        } else if (subType.equals("B")) {
            checkScaffoldSpeed(data);
        } else if (subType.equals("C")) {
            checkScaffoldPattern(data);
        }
    }
    
    private void checkScaffoldRotation(PlayerData data) {
        // 스캐폴드 회전 체크 (정수 각도 스냅 감지)
        if (data.getLastRotation() == null) return;
        
        float yaw = data.getLastRotation().yaw() % 360;
        float pitch = data.getLastRotation().pitch();
        
        // 스캐폴드 핵은 보통 0, 90, 180, 270도 또는 특정 고정 pitch(-90)로 고정됨
        if (pitch == 90.0f || (yaw % 45.0f == 0.0f && yaw != 0.0f)) {
            flag(data, 0.4, String.format("Scaffold rotation snap (Y:%.1f P:%.1f)", yaw, pitch));
        }
    }
    
    private void checkScaffoldSpeed(PlayerData data) {
        // 스캐폴드 속도 체크
    }
    
    private void checkScaffoldPattern(PlayerData data) {
        // 스캐폴드 패턴 체크 (이동 속도와 블록 설치의 비정상적 조화)
        double speed = data.getLastHorizontalSpeed();
        if (speed > 0.2 && data.getPlayer().isSprinting()) {
            // 스프린트 중인데 완벽하게 블록을 밑에 깔고 있음
            if (data.isOnGround() && data.getLastVerticalSpeed() == 0) {
                flag(data, 0.6, "Scaffold sprint pattern");
            }
        }
    }
}
