package org.qoneq.minestom.anticheat.check.combat;

import net.minestom.server.entity.Entity;
import net.minestom.server.event.entity.EntityAttackEvent;
import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.util.MathUtil;

public class HitboxCheck extends Check {
    
    public HitboxCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.HITBOX, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (!(context instanceof EntityAttackEvent)) return;
        
        EntityAttackEvent event = (EntityAttackEvent) context;
        
        if (subType.equals("A")) {
            checkExtendedHitbox(data, event);
        } else if (subType.equals("B")) {
            checkHitFrequency(data);
        }
    }
    
    private void checkExtendedHitbox(PlayerData data, EntityAttackEvent event) {
        // 확장된 히트박스 탐지 (각도 기반)
        Entity target = event.getTarget();
        net.minestom.server.entity.Player attacker = data.getPlayer();
        
        double distance = attacker.getPosition().distance(target.getPosition());
        float yawDiff = MathUtil.getAngleDifference(attacker.getPosition().yaw(), target.getPosition().yaw());
        
        if (distance > 2.5 && yawDiff > 45) {
            flag(data, 0.3, "Extended hitbox angle");
        }
    }
    
    private void checkHitFrequency(PlayerData data) {
        // 비정상적 히트 빈도 체크
        java.util.Deque<Long> attacks = data.getAttackTimestamps();
        if (attacks.size() < 3) return;
        
        long totalTime = 0;
        int count = 0;
        Long prev = null;
        
        for (Long attack : attacks) {
            if (prev != null) {
                totalTime += (attack - prev);
                count++;
            }
            prev = attack;
        }
        
        if (count > 0) {
            double avgInterval = (double) totalTime / count;
            if (avgInterval < 50) { // 너무 빈번한 공격
                flag(data, 0.3, "High hit frequency");
            }
        }
    }
}
