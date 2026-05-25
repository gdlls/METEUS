package org.qoneq.minestom.anticheat;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.analysis.AimProcessor;
import org.qoneq.minestom.anticheat.util.MathUtil;

import java.util.ArrayDeque;
import java.util.UUID;
import java.util.Deque;
import java.util.HashMap;
import java.util.Map;
public class PlayerData {
    private final Player player;
    private final UUID uuid;
    
    // === 히스토리 확장 (Grim/MLSAC 참조) ===
    // 위치 히스토리 (1초 분량 = 20틱) - 지연보상 및 예측용
    private final Deque<LocationData> locationHistory = new ArrayDeque<>(20);
    
    // 회전 히스토리 (2.5초 분량 = 50틱) - Aim 분석용
    private final Deque<RotationData> rotationHistory = new ArrayDeque<>(50);
    
    // 클릭 히스토리 (CPS 계산용)
    private final Deque<Long> clickTimestamps = new ArrayDeque<>(20);
    
    // 패킷 히스토리 (타이머 체크용)
    private final Deque<Long> packetTimestamps = new ArrayDeque<>(20);
    
    // 공격 히스토리 (KillAura 분석용)
    private final Deque<Long> attackTimestamps = new ArrayDeque<>(20);
    
    // === 고급 회전 분석 필드 (MLSAC 참조) ===
    private final AimProcessor aimProcessor;
    
    // 회전 가속도/저크 저장 (가속도 = delta의 변화율)
    private float lastDeltaYaw;
    private float lastDeltaPitch;
    private float accelYaw;
    private float accelPitch;
    private float lastAccelYaw;
    private float lastAccelPitch;
    private float jerkYaw;
    private float jerkPitch;
    
    // GCD 분석용
    private float lastGcdYaw;
    private float lastGcdPitch;
    
    // === 복잡한 무브먼트 상태 ===
    private boolean elytraGliding = false;
    private boolean inWater = false;
    private boolean inLava = false;
    private boolean inCobweb = false;
    private boolean onClimbable = false;
    private net.minestom.server.entity.Entity vehicle = null;
    
    // 마지막 상태
    private Pos lastPosition;
    private Pos lastRotation;
    private boolean onGround;
    private boolean lastOnGround;
    
    // 속도 관련
    private double lastHorizontalSpeed;
    private double lastVerticalSpeed;
    private double lastVx, lastVy, lastVz;
    
    // 넉백 관련
    private double[] velocity = new double[3]; // x, y, z
    private long lastVelocityTime;
    
    // 핑 추정 및 지연보상
    private int estimatedPing;
    private int tickDelay; // 클라이언트가 뒤처진 틱 수
    // Hot-path counters used by RNCPManager. Keeping these on PlayerData avoids
    // extra ConcurrentHashMap lookups and boxed Integer/Long churn every move/tick.
    private int movementCheckTick;
    private int tickEndCounter;
    private long lastPlayerCheckTime;
    private Pos lastBlockPosition;
    
    // 위반 데이터
    private final Map<String, ViolationLevel> violations = new HashMap<>();
    
    // 체크별 추가 데이터
    private final Map<String, Object> checkData = new HashMap<>();
    
    public PlayerData(Player player) {
        this.player = player;
        this.uuid = player.getUuid();
        this.lastPosition = player.getPosition();
        this.lastRotation = player.getPosition();
        this.onGround = player.isOnGround();
        this.lastOnGround = onGround;
        this.estimatedPing = 50; // 기본값
        this.tickDelay = 3; // 기본 3틱 지연
        this.aimProcessor = new AimProcessor();
        this.lastDeltaYaw = 0;
        this.lastDeltaPitch = 0;
        this.accelYaw = 0;
        this.accelPitch = 0;
        this.lastAccelYaw = 0;
        this.lastAccelPitch = 0;
        this.jerkYaw = 0;
        this.jerkPitch = 0;
        this.lastGcdYaw = 0;
        this.lastGcdPitch = 0;
    }
    
