package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class CrashCheck extends Check {
    
    public CrashCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.CRASH, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkCrashExploit(data);
        }
    }
    
    private void checkCrashExploit(PlayerData data) {
        // 크래시 익스플로잇 감지
    }
}
