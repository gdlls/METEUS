package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class InvalidCheck extends Check {
    
    public InvalidCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.INVALID, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkInvalidData(data);
        }
    }
    
    private void checkInvalidData(PlayerData data) {
        // 유효하지 않은 데이터 감지
    }
}
