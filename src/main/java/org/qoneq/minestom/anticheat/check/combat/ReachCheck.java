package org.qoneq.minestom.anticheat.check.combat;

import net.minestom.server.entity.Entity;
import net.minestom.server.event.entity.EntityAttackEvent;
import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.compensated.CompensatedEntityTracker;

public class ReachCheck extends Check {
    
    // 거리 제한 (지연보상 적용)
    private static final double MAX_REACH = 3.0;
    private static final double MAX_REACH_SPRINT = 3.5;
    
    private final RNCPManager manager;
    
    public ReachCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.REACH, subType, violationHandler);
        this.manager = manager;
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (!(context instanceof EntityAttackEvent)) return;
        
        EntityAttackEvent attackEvent = (EntityAttackEvent) context;
        Entity target = attackEvent.getTarget();
        
        if (!(target instanceof net.minestom.server.entity.Player)) {
            return; // 플레이어만 체크
        }
        
        net.minestom.server.entity.Player attacker = data.getPlayer();
        net.minestom.server.entity.Player victim = (net.minestom.server.entity.Player) target;
        
        // === 지연보상 거리 계산 (Grim 스타일) ===
        CompensatedEntityTracker tracker = manager.getCompensatedEntityTracker();
        double compensatedDistance = tracker.getCompensatedDistance(attacker, victim);
        double serverDistance = attacker.getPosition().distance(victim.getPosition());
        
        // 핑에 따른 관대한 한계 적용
        int ping = data.getEstimatedPing();
        double maxReach = calculateMaxReach(attacker.isSprinting(), ping);
        
        if (subType.equals("A")) {
            checkDistanceLimit(data, compensatedDistance, serverDistance, maxReach);
        } else if (subType.equals("B")) {
            checkConsistency(data, compensatedDistance);
        }
    }
    
    /**
     * 핑에 따른 최대 거리 계산
     */
    private double calculateMaxReach(boolean sprinting, int ping) {
        double base = sprinting ? MAX_REACH_SPRINT : MAX_REACH;
        // 핑 100ms당 0.01 추가 허용 (최대 0.1)
        double pingAllowance = Math.min(0.1, ping / 100.0 * 0.01);
        return base + pingAllowance;
    }
    
    private void checkDistanceLimit(PlayerData data, double compensatedDistance, double serverDistance, double maxReach) {
        // 지연보상 거리로 체크
        if (compensatedDistance > maxReach) {
            // 서버 거리도 함께 로깅
            flag(data, 0.8, String.format("Reach: %.3f (server: %.3f) > %.2f", 
                compensatedDistance, serverDistance, maxReach));
        }
    }
    
    private void checkConsistency(PlayerData data, double distance) {
        // 일관된 최대 거리 공격 패턴 체크
        String lastDistKey = "lastReachDistance";
        Double lastDist = (Double) data.getCheckData(lastDistKey);
        
        if (lastDist != null && distance > 2.8 && Math.abs(distance - lastDist) < 0.1) {
            flag(data, 0.3, "Consistent max reach");
        }
        
        data.setCheckData(lastDistKey, distance);
    }
}
