package org.qoneq.minestom.anticheat.analysis;

import org.qoneq.minestom.anticheat.util.MathUtil;

import java.util.ArrayDeque;
import java.util.Deque;

/**
 * MLSAC 스타일 고급 Aim 분석 프로세서
 * 가속도, 저크, GCD 오차 기반 분석
 */
public class AimProcessor {
    
    // 회전 버퍼 (최근 20틱)
    private final Deque<RotationEntry> rotationBuffer = new ArrayDeque<>(20);
    
    // 이전 값 저장
    private float lastYaw = 0;
    private float lastPitch = 0;
    private float lastDeltaYaw = 0;
    private float lastDeltaPitch = 0;
    private float lastAccelYaw = 0;
    private float lastAccelPitch = 0;
    
    // 누적 GCD
    private float accumulatedGcdYaw = 0;
    private float accumulatedGcdPitch = 0;
    private int gcdSampleCount = 0;
    
    // 분석 결과
    private RotationAnalysisData lastAnalysis = new RotationAnalysisData(0, 0, 0, 0, 0, 0, 0, 0);
    
    // 상수
    private static final int BUFFER_SIZE = 20;
    private static final float MIN_SENSITIVITY_GCD = 0.0001f;
    private static final float MAX_SENSITIVITY_GCD = 0.5f;
    
    public AimProcessor() {
    }
    
    /**
     * 새로운 회전 데이터 처리
     */
    public RotationAnalysisData process(float yaw, float pitch) {
        // delta 계산
        float deltaYaw = MathUtil.getAngleDifference(yaw, lastYaw);
        float deltaPitch = MathUtil.getAngleDifference(pitch, lastPitch);
        
        // 가속도 계산 (delta의 변화율)
        float accelYaw = deltaYaw - lastDeltaYaw;
        float accelPitch = deltaPitch - lastDeltaPitch;
        
        // 저크 계산 (가속도의 변화율)
        float jerkYaw = accelYaw - lastAccelYaw;
        float jerkPitch = accelPitch - lastAccelPitch;
        
        // GCD 업데이트
        updateGCD(deltaYaw, deltaPitch);
        
        // GCD 오차 계산
        float gcdErrorYaw = calculateGcdError(deltaYaw, accumulatedGcdYaw);
        float gcdErrorPitch = calculateGcdError(deltaPitch, accumulatedGcdPitch);
        
        // 버퍼에 저장
        RotationEntry entry = new RotationEntry(
            yaw, pitch, deltaYaw, deltaPitch,
            accelYaw, accelPitch, jerkYaw, jerkPitch,
            gcdErrorYaw, gcdErrorPitch, System.currentTimeMillis()
        );
        
        rotationBuffer.addLast(entry);
        if (rotationBuffer.size() > BUFFER_SIZE) {
            rotationBuffer.removeFirst();
        }
        
        // 분석 결과 생성
        lastAnalysis = new RotationAnalysisData(
            deltaYaw, deltaPitch,
            accelYaw, accelPitch,
            jerkYaw, jerkPitch,
            gcdErrorYaw, gcdErrorPitch
        );
        
        // 이전 값 업데이트
        lastYaw = yaw;
        lastPitch = pitch;
        lastDeltaYaw = deltaYaw;
        lastDeltaPitch = deltaPitch;
        lastAccelYaw = accelYaw;
        lastAccelPitch = accelPitch;
        
        return lastAnalysis;
    }
    
    /**
     * 틱 처리 (버퍼 정리 등)
     */
    public void tick() {
        // 버퍼는 process에서 이미 관리됨
        // 추가적인 주기적 작업이 필요하면 여기에 구현
    }
    
    /**
     * 리셋
     */
    public void reset() {
        rotationBuffer.clear();
        lastYaw = 0;
        lastPitch = 0;
        lastDeltaYaw = 0;
        lastDeltaPitch = 0;
        lastAccelYaw = 0;
        lastAccelPitch = 0;
        accumulatedGcdYaw = 0;
        accumulatedGcdPitch = 0;
        gcdSampleCount = 0;
        lastAnalysis = new RotationAnalysisData(0, 0, 0, 0, 0, 0, 0, 0);
    }
    
    /**
     * GCD 업데이트
     */
    private void updateGCD(float deltaYaw, float deltaPitch) {
        if (Math.abs(deltaYaw) > 0.001f) {
            if (accumulatedGcdYaw == 0) {
                accumulatedGcdYaw = Math.abs(deltaYaw);
            } else {
                accumulatedGcdYaw = (float) MathUtil.getGCD(accumulatedGcdYaw, Math.abs(deltaYaw));
            }
        }
        
        if (Math.abs(deltaPitch) > 0.001f) {
            if (accumulatedGcdPitch == 0) {
                accumulatedGcdPitch = Math.abs(deltaPitch);
            } else {
                accumulatedGcdPitch = (float) MathUtil.getGCD(accumulatedGcdPitch, Math.abs(deltaPitch));
            }
        }
        
        gcdSampleCount++;
        
        // 주기적 GCD 리셋 (너무 오래된 GCD는 신뢰도 하락)
        if (gcdSampleCount > 100) {
            accumulatedGcdYaw *= 0.9f;
            accumulatedGcdPitch *= 0.9f;
            gcdSampleCount = 90; // 점진적 감소
        }
    }
    