    public Player getPlayer() {
        return player;
    }
    
    public UUID getUuid() {
        return uuid;
    }
    
    public void tick() {
        // 히스토리 정리 (확장된 크기)
        if (locationHistory.size() > 20) locationHistory.removeFirst();
        if (rotationHistory.size() > 50) rotationHistory.removeFirst();
        if (clickTimestamps.size() > 20) clickTimestamps.removeFirst();
        if (packetTimestamps.size() > 20) packetTimestamps.removeFirst();
        if (attackTimestamps.size() > 20) attackTimestamps.removeFirst();
        
        // AimProcessor 틱 처리
        aimProcessor.tick();
        
        // 오래된 위반 감소
        long now = System.currentTimeMillis();
        violations.entrySet().removeIf(entry -> {
            ViolationLevel vl = entry.getValue();
            vl.decay(now);
            return vl.getLevel() <= 0;
        });
    }
    
    public void recordLocation(Pos pos, long timestamp) {
        if (lastPosition != null) {
            double dx = pos.x() - lastPosition.x();
            double dy = pos.y() - lastPosition.y();
            double dz = pos.z() - lastPosition.z();
            double horizontalSpeed = MathUtil.getHorizontalDistance(dx, dz);
            double verticalSpeed = dy;
            
            locationHistory.addLast(new LocationData(pos, timestamp, horizontalSpeed, verticalSpeed, onGround));
            lastHorizontalSpeed = horizontalSpeed;
            lastVerticalSpeed = verticalSpeed;
            lastVx = dx;
            lastVy = dy;
            lastVz = dz;
        }
        lastPosition = pos;
    }
    
    public void recordRotation(float yaw, float pitch, long timestamp) {
        if (lastRotation != null) {
            float deltaYaw = MathUtil.getAngleDifference(yaw, lastRotation.yaw());
            float deltaPitch = MathUtil.getAngleDifference(pitch, lastRotation.pitch());
            
            // 가속도 계산 (delta의 변화율)
            accelYaw = deltaYaw - lastDeltaYaw;
            accelPitch = deltaPitch - lastDeltaPitch;
            
            // 저크 계산 (가속도의 변화율)
            jerkYaw = accelYaw - lastAccelYaw;
            jerkPitch = accelPitch - lastAccelPitch;
            
            // 히스토리 저장
            rotationHistory.addLast(new RotationData(yaw, pitch, deltaYaw, deltaPitch, 
                    accelYaw, accelPitch, jerkYaw, jerkPitch, timestamp));
            
            // AimProcessor 처리
            aimProcessor.process(yaw, pitch);
            
            // 이전 값 업데이트
            lastDeltaYaw = deltaYaw;
            lastDeltaPitch = deltaPitch;
            lastAccelYaw = accelYaw;
            lastAccelPitch = accelPitch;
            
            // GCD 계산
            if (rotationHistory.size() >= 2) {
                lastGcdYaw = (float) MathUtil.getGCD(lastGcdYaw, Math.abs(deltaYaw));
                lastGcdPitch = (float) MathUtil.getGCD(lastGcdPitch, Math.abs(deltaPitch));
            }
        }
        lastRotation = new Pos(0, 0, 0, yaw, pitch);
    }
    
    public void recordClick(long timestamp) {
        clickTimestamps.addLast(timestamp);
    }
    
    public void recordPacket(long timestamp) {
        packetTimestamps.addLast(timestamp);
    }
    
    public void recordAttack(long timestamp) {
        attackTimestamps.addLast(timestamp);
    }
    
    public void setOnGround(boolean onGround) {
        this.lastOnGround = this.onGround;
        this.onGround = onGround;
    }
    
    public void setVelocity(double x, double y, double z) {
        this.velocity[0] = x;
        this.velocity[1] = y;
        this.velocity[2] = z;
        this.lastVelocityTime = System.currentTimeMillis();
    }
    
    public void setEstimatedPing(int ping) {
        this.estimatedPing = ping;
    }
    
