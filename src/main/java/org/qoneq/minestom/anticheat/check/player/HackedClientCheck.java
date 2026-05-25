package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class HackedClientCheck extends Check {
    
    public HackedClientCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.HACKED_CLIENT, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkHackedClient(data);
        }
    }
    
    private void checkHackedClient(PlayerData data) {
        // 해킹 클라이언트 감지
    }
}
