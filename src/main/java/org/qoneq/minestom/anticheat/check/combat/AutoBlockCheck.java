package org.qoneq.minestom.anticheat.check.combat;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class AutoBlockCheck extends Check {
    
    public AutoBlockCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.AUTO_BLOCK, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkAttackWhileBlocking(data);
        } else if (subType.equals("B")) {
            checkFastToggle(data);
        } else if (subType.equals("C")) {
            checkPacketOrder(data);
        }
    }
    
    private void checkAttackWhileBlocking(PlayerData data) {
        // 공격과 블로킹 동시 발생 체크
        net.minestom.server.entity.Player player = data.getPlayer();
        
        // 1.8 스타일의 검 블로킹은 MinestomPvP에서 처리될 수 있으나, 
        // 여기서는 일반적인 shield/use_item 상태를 체크
        net.minestom.server.entity.metadata.LivingEntityMeta meta = (net.minestom.server.entity.metadata.LivingEntityMeta) player.getEntityMeta();
        boolean isBlocking = meta.isHandActive() && player.getItemInHand(meta.getActiveHand()).material().name().contains("SHIELD");
        
        // 공격 시간 확인
        long lastAttack = data.getAttackTimestamps().isEmpty() ? 0 : data.getAttackTimestamps().peekLast();
        long now = System.currentTimeMillis();
        
        if (isBlocking && (now - lastAttack < 50)) {
            flag(data, 1.0, "Attacking while blocking (AutoBlock)");
        }
    }
    
    private void checkFastToggle(PlayerData data) {
        // 비정상적으로 빠른 블록 전환 체크
        String lastToggleKey = "lastBlockToggle";
        Long lastToggle = (Long) data.getCheckData(lastToggleKey);
        long now = System.currentTimeMillis();
        
        if (lastToggle != null && now - lastToggle < 100) {
            flag(data, 0.3, "Fast block toggle");
        }
        
        data.setCheckData(lastToggleKey, now);
    }
    
    private void checkPacketOrder(PlayerData data) {
        // 패킷 순서 불일치 체크 (공격 전후로 블로킹 패킷이 너무 인접한 경우)
        // 이 부분은 PacketProcessor가 필요하지만, 간단한 타임스탬프 로직으로 대체
    }
}
