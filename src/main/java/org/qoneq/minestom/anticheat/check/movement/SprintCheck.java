package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class SprintCheck extends Check {
    
    public SprintCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.SPRINT, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (!data.getPlayer().isSprinting()) return;

        if (subType.equals("A")) {
            checkOmniSprint(data);
        } else if (subType.equals("B")) {
            checkSprintDirection(data);
        } else if (subType.equals("C")) {
            checkBlindSprint(data);
        } else if (subType.equals("D")) {
            checkSprintToggle(data);
        }
    }
    
    private void checkOmniSprint(PlayerData data) {
        // 모든 방향으로 스프린트 체크 (후방 스프린트 등)
        if (data.getLocationHistory().size() < 2) return;
        
        var history = new java.util.ArrayList<>(data.getLocationHistory());
        var last = history.get(history.size() - 1);
        var prev = history.get(history.size() - 2);
        
        double dx = last.getPosition().x() - prev.getPosition().x();
        double dz = last.getPosition().z() - prev.getPosition().z();
        
        if (dx * dx + dz * dz < 0.01) return; // 움직임이 너무 적음
        
        float moveYaw = (float) Math.toDegrees(Math.atan2(-dx, dz));
        float lookYaw = last.getPosition().yaw();
        
        float diff = org.qoneq.minestom.anticheat.util.MathUtil.getAngleDifference(moveYaw, lookYaw);
        
        // 스프린트는 일반적으로 전방 70도 이내여야 함
        if (diff > 70.0f) {
            flag(data, 0.5, "Sprinting in impossible direction (diff: " + String.format("%.2f", diff) + ")");
        }
    }
    
    private void checkSprintDirection(PlayerData data) {
        // OmniSprint와 유사하지만 좀 더 엄격한 방향 체크 가능
        // 여기서는 일단 OmniSprint에서 처리하므로 중복을 피하거나 다른 로직 추가
    }
    
    private void checkBlindSprint(PlayerData data) {
        // 실명 상태에서 스프린트 체크
        boolean isBlind = data.getPlayer().getActiveEffects().stream()
                .anyMatch(effect -> effect.potion().effect().equals(net.minestom.server.potion.PotionEffect.BLINDNESS));
        
        if (isBlind) {
            flag(data, 1.0, "Sprinting while blind");
        }
    }
    
    private void checkSprintToggle(PlayerData data) {
        // 비정상적인 스프린트 토글 체크
        String lastToggleKey = "lastSprintToggle";
        Long lastToggle = (Long) data.getCheckData(lastToggleKey);
        long now = System.currentTimeMillis();
        
        if (lastToggle != null && now - lastToggle < 50) {
            flag(data, 0.3, "Fast sprint toggle");
        }
        
        data.setCheckData(lastToggleKey, now);
    }
}
