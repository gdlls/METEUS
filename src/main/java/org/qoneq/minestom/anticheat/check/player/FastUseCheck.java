package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class FastUseCheck extends Check {
    
    public FastUseCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.FAST_USE, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkFastUse(data);
        }
    }
    
    private void checkFastUse(PlayerData data) {
        // 빠른 아이템 사용 체크
    }
}
