package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class FastPlaceCheck extends Check {
    
    public FastPlaceCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.FAST_PLACE, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkFastPlace(data);
        }
    }
    
    private void checkFastPlace(PlayerData data) {
        // 빠른 블록 설치 체크
    }
}