    public void setTickDelay(int tickDelay) {
        this.tickDelay = tickDelay;
    }
    
    public int getTickDelay() {
        return tickDelay;
    }

    public boolean shouldRunPlayerCheck(long now, long intervalMillis) {
        if (now - lastPlayerCheckTime <= intervalMillis) {
            return false;
        }
        lastPlayerCheckTime = now;
        return true;
    }

    public boolean incrementMovementCheckTick(int intervalTicks) {
        movementCheckTick++;
        if (movementCheckTick < intervalTicks) {
            return false;
        }
        movementCheckTick = 0;
        return true;
    }

    public boolean incrementTickEndCounter(int intervalTicks) {
        tickEndCounter++;
        return tickEndCounter % intervalTicks == 0;
    }

    public Pos getLastBlockPosition() {
        return lastBlockPosition;
    }

    public void setLastBlockPosition(Pos lastBlockPosition) {
        this.lastBlockPosition = lastBlockPosition;
    }
    
    public AimProcessor getAimProcessor() {
        return aimProcessor;
    }
    
    public float getAccelYaw() {
        return accelYaw;
    }
    
    public float getAccelPitch() {
        return accelPitch;
    }
    
    public float getJerkYaw() {
        return jerkYaw;
    }
    
    public float getJerkPitch() {
        return jerkPitch;
    }
    
    public float getLastGcdYaw() {
        return lastGcdYaw;
    }
    
    public float getLastGcdPitch() {
        return lastGcdPitch;
    }
    
    // Getters
    public Pos getLastPosition() {
        return lastPosition;
    }
    
    public Pos getLastRotation() {
        return lastRotation;
    }
    
    public boolean isOnGround() {
        return onGround;
    }
    
    public boolean wasOnGround() {
        return lastOnGround;
    }
    
    public double getLastHorizontalSpeed() {
        return lastHorizontalSpeed;
    }
    
    public double getLastVerticalSpeed() {
        return lastVerticalSpeed;
    }
    
    public double[] getVelocity() {
        return velocity;
    }
    
    public double getLastVx() { return lastVx; }
    public double getLastVy() { return lastVy; }
    public double getLastVz() { return lastVz; }
    
    public long getLastVelocityTime() {
        return lastVelocityTime;
    }
    
    public int getEstimatedPing() {
        return estimatedPing;
    }
    
    public Deque<LocationData> getLocationHistory() {
        return locationHistory;
    }
    
    public Deque<RotationData> getRotationHistory() {
        return rotationHistory;
    }
    
    public Deque<Long> getClickTimestamps() {
        return clickTimestamps;
    }
    
    public Deque<Long> getPacketTimestamps() {
        return packetTimestamps;
    }
    
    public Deque<Long> getAttackTimestamps() {
        return attackTimestamps;
    }
    
    public int getCPS() {
        long now = System.currentTimeMillis();
        // 1초 내 클릭 수 계산
        while (!clickTimestamps.isEmpty() && now - clickTimestamps.peekFirst() > 1000) {
            clickTimestamps.removeFirst();
        }
        return clickTimestamps.size();
    }
    
    public double getPacketsPerSecond() {
        long now = System.currentTimeMillis();
        while (!packetTimestamps.isEmpty() && now - packetTimestamps.peekFirst() > 1000) {
            packetTimestamps.removeFirst();
        }
        return packetTimestamps.size();
    }
    
    public ViolationLevel getViolationLevel(String checkName) {
        return violations.computeIfAbsent(checkName, k -> new ViolationLevel());
    }
    
    public Object getCheckData(String key) {
        return checkData.get(key);
    }
    
    public void setCheckData(String key, Object value) {
        checkData.put(key, value);
    }
    
    // === 복잡한 무브먼트 상태 getter/setter ===
    public boolean isElytraGliding() { return elytraGliding; }
    public void setElytraGliding(boolean elytraGliding) { this.elytraGliding = elytraGliding; }
    
    public boolean isInWater() { return inWater; }
    public void setInWater(boolean inWater) { this.inWater = inWater; }
    
