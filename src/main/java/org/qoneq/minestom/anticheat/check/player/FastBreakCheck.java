package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class FastBreakCheck extends Check {
    
    public FastBreakCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.FAST_BREAK, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkFastBreak(data);
        }
    }
    
    private void checkFastBreak(PlayerData data) {
        // 빠른 블록 파괴 체크
    }
}
