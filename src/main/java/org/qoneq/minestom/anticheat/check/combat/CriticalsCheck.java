package org.qoneq.minestom.anticheat.check.combat;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class CriticalsCheck extends Check {
    
    public CriticalsCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.CRITICALS, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkGroundCriticals(data);
        } else if (subType.equals("B")) {
            checkPattern(data);
        }
    }
    
    private void checkGroundCriticals(PlayerData data) {
        // 지면에 있는데 크리티컬 히트
        if (data.isOnGround() && !data.wasOnGround()) {
            // 방금 땅에 착함 - 정상
            return;
        }
        
        if (data.isOnGround()) {
            // 지면에서 공격 시 크리티컬 체크
            // EntityDamageEvent에서 크리티컬 여부 확인 필요
        }
    }
    
    private void checkPattern(PlayerData data) {
        // 점프 없이 크리티컬 패턴 반복 체크
        String critKey = "criticalHitsWithoutJump";
        Integer critCount = (Integer) data.getCheckData(critKey);
        
        if (critCount == null) critCount = 0;
        
        if (data.isOnGround() && data.getLastVerticalSpeed() < 0.1) {
            critCount++;
            data.setCheckData(critKey, critCount);
            
            if (critCount > 3) {
                flag(data, 0.5, "Criticals pattern");
                data.setCheckData(critKey, 0);
            }
        } else {
            data.setCheckData(critKey, 0);
        }
    }
}
