package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.util.MovementSimulator;

public class FlightCheck extends Check {
    
    private final MovementSimulator simulator;
    
    public FlightCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.FLIGHT, subType, violationHandler);
        this.simulator = new MovementSimulator();
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkGroundFlight(data);
        } else if (subType.equals("B")) {
            checkAirFlight(data);
        } else if (subType.equals("C")) {
            checkElytraFlight(data);
        } else if (subType.equals("D")) {
            checkJetpack(data);
        } else if (subType.equals("E")) {
            checkHover(data);
        }
    }
    
    private void checkGroundFlight(PlayerData data) {
        // 지면에서 떨어지지 않고 이동하는지 체크
        if (data.isOnGround()) return;
        
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        double deltaY = current.getPosition().y() - last.getPosition().y();
        
        // 수직 이동이 너무 적으면 플라이트 의심
        if (deltaY > -0.05 && deltaY < 0.05 && !data.isOnGround()) {
            flag(data, 0.5, "No vertical movement in air");
        }
    }
    
    private void checkAirFlight(PlayerData data) {
        // 공중에서 비정상적인 이동 체크 (예측 엔진 활용)
        if (data.isOnGround() || data.isInWater() || data.isInLava() || data.isOnClimbable() || data.isElytraGliding() || data.getVehicle() != null) return;
        
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData[] history = data.getLocationHistory().toArray(new PlayerData.LocationData[0]);
        PlayerData.LocationData current = history[history.length - 1];
        PlayerData.LocationData last = history[history.length - 2];
        
        double actualDeltaY = current.getPosition().y() - last.getPosition().y();
        
        // 이전 틱의 속도 가져오기
        double lastVelY = data.getLastVy();
        
        // === 다중 입력 예측을 통한 최적 수직 오프셋 계산 ===
        // PredictionEngine을 통해 가능한 모든 입력에서의 Y 위치 예측
        org.qoneq.minestom.anticheat.prediction.PredictionEngine.PredictionResult result = 
            org.qoneq.minestom.anticheat.prediction.PredictionEngine.predict(
                data.getPlayer(), last.getPosition(), data.getLastVx(), lastVelY, data.getLastVz(), current.getPosition()
            );
            
        double vOffset = result.verticalOffset;
        
        // 넉백/벨로시티 보정 (Transaction 기반으로 개선 예정이나 현재는 시간 기반 버퍼)
        if (System.currentTimeMillis() - data.getLastVelocityTime() < 1000) {
            vOffset = Math.max(0, vOffset - 0.5); 
        }
        
        // 임계값 초과 시 플래그 (Grim 스타일의 정밀 탐지)
        if (vOffset > 0.01 && actualDeltaY > -0.08) {
            flag(data, 0.6, String.format("Air flight (vOffset: %.4f, dY: %.4f)", vOffset, actualDeltaY));
        }
    }
    
    private void checkElytraFlight(PlayerData data) {
        // 엘리트라 없이 엘리트라 비행 체크
        if (!data.isInWater() && data.isElytraGliding()) {
            net.minestom.server.item.ItemStack chestplate = data.getPlayer().getChestplate();
            if (chestplate.material() != net.minestom.server.item.Material.ELYTRA) {
                flag(data, 1.0, "Elytra gliding without elytra equipped");
            }
        }
    }
    
    private void checkJetpack(PlayerData data) {
        // 점프 패턴 반복 체크
        String jumpCountKey = "jetpackJumps";
        Integer jumpCount = (Integer) data.getCheckData(jumpCountKey);
        
        if (jumpCount == null) jumpCount = 0;
        
        if (!data.isOnGround() && data.getLastVerticalSpeed() < 0.1) {
            jumpCount++;
            data.setCheckData(jumpCountKey, jumpCount);
            
            if (jumpCount > 3) {
                flag(data, 0.8, "Jetpack pattern");
                data.setCheckData(jumpCountKey, 0);
            }
        } else {
            data.setCheckData(jumpCountKey, 0);
        }
    }
    
    private void checkHover(PlayerData data) {
        // 호버링 체크 (일정 높이 유지)
        if (data.isOnGround() || data.isInWater() || data.isOnClimbable()) return;
        if (data.getLocationHistory().size() < 10) return;
        
        double firstY = data.getLocationHistory().peek().getPosition().y();
        boolean stable = true;
        
        for (PlayerData.LocationData loc : data.getLocationHistory()) {
            if (Math.abs(loc.getPosition().y() - firstY) > 0.01) {
                stable = false;
                break;
            }
        }
        
        if (stable) {
            flag(data, 0.4, "Hovering (stable Y)");
        }
    }
}
