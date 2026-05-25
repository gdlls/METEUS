package org.qoneq.minestom.anticheat.util;

public class MathUtil {
    
    // GCD 계산 (Aim Assist 탐지용)
    public static double getGCD(double a, double b) {
        a = Math.abs(a);
        b = Math.abs(b);
        if (a < b) {
            double temp = a;
            a = b;
            b = temp;
        }
        while (b > 0.00001) {
            double temp = b;
            b = a % b;
            a = temp;
        }
        return a;
    }
    
    // 각도 정규화 (-180 ~ 180)
    public static float normalizeYaw(float yaw) {
        yaw = yaw % 360.0f;
        if (yaw >= 180.0f) yaw -= 360.0f;
        if (yaw < -180.0f) yaw += 360.0f;
        return yaw;
    }
    
    // 각도 차이 계산
    public static float getAngleDifference(float a, float b) {
        float diff = Math.abs(normalizeYaw(a) - normalizeYaw(b));
        if (diff > 180.0f) diff = 360.0f - diff;
        return diff;
    }
    
    // 피치 정규화 (-90 ~ 90)
    public static float normalizePitch(float pitch) {
        pitch = pitch % 180.0f;
        if (pitch >= 90.0f) pitch -= 180.0f;
        if (pitch < -90.0f) pitch += 180.0f;
        return pitch;
    }
    
    // 표준편차 계산
    public static double getStandardDeviation(double[] values) {
        if (values.length == 0) return 0;
        double mean = getMean(values);
        double sum = 0;
        for (double v : values) {
            sum += (v - mean) * (v - mean);
        }
        return Math.sqrt(sum / values.length);
    }
    
    // 평균 계산
    public static double getMean(double[] values) {
        if (values.length == 0) return 0;
        double sum = 0;
        for (double v : values) sum += v;
        return sum / values.length;
    }
    
    // 분산 계산
    public static double getVariance(double[] values) {
        double stdDev = getStandardDeviation(values);
        return stdDev * stdDev;
    }
    
    // 벡터 길이 계산
    public static double getLength(double x, double y, double z) {
        return Math.sqrt(x * x + y * y + z * z);
    }
    
    // 수평 거리 계산
    public static double getHorizontalDistance(double dx, double dz) {
        return Math.sqrt(dx * dx + dz * dz);
    }
    
    // 지수 이동 평균
    public static double getExponentialMovingAverage(double current, double previous, double alpha) {
        return alpha * current + (1 - alpha) * previous;
    }
    
    // 선형 보간
    public static double lerp(double start, double end, double t) {
        return start + (end - start) * t;
    }
    
    // 부드러운 보간
    public static double smoothLerp(double start, double end, double t) {
        t = t * t * (3 - 2 * t);
        return lerp(start, end, t);
    }
    
    // === 고급 회전 분석 메서드 (MLSAC 참조) ===
    
    /**
     * GCD 오차 계산 (모듈러 오차)
     * 실제 delta를 GCD로 나눈 나머지 비율
     * @param delta 실제 회전 변화량
     * @param gcd 추정 GCD
     * @return 0~1 사이의 오차 값 (0 = 완벽한 GCD 배수)
     */
    public static float getGcdError(float delta, float gcd) {
        if (gcd < 0.0001f || Math.abs(delta) < 0.001f) {
            return 0;
        }
        
        double divisor = Math.abs(delta) / gcd;
        double remainder = divisor - Math.round(divisor);
        
        return (float) Math.abs(remainder);
    }
    
    /**
     * 가속도 계산 (변화율)
     * @param current 현재 값
     * @param previous 이전 값
     * @return 가속도 (current - previous)
     */
    public static float getAcceleration(float current, float previous) {
        return current - previous;
    }
    
    /**
     * 저크 계산 (가속도의 변화율)
     * @param currentAccel 현재 가속도
     * @param previousAccel 이전 가속도
     * @return 저크 (currentAccel - previousAccel)
     */
    public static float getJerk(float currentAccel, float previousAccel) {
        return currentAccel - previousAccel;
    }
    
    /**
     * GCD로부터 마우스 민감도 역산출
     * Minecraft 민감도 공식: GCD = 0.15 * 0.6^sensitivityLevel * (1~1.14 랜덤)
     * @param gcd 추정 GCD
     * @return 예상 민감도 레벨 (0~200%), -1 if invalid
     */
    public static float getSensitivityFromGCD(float gcd) {
        if (gcd <= 0 || gcd > 0.5f) {
            return -1;
        }
        
        // 기본 GCD 범위: 0.0001 ~ 0.15
        // 민감도 레벨 0%: GCD ≈ 0.15
        // 민감도 레벨 200%: GCD ≈ 0.0001
        
        // 역산: sensitivity = log(gcd / 0.15) / log(0.6)
        double sensitivity = Math.log(gcd / 0.15) / Math.log(0.6);
        
        // 0~200%로 클램프
        return (float) Math.max(0, Math.min(200, sensitivity));
    }
    
    /**
     * 두 3D 점 사이 거리
     */
    public static double getDistance3D(double x1, double y1, double z1, double x2, double y2, double z2) {
        double dx = x2 - x1;
        double dy = y2 - y1;
        double dz = z2 - z1;
        return Math.sqrt(dx * dx + dy * dy + dz * dz);
    }
    
    /**
     * 점이 박스 내부에 있는지 확인 (히트박스 체크용)
     */
    public static boolean isPointInBox(double px, double py, double pz,
                                        double minX, double minY, double minZ,
                                        double maxX, double maxY, double maxZ) {
        return px >= minX && px <= maxX &&
               py >= minY && py <= maxY &&
               pz >= minZ && pz <= maxZ;
    }
    
    /**
     * 클램프
     */
    public static double clamp(double value, double min, double max) {
        return Math.max(min, Math.min(max, value));
    }
    
    public static float clamp(float value, float min, float max) {
        return Math.max(min, Math.min(max, value));
    }
}
