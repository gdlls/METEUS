package org.qoneq.minestom.anticheat.check.combat;

import net.minestom.server.entity.Entity;
import net.minestom.server.event.entity.EntityAttackEvent;
import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

public class KillAuraCheck extends Check {
    
    public KillAuraCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.KILL_AURA, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (!(context instanceof EntityAttackEvent)) return;
        
        if (subType.equals("A")) {
            checkMultiTarget(data, context);
        } else if (subType.equals("B")) {
            checkAbnormalRotation(data);
        }
    }
    
    private void checkMultiTarget(PlayerData data, Object context) {
        // 틱당 여러 엔티티 공격 체크
        String targetsKey = "killAuraTargets";
        @SuppressWarnings("unchecked")
        Set<UUID> targets = (Set<UUID>) data.getCheckData(targetsKey);
        
        if (targets == null) {
            targets = new HashSet<>();
            data.setCheckData(targetsKey, targets);
        }
        
        long now = System.currentTimeMillis();
        String lastResetKey = "lastKillAuraReset";
        Long lastReset = (Long) data.getCheckData(lastResetKey);
        
        if (lastReset == null || now - lastReset > 100) { // 100ms 윈도우
            targets.clear();
            data.setCheckData(lastResetKey, now);
        }
        
        EntityAttackEvent attackEvent = (EntityAttackEvent) context;
        Entity target = attackEvent.getTarget();
        targets.add(target.getUuid());
        
        if (targets.size() > 2) {
            flag(data, 1.0, "Multi-target: " + targets.size());
        }
    }
    
    private void checkAbnormalRotation(PlayerData data) {
        // 킬오라 특유의 비정상 회전 패턴
        if (data.getRotationHistory().size() < 3) return;
        
        float totalDelta = 0;
        int count = 0;
        
        for (PlayerData.RotationData rot : data.getRotationHistory()) {
            totalDelta += Math.abs(rot.getDeltaYaw()) + Math.abs(rot.getDeltaPitch());
            count++;
        }
        
        if (count > 0) {
            double avgDelta = totalDelta / count;
            if (avgDelta > 25) {
                flag(data, 0.5, "Abnormal rotation");
            }
        }
    }
}