    /**
     * GCD 오차 계산
     * 실제 delta를 GCD로 나눈 나머지
     */
    private float calculateGcdError(float delta, float gcd) {
        if (gcd < MIN_SENSITIVITY_GCD || Math.abs(delta) < 0.001f) {
            return 0;
        }
        
        // GCD로 나눈 나머지
        double divisor = Math.abs(delta) / gcd;
        double remainder = divisor - Math.round(divisor);
        
        return (float) Math.abs(remainder);
    }
    
    /**
     * 현재 추정 GCD 반환
     */
    public float getEstimatedGcdYaw() {
        return accumulatedGcdYaw;
    }
    
    public float getEstimatedGcdPitch() {
        return accumulatedGcdPitch;
    }
    
    /**
     * 마지막 분석 결과 반환
     */
    public RotationAnalysisData getLastAnalysis() {
        return lastAnalysis;
    }
    
    /**
     * 버퍼의 평균 가속도 계산
     */
    public float getAverageAccelYaw() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        for (RotationEntry entry : rotationBuffer) {
            sum += Math.abs(entry.accelYaw);
        }
        return sum / rotationBuffer.size();
    }
    
    public float getAverageAccelPitch() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        for (RotationEntry entry : rotationBuffer) {
            sum += Math.abs(entry.accelPitch);
        }
        return sum / rotationBuffer.size();
    }
    
    /**
     * 버퍼의 평균 저크 계산
     */
    public float getAverageJerkYaw() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        for (RotationEntry entry : rotationBuffer) {
            sum += Math.abs(entry.jerkYaw);
        }
        return sum / rotationBuffer.size();
    }
    
    public float getAverageJerkPitch() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        for (RotationEntry entry : rotationBuffer) {
            sum += Math.abs(entry.jerkPitch);
        }
        return sum / rotationBuffer.size();
    }
    
    /**
     * 버퍼의 평균 GCD 오차 계산
     */
    public float getAverageGcdErrorYaw() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        int count = 0;
        for (RotationEntry entry : rotationBuffer) {
            if (Math.abs(entry.gcdErrorYaw) > 0.0001f) {
                sum += entry.gcdErrorYaw;
                count++;
            }
        }
        return count > 0 ? sum / count : 0;
    }
    
    public float getAverageGcdErrorPitch() {
        if (rotationBuffer.isEmpty()) return 0;
        
        float sum = 0;
        int count = 0;
        for (RotationEntry entry : rotationBuffer) {
            if (Math.abs(entry.gcdErrorPitch) > 0.0001f) {
                sum += entry.gcdErrorPitch;
                count++;
            }
        }
        return count > 0 ? sum / count : 0;
    }
    
    /**
     * Aim 스냅 감지 (갑작스러운 큰 회전)
     */
    public boolean detectSnap(float threshold) {
        if (rotationBuffer.size() < 2) return false;
        
        RotationEntry last = rotationBuffer.peekLast();
        if (last == null) return false;
        
        return Math.abs(last.deltaYaw) > threshold || Math.abs(last.deltaPitch) > threshold;
    }
    
    /**
     * 내부 회전 엔트리 클래스
     */
    private static class RotationEntry {
        final float yaw;
        final float pitch;
        final float deltaYaw;
        final float deltaPitch;
        final float accelYaw;
        final float accelPitch;
        final float jerkYaw;
        final float jerkPitch;
        final float gcdErrorYaw;
        final float gcdErrorPitch;
        final long timestamp;
        
        RotationEntry(float yaw, float pitch, float deltaYaw, float deltaPitch,
                     float accelYaw, float accelPitch, float jerkYaw, float jerkPitch,
                     float gcdErrorYaw, float gcdErrorPitch, long timestamp) {
            this.yaw = yaw;
            this.pitch = pitch;
            this.deltaYaw = deltaYaw;
            this.deltaPitch = deltaPitch;
            this.accelYaw = accelYaw;
            this.accelPitch = accelPitch;
            this.jerkYaw = jerkYaw;
            this.jerkPitch = jerkPitch;
            this.gcdErrorYaw = gcdErrorYaw;
            this.gcdErrorPitch = gcdErrorPitch;
            this.timestamp = timestamp;
        }
    }
}
