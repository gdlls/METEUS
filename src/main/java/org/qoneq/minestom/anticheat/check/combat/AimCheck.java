package org.qoneq.minestom.anticheat.check.combat;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.util.MathUtil;

public class AimCheck extends Check {
    
    public AimCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.AIM, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        // AimProcessor에서 분석 결과 가져오기
        org.qoneq.minestom.anticheat.analysis.AimProcessor processor = data.getAimProcessor();
        if (processor == null) return;
        
        if (subType.equals("A")) {
            checkGCDError(data, processor);
        } else if (subType.equals("B")) {
            checkConsistency(data);
        } else if (subType.equals("C")) {
            checkSnap(data, processor);
        } else if (subType.equals("D")) {
            checkJerk(data, processor);
        } else if (subType.equals("E")) {
            checkDeltaPitch(data);
        }
    }
    
    private void checkGCDError(PlayerData data, org.qoneq.minestom.anticheat.analysis.AimProcessor processor) {
        // GCD 오차 분석 - 민감도 그리드에서 벗어난 에임 탐지 (Aim Assist)
        float avgErrorYaw = processor.getAverageGcdErrorYaw();
        float avgErrorPitch = processor.getAverageGcdErrorPitch();
        
        // GCD가 어느 정도 형성되었을 때만 체크
        if (processor.getEstimatedGcdYaw() > 0.0001f && processor.getEstimatedGcdPitch() > 0.0001f) {
            if (avgErrorYaw > 0.05f || avgErrorPitch > 0.05f) {
                flag(data, 0.4, String.format("GCD Error: Y:%.3f P:%.3f", avgErrorYaw, avgErrorPitch));
            }
        }
    }
    
    private void checkConsistency(PlayerData data) {
        // 에임 일관성 체크 (Standard Deviation)
        double[] deltas = new double[10];
        int index = 0;
        
        for (PlayerData.RotationData rot : data.getRotationHistory()) {
            if (index >= 10) break;
            deltas[index] = Math.sqrt(rot.getDeltaYaw() * rot.getDeltaYaw() + rot.getDeltaPitch() * rot.getDeltaPitch());
            index++;
        }
        
        if (index < 8) return;
        
        double stdDev = MathUtil.getStandardDeviation(deltas);
        // 너무 일정한 속도로 움직이는 경우 (Smoothing)
        if (stdDev < 0.02 && stdDev > 0) {
            flag(data, 0.5, "Too consistent aim speed: " + String.format("%.4f", stdDev));
        }
    }
    
    private void checkSnap(PlayerData data, org.qoneq.minestom.anticheat.analysis.AimProcessor processor) {
        // 스냅 체크 - 갑자기 큰 회전 및 즉각적인 타겟 고정
        if (processor.detectSnap(25.0f)) {
            flag(data, 1.0, "Aim Snap detected");
        }
    }
    
    private void checkJerk(PlayerData data, org.qoneq.minestom.anticheat.analysis.AimProcessor processor) {
        // Jerk(가속도의 변화율) 분석 - 인위적인 에임 안정화 탐지
        float avgJerkYaw = processor.getAverageJerkYaw();
        float avgJerkPitch = processor.getAverageJerkPitch();
        
        // 활발하게 회전 중일 때 (Yaw 가속도가 일정 이상)
        if (processor.getAverageAccelYaw() > 0.5f) {
            // 사람이 직접 마우스를 움직이면 Jerk가 0이 되기 매우 어려움
            // Smoothing이나 로봇 같은 움직임은 Jerk가 극도로 낮거나 일정함
            if (avgJerkYaw < 0.005f && avgJerkYaw > 0) {
                flag(data, 0.4, String.format("Low Jerk (Smoothing): Y:%.5f", avgJerkYaw));
            }
        }
    }
    
    private void checkDeltaPitch(PlayerData data) {
        // 피치 변화량 체크 - Y축 고정 핵 탐지
        for (PlayerData.RotationData rot : data.getRotationHistory()) {
            if (Math.abs(rot.getDeltaPitch()) < 0.0001f && Math.abs(rot.getDeltaYaw()) > 5.0f) {
                flag(data, 0.3, "Zero pitch delta with significant yaw change");
            }
        }
    }
}
