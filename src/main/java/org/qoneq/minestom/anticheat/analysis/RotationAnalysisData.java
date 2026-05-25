package org.qoneq.minestom.anticheat.analysis;

/**
 * 회전 분석 결과 데이터 클래스
 * MLSAC의 TickData를 참조하여 구현
 */
public class RotationAnalysisData {
    
    // 기본 회전 변화량
    public final float deltaYaw;
    public final float deltaPitch;
    
    // 가속도 (delta의 변화율)
    public final float accelYaw;
    public final float accelPitch;
    
    // 저크 (가속도의 변화율)
    public final float jerkYaw;
    public final float jerkPitch;
    
    // GCD 오차
    public final float gcdErrorYaw;
    public final float gcdErrorPitch;
    
    public RotationAnalysisData(float deltaYaw, float deltaPitch,
                                float accelYaw, float accelPitch,
                                float jerkYaw, float jerkPitch,
                                float gcdErrorYaw, float gcdErrorPitch) {
        this.deltaYaw = deltaYaw;
        this.deltaPitch = deltaPitch;
        this.accelYaw = accelYaw;
        this.accelPitch = accelPitch;
        this.jerkYaw = jerkYaw;
        this.jerkPitch = jerkPitch;
        this.gcdErrorYaw = gcdErrorYaw;
        this.gcdErrorPitch = gcdErrorPitch;
    }
    
    /**
     * 총 delta 크기
     */
    public float getTotalDelta() {
        return (float) Math.sqrt(deltaYaw * deltaYaw + deltaPitch * deltaPitch);
    }
    
    /**
     * 총 가속도 크기
     */
    public float getTotalAccel() {
        return (float) Math.sqrt(accelYaw * accelYaw + accelPitch * accelPitch);
    }
    
    /**
     * 총 저크 크기
     */
    public float getTotalJerk() {
        return (float) Math.sqrt(jerkYaw * jerkYaw + jerkPitch * jerkPitch);
    }
    
    /**
     * 총 GCD 오차
     */
    public float getTotalGcdError() {
        return (float) Math.sqrt(gcdErrorYaw * gcdErrorYaw + gcdErrorPitch * gcdErrorPitch);
    }
    
    @Override
    public String toString() {
        return String.format("RotationAnalysis[dYaw=%.4f, dPitch=%.4f, aYaw=%.4f, aPitch=%.4f, " +
                "jYaw=%.4f, jPitch=%.4f, gcdEYaw=%.4f, gcdEPitch=%.4f]",
            deltaYaw, deltaPitch, accelYaw, accelPitch,
            jerkYaw, jerkPitch, gcdErrorYaw, gcdErrorPitch);
    }
}
