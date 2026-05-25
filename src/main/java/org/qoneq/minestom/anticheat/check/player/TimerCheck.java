package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class TimerCheck extends Check {
    
    public TimerCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.TIMER, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkTimerSpeed(data);
        } else if (subType.equals("B")) {
            checkTickRate(data);
        }
    }
    
    private void checkTimerSpeed(PlayerData data) {
        // 타이머 속도 체크
        String packetsKey = "timerPackets";
        Integer packetCount = (Integer) data.getCheckData(packetsKey);
        
        if (packetCount == null) packetCount = 0;
        
        packetCount++;
        data.setCheckData(packetsKey, packetCount);
        
        // 틱당 패킷 수가 너무 높으면 타이머 의심
        if (packetCount > 25) {
            flag(data, 0.5, "Timer speed: " + packetCount);
            data.setCheckData(packetsKey, 0);
        }
    }
    
    private void checkTickRate(PlayerData data) {
        // 틱 레이트 체크
    }
}
