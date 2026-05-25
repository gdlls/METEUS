package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class WallClimbCheck extends Check {
    
    public WallClimbCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.WALL_CLIMB, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        // 벽 등반 체크
        if (data.isOnClimbable() || data.isInWater() || data.isInLava() || data.getVehicle() != null || data.isElytraGliding()) return;
        
        double verticalSpeed = data.getLastVerticalSpeed();
        if (verticalSpeed <= 0) return; // 위로 이동 중이 아님
        
        // 지면에서 떼어진 상태여야 함
        if (data.isOnGround() || data.wasOnGround()) return;
        
        net.minestom.server.entity.Player player = data.getPlayer();
        net.minestom.server.instance.Instance instance = player.getInstance();
        if (instance == null) return;
        
        // 주변에 블록이 있는지 확인
        net.minestom.server.coordinate.Pos pos = player.getPosition();
        double expand = 0.4;
        boolean nearWall = false;
        
        for (double x = -expand; x <= expand; x += expand) {
            for (double z = -expand; z <= expand; z += expand) {
                if (x == 0 && z == 0) continue;
                net.minestom.server.coordinate.Point p = new net.minestom.server.coordinate.Vec(pos.x() + x, pos.y(), pos.z() + z);
                if (instance.getBlock(p).isSolid()) {
                    nearWall = true;
                    break;
                }
            }
            if (nearWall) break;
        }
        
        if (nearWall && verticalSpeed > 0.1) {
            // 점프나 넉백 등으로 인한 정상적인 상승인지 확인 필요하지만
            // 여기서는 단순화하여 일정 위반 누적 시 플래그
            flag(data, 0.5, "Climbing wall without ladder (vSpeed: " + String.format("%.2f", verticalSpeed) + ")");
        }
    }
}
