package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class TowerCheck extends Check {
    
    public TowerCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.TOWER, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkTower(data);
        }
    }
    
    private void checkTower(PlayerData data) {
        // 타워 자동 빌드 체크
    }
}
