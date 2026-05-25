package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class ImprobableCheck extends Check {
    
    public ImprobableCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.IMPROBABLE, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkImprobable(data);
        } else if (subType.equals("B")) {
            checkImprobableB(data);
        } else if (subType.equals("C")) {
            checkImprobableC(data);
        } else if (subType.equals("D")) {
            checkImprobableD(data);
        }
    }
    
    private void checkImprobable(PlayerData data) {
        // 부자연스러운 행동 감지
    }
    
    private void checkImprobableB(PlayerData data) {
        // 부자연스러운 행동 감지 B
    }
    
    private void checkImprobableC(PlayerData data) {
        // 부자연스러운 행동 감지 C
    }
    
    private void checkImprobableD(PlayerData data) {
        // 부자연스러운 행동 감지 D
    }
}
