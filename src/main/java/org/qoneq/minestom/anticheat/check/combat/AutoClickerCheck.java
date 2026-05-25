package org.qoneq.minestom.anticheat.check.combat;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.util.MathUtil;

public class AutoClickerCheck extends Check {
    
    public AutoClickerCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.AUTO_CLICKER, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        int cps = data.getCPS();
        
        if (subType.equals("A")) {
            checkCPSLimit(data, cps);
        } else if (subType.equals("B")) {
            checkClickConsistency(data);
        }
    }
    
    private void checkCPSLimit(PlayerData data, int cps) {
        if (cps > 20) {
            flag(data, 1.0, "CPS too high: " + cps);
        } else if (cps > 15) {
            flag(data, 0.3, "High CPS: " + cps);
        }
    }
    
    private void checkClickConsistency(PlayerData data) {
        java.util.Deque<Long> clicks = data.getClickTimestamps();
        if (clicks.size() < 5) return;
        
        long[] intervals = new long[clicks.size() - 1];
        int index = 0;
        Long prev = null;
        
        for (Long click : clicks) {
            if (prev != null) {
                intervals[index++] = click - prev;
            }
            prev = click;
        }
        
        // 표준편차 계산
        double[] doubleIntervals = new double[intervals.length];
        for (int i = 0; i < intervals.length; i++) {
            doubleIntervals[i] = intervals[i];
        }
        
        double stdDev = MathUtil.getStandardDeviation(doubleIntervals);
        if (stdDev < 10) { // 너무 일관적인 클릭
            flag(data, 0.5, "Too consistent clicks");
        }
    }
}
