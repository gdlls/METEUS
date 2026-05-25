package org.qoneq.minestom.anticheat.prediction;

import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.CheckType;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

/**
 * Grim 스타일 예측 오프셋 핸들러
 * 다단계 임계값 기반으로 예측 오차 처리
 */
public class OffsetHandler {
    
    // 오프셋 임계값 레벨 (Grim 참조)
    private static final double OFFSET_THRESHOLD_1 = 0.001;  // 미세 오차 (허용)
    private static final double OFFSET_THRESHOLD_2 = 0.01;  // 작은 오차 (주의)
    private static final double OFFSET_THRESHOLD_3 = 0.1;   // 중간 오차 (위반)
    private static final double OFFSET_THRESHOLD_4 = 1.0;   // 큰 오차 (심각)
    
    // VL 설정
    private static final double VL_REWARD_THRESHOLD = 0.001;
    private static final double VL_INCREMENT_SMALL = 0.5;
    private static final double VL_INCREMENT_MEDIUM = 2.0;
    private static final double VL_INCREMENT_LARGE = 5.0;
    private static final double VL_DECAY = 0.1;
    
    // Setback VL 임계값
    private static final double SETBACK_VL_THRESHOLD = 10.0;
    private static final double ALERT_VL_THRESHOLD = 5.0;
    
    // 오프셋 데이터 저장
    private final Map<UUID, OffsetData> playerOffsets = new HashMap<>();
    
    private final ViolationHandler violationHandler;
    
    public OffsetHandler(ViolationHandler violationHandler) {
        this.violationHandler = violationHandler;
    }
    
    /**
     * 예측 결과 처리
     */
    public void handlePrediction(Player player, PlayerData data, PredictionEngine.PredictionResult result) {
        double offset = result.totalOffset;
        UUID uuid = player.getUuid();
        
        OffsetData offsetData = playerOffsets.computeIfAbsent(uuid, k -> new OffsetData());
        
        // 오프셋 누적 분석
        offsetData.addOffset(offset);
        
        // 다단계 임계값 체크
        if (offset > OFFSET_THRESHOLD_4) {
            // 매우 큰 오차 - 심각한 위반
            handleLargeOffset(player, data, offset, result, offsetData);
        } else if (offset > OFFSET_THRESHOLD_3) {
            // 큰 오차 - 중간 위반
            handleMediumOffset(player, data, offset, result, offsetData);
        } else if (offset > OFFSET_THRESHOLD_2) {
            // 작은 오차 - 경고
            handleSmallOffset(player, data, offset, result, offsetData);
        } else if (offset > OFFSET_THRESHOLD_1) {
            // 미세 오차 - 무시하되 모니터링
            handleTinyOffset(offsetData);
        } else {
            // 정상 범위 - 보상
            rewardPlayer(offsetData);
        }
        
        // 다음 틱을 위한 오프셋 보정 (Grim의 uncertainty carry)
        data.setCheckData("lastHorizontalOffset", result.horizontalOffset * 0.5);
        data.setCheckData("lastVerticalOffset", result.verticalOffset * 0.5);
    }
    
    private void handleLargeOffset(Player player, PlayerData data, double offset, 
                                   PredictionEngine.PredictionResult result, OffsetData offsetData) {
        offsetData.addVL(VL_INCREMENT_LARGE);
        
        String message = String.format("Large prediction offset: %.4f (input: %s)", 
            offset, result.bestInput);
        
        // ViolationHandler에 플래그
        violationHandler.flag(data, CheckType.PREDICTION, "D", VL_INCREMENT_LARGE, message);
        
        // Setback 체크
        if (offsetData.getVL() > SETBACK_VL_THRESHOLD) {
            data.setCheckData("needsSetback", true);
            data.setCheckData("setbackReason", "Large prediction offset: " + String.format("%.4f", offset));
        }
    }
    
    private void handleMediumOffset(Player player, PlayerData data, double offset,
                                    PredictionEngine.PredictionResult result, OffsetData offsetData) {
        offsetData.addVL(VL_INCREMENT_MEDIUM);
        
        if (offsetData.getVL() > ALERT_VL_THRESHOLD) {
            String message = String.format("Medium prediction offset: %.4f (input: %s)",
                offset, result.bestInput);
            violationHandler.flag(data, CheckType.PREDICTION, "C", VL_INCREMENT_MEDIUM, message);
        }
    }
    
    private void handleSmallOffset(Player player, PlayerData data, double offset,
                                   PredictionEngine.PredictionResult result, OffsetData offsetData) {
        offsetData.addVL(VL_INCREMENT_SMALL);
        
        if (offsetData.getVL() > ALERT_VL_THRESHOLD * 2) {
            String message = String.format("Small prediction offset: %.4f (input: %s)",
                offset, result.bestInput);
            violationHandler.flag(data, CheckType.PREDICTION, "B", VL_INCREMENT_SMALL, message);
        }
    }
    
    private void handleTinyOffset(OffsetData offsetData) {
        // 미세 오차는 무시하되 패턴 모니터링 가능
    }
    
    private void rewardPlayer(OffsetData offsetData) {
        offsetData.decayVL(VL_DECAY);
    }
    
    /**
     * 플레이어 데이터 정리
     */
    public void cleanup(UUID uuid) {
        playerOffsets.remove(uuid);
    }
    
    /**
     * 오프셋 데이터 내부 클래스
     */
    private static class OffsetData {
        private double vl = 0;
        private final double[] recentOffsets = new double[10];
        private int offsetIndex = 0;
        
        void addOffset(double offset) {
            recentOffsets[offsetIndex] = offset;
            offsetIndex = (offsetIndex + 1) % recentOffsets.length;
        }
        
        void addVL(double amount) {
            vl += amount;
        }
        
        void decayVL(double amount) {
            vl = Math.max(0, vl - amount);
        }
        
        double getVL() {
            return vl;
        }
        
        double getAverageOffset() {
            double sum = 0;
            for (double o : recentOffsets) sum += o;
            return sum / recentOffsets.length;
        }
    }
}
