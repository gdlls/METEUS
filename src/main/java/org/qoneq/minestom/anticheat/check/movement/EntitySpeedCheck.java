package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class EntitySpeedCheck extends Check {
    
    public EntitySpeedCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.ENTITY_SPEED, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        // 엔티티 속도 체크 (보트, 말 등)
        net.minestom.server.entity.Entity vehicle = data.getVehicle();
        if (vehicle == null) return;
        
        double horizontalSpeed = data.getLastHorizontalSpeed();
        double maxSpeed = 0.25; // Default safe limit
        
        if (vehicle.getEntityType() == net.minestom.server.entity.EntityType.OAK_BOAT) {
            maxSpeed = 0.45; // Boat on water is fast, but on land should be slow
            if (data.isOnGround()) maxSpeed = 0.1;
        } else if (vehicle.getEntityType() == net.minestom.server.entity.EntityType.HORSE) {
            maxSpeed = 0.5; // High speed horses
        }
        
        if (horizontalSpeed > maxSpeed) {
            flag(data, 0.7, String.format("Entity speed: %.3f (type: %s)", 
                horizontalSpeed, vehicle.getEntityType().name()));
        }
    }
}
