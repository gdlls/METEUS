package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class StepCheck extends Check {
    
    public StepCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.STEP, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkStepHeight(data);
        } else if (subType.equals("B")) {
            checkStepFrequency(data);
        } else if (subType.equals("C")) {
            checkStepPattern(data);
        }
    }
    
    private void checkStepHeight(PlayerData data) {
        // 스텝 높이 체크
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        double deltaY = current.getPosition().y() - last.getPosition().y();
        
        // 최대 스텝 높인 1.5 블록
        if (deltaY > 1.5 && deltaY < 2.0 && data.isOnGround()) {
            flag(data, 0.5, "Step height: " + deltaY);
        }
    }
    
    private void checkStepFrequency(PlayerData data) {
        // 빈번한 스텝 체크
        String stepCountKey = "stepCount";
        Integer stepCount = (Integer) data.getCheckData(stepCountKey);
        
        if (stepCount == null) stepCount = 0;
        
        if (data.isOnGround() && data.wasOnGround()) {
            stepCount++;
            data.setCheckData(stepCountKey, stepCount);
            
            if (stepCount > 5) {
                flag(data, 0.3, "Frequent stepping");
                data.setCheckData(stepCountKey, 0);
            }
        } else {
            data.setCheckData(stepCountKey, 0);
        }
    }
    
    private void checkStepPattern(PlayerData data) {
        // 스텝 패턴 체크 (점프 없이 높이 상승)
        if (data.getLocationHistory().size() < 3) return;
        
        PlayerData.LocationData[] history = data.getLocationHistory().toArray(new PlayerData.LocationData[0]);
        PlayerData.LocationData current = history[history.length - 1];
        PlayerData.LocationData prev = history[history.length - 2];
        
        double deltaY = current.getPosition().y() - prev.getPosition().y();
        
        // 스텝 패턴 체크 (점프 없이 높이 상승 - 시뮬레이션 기반)
        if (deltaY > 0 && data.isOnGround() && !data.isJumped()) {
            // 바닐라 최대 스텝 높이는 0.6 블록 (자동 점프가 없을 시)
            // 슬래브나 계단 등은 0.5 블록
            if (deltaY > 0.601) {
                flag(data, 0.8, String.format("Impossible step height: %.4f (No Jump)", deltaY));
            } else if (deltaY > 0.001) {
                // 미세 스텝도 패턴 분석 가능
                String stepsKey = "consecutiveSteps";
                int steps = (int) data.getCheckData(stepsKey);
                steps++;
                data.setCheckData(stepsKey, steps);
                
                if (steps > 3) {
                    flag(data, 0.4, "Consecutive step pattern: " + deltaY);
                    data.setCheckData(stepsKey, 0);
                }
            }
        } else if (data.isOnGround()) {
            data.setCheckData("consecutiveSteps", 0);
        }
    }
}
