package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class PingSpoofCheck extends Check {
    
    public PingSpoofCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.PING_SPOOF, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkPingSpoof(data);
        }
    }
    
    private void checkPingSpoof(PlayerData data) {
        // 핑 스푸프 체크
        int estimatedPing = data.getEstimatedPing();
        int actualPing = data.getPlayer().getLatency();
        
        if (Math.abs(estimatedPing - actualPing) > 200) {
            flag(data, 0.3, "Ping spoof: est=" + estimatedPing + ", act=" + actualPing);
        }
    }
}
