package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class JesusCheck extends Check {
    
    public JesusCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.JESUS, subType, violationHandler);
    }
    
    // 물 속 최대 허용 속도
    private static final double MAX_WATER_SPEED = 0.15;
    private static final double MAX_LAVA_SPEED = 0.08;
    
    @Override
    public void handle(PlayerData data, Object context) {
        // 물/용암 상태 확인
        boolean inWater = data.isInWater();
        boolean inLava = data.isInLava();
        
        if (!inWater && !inLava) return;
        
        if (subType.equals("A")) {
            checkWaterWalk(data, inWater);
        } else if (subType.equals("B")) {
            checkWaterSpeed(data, inWater, inLava);
        } else if (subType.equals("C")) {
            checkWaterHover(data, inWater);
        } else if (subType.equals("D")) {
            checkLiquidSurfaceSpeed(data, inWater, inLava);
        } else if (subType.equals("E")) {
            checkWaterJump(data, inWater);
        }
    }
    
    /**
     * 물 위 걷기 (Jesus) 체크
     */
    private void checkWaterWalk(PlayerData data, boolean inWater) {
        // 물 속인데 지면 상태라고 주장 (GroundSpoof)
        if (inWater && data.isOnGround() && data.getLastVerticalSpeed() == 0) {
            flag(data, 1.0, "Jesus (walking on water)");
        }
    }
    
    /**
     * 물/용암 속 속도 체크
     */
    private void checkWaterSpeed(PlayerData data, boolean inWater, boolean inLava) {
        double speed = data.getLastHorizontalSpeed();
        
        double maxSpeed = inLava ? MAX_LAVA_SPEED : MAX_WATER_SPEED;
        
        if (speed > maxSpeed) {
            flag(data, 0.5, String.format("Liquid speed: %.3f > %.3f (%s)", 
                speed, maxSpeed, inLava ? "lava" : "water"));
        }
    }
    
    /**
     * 물 위 호버링 체크
     */
    private void checkWaterHover(PlayerData data, boolean inWater) {
        if (!inWater || data.getLocationHistory().size() < 5) return;
        
        double totalDeltaY = 0;
        int count = 0;
        
        PlayerData.LocationData prev = null;
        for (PlayerData.LocationData loc : data.getLocationHistory()) {
            if (prev != null) {
                totalDeltaY += loc.getPosition().y() - prev.getPosition().y();
                count++;
            }
            prev = loc;
        }
        
        // 물 속에서 수직 이동이 거의 없음 (호버링)
        if (count > 3 && Math.abs(totalDeltaY) < 0.05) {
            flag(data, 0.3, "Liquid hovering");
        }
    }
    
    /**
     * 수면 위에서의 비정상 속도 (연꽃잎/칠판 건너기)
     */
    private void checkLiquidSurfaceSpeed(PlayerData data, boolean inWater, boolean inLava) {
        // 물 표면 근처에서 너무 빠른 속도
        if ((inWater || inLava) && data.getLastVerticalSpeed() > -0.1 && data.getLastVerticalSpeed() < 0.1) {
            double speed = data.getLastHorizontalSpeed();
            if (speed > 0.3) {  // 물 표면에서 너무 빠름
                flag(data, 0.8, "Surface speed: " + speed);
            }
        }
    }
    
    /**
     * 물에서 점프 패턴 체크
     */
    private void checkWaterJump(PlayerData data, boolean inWater) {
        if (!inWater) return;
        
        String jumpCountKey = "waterJumps";
        Integer jumpCount = (Integer) data.getCheckData(jumpCountKey);
        
        if (jumpCount == null) jumpCount = 0;
        
        // 물 속에서 위로 튀어오름 (잠수X)
        if (data.getLastVerticalSpeed() > 0.2) {
            jumpCount++;
            data.setCheckData(jumpCountKey, jumpCount);
            
            if (jumpCount > 3) {
                flag(data, 0.5, "Liquid hopping");
                data.setCheckData(jumpCountKey, 0);
            }
        } else {
            data.setCheckData(jumpCountKey, 0);
        }
    }
}
