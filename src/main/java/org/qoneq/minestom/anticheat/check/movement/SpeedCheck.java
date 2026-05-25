package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.util.MovementSimulator;

public class SpeedCheck extends Check {

    private static final double VANILLA_GROUND_TOLERANCE = 0.06;
    private static final double VANILLA_AIR_TOLERANCE = 0.12;
    private static final double VANILLA_ACCELERATION_TOLERANCE = 0.16;

    public SpeedCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.SPEED, subType, violationHandler);
    }

    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkGroundSpeed(data);
        } else if (subType.equals("B")) {
            checkAirSpeed(data);
        } else if (subType.equals("C")) {
            checkSprintSpeed(data);
        } else if (subType.equals("D")) {
            checkAcceleration(data);
        }
    }

    private void checkGroundSpeed(PlayerData data) {
        if (!data.isOnGround()) return;
        if (data.getLocationHistory().size() < 2) return;

        PlayerData.LocationData[] history = data.getLocationHistory().toArray(new PlayerData.LocationData[0]);
        PlayerData.LocationData current = history[history.length - 1];
        PlayerData.LocationData last = history[history.length - 2];

        // PredictionEngine을 사용하여 지면 이동 예측
        org.qoneq.minestom.anticheat.prediction.PredictionEngine.PredictionResult result = 
            org.qoneq.minestom.anticheat.prediction.PredictionEngine.predict(
                data.getPlayer(), last.getPosition(), data.getLastVx(), data.getLastVy(), data.getLastVz(), current.getPosition()
            );

        double hOffset = result.horizontalOffset;
        
        // 넉백/벨로시티 보정
        if (System.currentTimeMillis() - data.getLastVelocityTime() < 1000) {
            hOffset = Math.max(0, hOffset - 0.2);
        }

        // 지면 이동 시 매우 타이트한 임계값 적용 (Grim 스타일)
        if (hOffset > 0.01) {
            flag(data, 0.5, String.format("Ground speed prediction offset: %.4f", hOffset));
        }
    }

    private void checkAirSpeed(PlayerData data) {
        if (data.isOnGround() || data.isElytraGliding() || data.getVehicle() != null) return;
        if (data.getLocationHistory().size() < 2) return;

        PlayerData.LocationData[] history = data.getLocationHistory().toArray(new PlayerData.LocationData[0]);
        PlayerData.LocationData current = history[history.length - 1];
        PlayerData.LocationData last = history[history.length - 2];

        org.qoneq.minestom.anticheat.prediction.PredictionEngine.PredictionResult result = 
            org.qoneq.minestom.anticheat.prediction.PredictionEngine.predict(
                data.getPlayer(), last.getPosition(), data.getLastVx(), data.getLastVy(), data.getLastVz(), current.getPosition()
            );

        double hOffset = result.horizontalOffset;

        if (System.currentTimeMillis() - data.getLastVelocityTime() < 1000) {
            hOffset = Math.max(0, hOffset - 0.3);
        }

        if (hOffset > 0.05) {
            flag(data, 0.5, String.format("Air speed prediction offset: %.4f", hOffset));
        }
    }

    private void checkSprintSpeed(PlayerData data) {
        boolean sprinting = data.getPlayer().isSprinting();
        double maxSpeed = MovementSimulator.getMaxHorizontalSpeed(data.getPlayer(), sprinting)
                + VANILLA_GROUND_TOLERANCE;
        double speed = data.getLastHorizontalSpeed();

        if (speed > maxSpeed) {
            flag(data, 0.3, "Sprint speed: " + speed);
        }
    }

    private void checkAcceleration(PlayerData data) {
        if (data.getLocationHistory().size() < 3) return;

        String lastSpeedKey = "lastHorizontalSpeed";
        Double lastSpeed = (Double) data.getCheckData(lastSpeedKey);

        if (lastSpeed != null) {
            double currentSpeed = data.getLastHorizontalSpeed();
            double acceleration = currentSpeed - lastSpeed;

            if (acceleration > VANILLA_ACCELERATION_TOLERANCE) {
                flag(data, 0.3, "High acceleration: " + acceleration);
            }
        }

        data.setCheckData(lastSpeedKey, data.getLastHorizontalSpeed());
    }
}
