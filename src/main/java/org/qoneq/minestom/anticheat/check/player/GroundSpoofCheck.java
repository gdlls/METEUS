package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class GroundSpoofCheck extends Check {
    
    public GroundSpoofCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.GROUND_SPOOF, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkGroundSpoof(data);
        }
    }
    
    private void checkGroundSpoof(PlayerData data) {
        // 지면 스푸프 체크
        if (!data.isOnGround()) return; // 클라이언트가 공중에 있다고 하면 체크 안 함
        
        net.minestom.server.entity.Player player = data.getPlayer();
        net.minestom.server.coordinate.Pos pos = player.getPosition();
        net.minestom.server.instance.Instance instance = player.getInstance();
        
        if (instance == null) return;
        
        // 플레이어 발 아래 블록 확인 (히트박스 고려)
        double expand = 0.3; // 가로 반경
        boolean hasSolidBelow = false;
        
        // y값을 약간 내려서 확인
        double yCheck = pos.y() - 0.01;
        
        for (double x = -expand; x <= expand; x += expand) {
            for (double z = -expand; z <= expand; z += expand) {
                net.minestom.server.coordinate.Point p = new net.minestom.server.coordinate.Vec(pos.x() + x, yCheck, pos.z() + z);
                net.minestom.server.instance.block.Block block = instance.getBlock(p);
                if (block.isSolid()) {
                    hasSolidBelow = true;
                    break;
                }
            }
            if (hasSolidBelow) break;
        }
        
        // 만약 클라이언트는 지면이라고 하는데 서버상으로 아래에 고체 블록이 없다면
        if (!hasSolidBelow) {
            // 특수 케이스 제외 (사다리, 물 등 - PlayerData에 이미 상태 저장됨)
            if (data.isOnClimbable() || data.isInWater() || data.isInLava() || data.getVehicle() != null) return;
            
            flag(data, 0.8, "Ground Spoof detected (Client says onGround, Server says air)");
        }
    }
}