    public boolean isInLava() { return inLava; }
    public void setInLava(boolean inLava) { this.inLava = inLava; }
    
    public boolean isInCobweb() { return inCobweb; }
    public void setInCobweb(boolean inCobweb) { this.inCobweb = inCobweb; }
    
    public boolean isOnClimbable() { return onClimbable; }
    public void setOnClimbable(boolean onClimbable) { this.onClimbable = onClimbable; }
    
    public net.minestom.server.entity.Entity getVehicle() { return vehicle; }
    public void setVehicle(net.minestom.server.entity.Entity vehicle) { this.vehicle = vehicle; }
    
    public static class LocationData {
        private final Pos position;
        private final long timestamp;
        private final double horizontalSpeed;
        private final double verticalSpeed;
        private final boolean onGround;
        
        public LocationData(Pos position, long timestamp, double horizontalSpeed, double verticalSpeed, boolean onGround) {
            this.position = position;
            this.timestamp = timestamp;
            this.horizontalSpeed = horizontalSpeed;
            this.verticalSpeed = verticalSpeed;
            this.onGround = onGround;
        }
        
        public Pos getPosition() { return position; }
        public long getTimestamp() { return timestamp; }
        public double getHorizontalSpeed() { return horizontalSpeed; }
        public double getVerticalSpeed() { return verticalSpeed; }
        public boolean isOnGround() { return onGround; }
    }
    
    public static class RotationData {
        private final float yaw;
        private final float pitch;
        private final float deltaYaw;
        private final float deltaPitch;
        private final float accelYaw;
        private final float accelPitch;
        private final float jerkYaw;
        private final float jerkPitch;
        private final long timestamp;
        
        public RotationData(float yaw, float pitch, float deltaYaw, float deltaPitch, long timestamp) {
            this(yaw, pitch, deltaYaw, deltaPitch, 0, 0, 0, 0, timestamp);
        }
        
        public RotationData(float yaw, float pitch, float deltaYaw, float deltaPitch,
                           float accelYaw, float accelPitch, float jerkYaw, float jerkPitch, long timestamp) {
            this.yaw = yaw;
            this.pitch = pitch;
            this.deltaYaw = deltaYaw;
            this.deltaPitch = deltaPitch;
            this.accelYaw = accelYaw;
            this.accelPitch = accelPitch;
            this.jerkYaw = jerkYaw;
            this.jerkPitch = jerkPitch;
            this.timestamp = timestamp;
        }
        
        public float getYaw() { return yaw; }
        public float getPitch() { return pitch; }
        public float getDeltaYaw() { return deltaYaw; }
        public float getDeltaPitch() { return deltaPitch; }
        public float getAccelYaw() { return accelYaw; }
        public float getAccelPitch() { return accelPitch; }
        public float getJerkYaw() { return jerkYaw; }
        public float getJerkPitch() { return jerkPitch; }
        public long getTimestamp() { return timestamp; }
    }
    
    public long getLastTeleportTime() {
        return (long) checkData.getOrDefault("lastTeleportTime", 0L);
    }
    
    public void setLastTeleportTime(long time) {
        checkData.put("lastTeleportTime", time);
    }
    
    public boolean isJumped() {
        return (boolean) checkData.getOrDefault("jumped", false);
    }
    
    public void setJumped(boolean jumped) {
        checkData.put("jumped", jumped);
    }
    
    public static class ViolationLevel {
        private double level;
        private long lastUpdateTime;
        
        public ViolationLevel() {
            this.level = 0;
            this.lastUpdateTime = System.currentTimeMillis();
        }
        
        public void add(double amount) {
            this.level += amount;
            this.lastUpdateTime = System.currentTimeMillis();
        }
        
        public void decay(long now) {
            long elapsed = now - lastUpdateTime;
            if (elapsed > 5000) { // 5초마다 감소
                level = Math.max(0, level - 1);
                lastUpdateTime = now;
            }
        }
        
        public double getLevel() {
            return level;
        }
    }
}
