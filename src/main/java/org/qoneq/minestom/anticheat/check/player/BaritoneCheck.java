package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class BaritoneCheck extends Check {
    
    public BaritoneCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.BARITONE, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkBaritone(data);
        }
    }
    
    private void checkBaritone(PlayerData data) {
        // 바리톤 자동화 감지
    }
}
