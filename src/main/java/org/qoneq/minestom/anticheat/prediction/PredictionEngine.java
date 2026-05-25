package org.qoneq.minestom.anticheat.prediction;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.collision.PhysicsUtils;
import net.minestom.server.collision.PhysicsResult;
import net.minestom.server.collision.Aerodynamics;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.ServerFlag;
import org.qoneq.minestom.anticheat.util.MathUtil;

import java.util.ArrayList;
import java.util.List;

/**
 * Grim 스타일 다중 입력 예측 엔진
 * 가능한 모든 입력 조합을 시뮬레이션하여 실제 이동과 비교
 */
public class PredictionEngine {
    
    // 바닐라 물리 상수
    private static final double GRAVITY = 0.08;
    private static final double TERMINAL_VELOCITY = 3.92;
    private static final double AIR_DRAG = 0.98;
    private static final double BASE_GROUND_FRICTION = 0.6 * 0.91;
    
    // 블록별 마찰
    private static final double ICE_FRICTION = 0.98 * 0.91;
    private static final double SLIME_FRICTION = 0.8 * 0.91;
    private static final double SOUL_SAND_FRICTION = 0.4 * 0.91;
    private static final double COBWEB_FRICTION = 0.05;  // 거미줄 극도 마찰
    
    // 이동 상수
    private static final double SPRINT_MULTIPLIER = 1.3;
    private static final double SNEAK_MULTIPLIER = 0.3;
    private static final double WALK_SPEED = 0.1;
    private static final double GROUND_ACCELERATION = 0.16277137;
    
    // === 복잡한 무브먼트 상수 ===
    // 물/용암 수영
    private static final double WATER_GRAVITY = 0.02;
    private static final double WATER_DRAG = 0.8;
    private static final double WATER_TERMINAL_VELOCITY = 0.3;
    private static final double LAVA_GRAVITY = 0.02;
    private static final double LAVA_DRAG = 0.5;
    private static final double SWIM_UP_SPEED = 0.4;
    
    // 엘리트라 비행
    private static final double ELYTRA_GRAVITY = 0.02;  // 낙하 감소
    private static final double ELYTRA_AIR_DRAG = 0.99;
    private static final double ELYTA_MAX_SPEED = 40.0; // m/s
    private static final double FIREWORK_ACCEL = 0.5;  // 불꽃 로켓 가속
    
    // 등반 (사다리/덩굴)
    private static final double CLIMB_SPEED = 0.2;
    private static final double CLIMB_FALL_SPEED = -0.3; // 사다리에서 아래로
    
    /**
     * 예측 결과
     */
    public static class PredictionResult {
        public final Pos predictedPosition;
        public final double horizontalOffset;
        public final double verticalOffset;
        public final double totalOffset;
        public final InputCombination bestInput;
        public final boolean onGround;
        
        public PredictionResult(Pos predictedPosition, double hOffset, double vOffset, 
                               InputCombination bestInput, boolean onGround) {
            this.predictedPosition = predictedPosition;
            this.horizontalOffset = hOffset;
            this.verticalOffset = vOffset;
            this.totalOffset = hOffset + vOffset;
            this.bestInput = bestInput;
            this.onGround = onGround;
        }
    }
    
    /**
     * 입력 조합 (키 입력 상태)
     */
    public static class InputCombination {
        public final boolean forward;
        public final boolean backward;
        public final boolean left;
        public final boolean right;
        public final boolean jump;
        public final boolean sprint;
        public final boolean sneak;
        
        public InputCombination(boolean forward, boolean backward, boolean left, 
                               boolean right, boolean jump, boolean sprint, boolean sneak) {
            this.forward = forward;
            this.backward = backward;
            this.left = left;
            this.right = right;
            this.jump = jump;
            this.sprint = sprint;
            this.sneak = sneak;
        }
        
        @Override
        public String toString() {
            StringBuilder sb = new StringBuilder();
            if (forward) sb.append("W");
            if (backward) sb.append("S");
            if (left) sb.append("A");
            if (right) sb.append("D");
            if (jump) sb.append("+JUMP");
            if (sprint) sb.append("+SPRINT");
            if (sneak) sb.append("+SNEAK");
            return sb.length() == 0 ? "NONE" : sb.toString();
        }
    }
    
    /**
     * 모든 가능한 입력 조합 생성
     * 실제로는 너무 많으므로 핵심 조합만 테스트
     */
    private static List<InputCombination> generateInputCombinations() {
        List<InputCombination> inputs = new ArrayList<>();
        
        // 정지
        inputs.add(new InputCombination(false, false, false, false, false, false, false));
        
        // 기본 방향 (8방향)
        inputs.add(new InputCombination(true, false, false, false, false, false, false));   // W
        inputs.add(new InputCombination(false, true, false, false, false, false, false));   // S
        inputs.add(new InputCombination(false, false, true, false, false, false, false)); // A
        inputs.add(new InputCombination(false, false, false, true, false, false, false)); // D
        inputs.add(new InputCombination(true, false, true, false, false, false, false));  // W+A
        inputs.add(new InputCombination(true, false, false, true, false, false, false));  // W+D
        inputs.add(new InputCombination(false, true, true, false, false, false, false));  // S+A
        inputs.add(new InputCombination(false, true, false, true, false, false, false));  // S+D
        
        // 점프
        inputs.add(new InputCombination(true, false, false, false, true, false, false));  // W+JUMP
        
        // 스프린트
        inputs.add(new InputCombination(true, false, false, false, false, true, false));  // W+SPRINT
        
        // 스니크
        inputs.add(new InputCombination(true, false, false, false, false, false, true));  // W+SNEAK
        
        return inputs;
    }
    
    /**
     * 주어진 위치와 속도로부터 다음 위치를 예측
     * 가능한 모든 입력 조합을 테스트하고 가장 작은 오프셋을 가진 결과 반환
     */
    public static PredictionResult predict(Player player, Pos currentPos, 
                                           double velX, double velY, double velZ,
                                           Pos actualNextPos) {
        Instance instance = player.getInstance();
        if (instance == null) {
            return new PredictionResult(currentPos, 0, 0, 
                new InputCombination(false, false, false, false, false, false, false), false);
        }
        
        List<InputCombination> inputs = generateInputCombinations();
        
        PredictionResult bestResult = null;
        double bestOffset = Double.MAX_VALUE;
        
        for (InputCombination input : inputs) {
            SimulationOutput sim = simulate(player, instance, currentPos, velX, velY, velZ, input);
            
            // 실제 위치와의 오프셋 계산
            double hOffset = MathUtil.getHorizontalDistance(
                sim.position.x() - actualNextPos.x(),
                sim.position.z() - actualNextPos.z()
            );
            double vOffset = Math.abs(sim.position.y() - actualNextPos.y());
            double totalOffset = hOffset + vOffset;
            
            if (totalOffset < bestOffset) {
                bestOffset = totalOffset;
                bestResult = new PredictionResult(sim.position, hOffset, vOffset, input, sim.onGround);
            }
        }
        
        return bestResult != null ? bestResult : new PredictionResult(
            currentPos, Double.MAX_VALUE, Double.MAX_VALUE, 
            new InputCombination(false, false, false, false, false, false, false), false
        );
    }
    
    /**
     * 단일 입력 조합 시뮬레이션 (복잡한 무브먼트 포함)
     */
    private static SimulationOutput simulate(Player player, Instance instance, Pos pos,
                                             double velX, double velY, double velZ,
                                             InputCombination input) {
        
        // === 플레이어 상태 확인 ===
        boolean elytraGliding = player.isFlyingWithElytra();
        boolean inWater = isInWater(instance, pos);
        boolean inLava = isInLava(instance, pos);
        boolean inCobweb = isInCobweb(instance, pos);
        boolean onClimbable = isOnClimbable(instance, pos);
        boolean onGround = isOnGround(instance, pos);
        
        // === 엘리트라 비행 물리 ===
        if (elytraGliding) {
            return simulateElytra(player, pos, velX, velY, velZ, input);
        }
        
        // === 물/용암 수영 물리 ===
        if (inWater || inLava) {
            return simulateLiquid(player, pos, velX, velY, velZ, input, inLava);
        }
        
        // === 거미줄 물리 ===
        if (inCobweb) {
            return simulateCobweb(pos, velX, velY, velZ);
        }
        
        // === 등반 물리 (사다리/덩굴) ===
        if (onClimbable) {
            return simulateClimbing(pos, velX, velY, velZ, input);
        }
        
        // === 일반 지면/공중 물리 (기존) ===
        return simulateNormal(player, instance, pos, velX, velY, velZ, input, onGround);
    }
    
    // === 개별 물리 시뮬레이션 메서드 ===
    
    private static SimulationOutput simulateElytra(Player player, Pos pos, double velX, double velY, double velZ, InputCombination input) {
        // 엘리트라 비행 물리 (간화된 모델)
        double pitch = Math.toRadians(pos.pitch());
        
        // pitch에 따른 낙하/상승
        double gravity = ELYTRA_GRAVITY * Math.cos(pitch);
        double lift = -ELYTRA_GRAVITY * Math.sin(pitch) * 0.5;
        
        velY -= gravity;
        velY += lift;
        
        // 공기 저항
        velX *= ELYTRA_AIR_DRAG;
        velY *= ELYTRA_AIR_DRAG;
        velZ *= ELYTRA_AIR_DRAG;
        
        // 불꽃 로켓 가속 (점프 키로 시뮬레이션)
        if (input.jump) {
            double yaw = Math.toRadians(pos.yaw());
            velX -= Math.sin(yaw) * FIREWORK_ACCEL;
            velZ += Math.cos(yaw) * FIREWORK_ACCEL;
            velY += FIREWORK_ACCEL;
        }
        
        // 속도 제한
        double speed = Math.sqrt(velX*velX + velY*velY + velZ*velZ);
        if (speed > ELYTA_MAX_SPEED) {
            double scale = ELYTA_MAX_SPEED / speed;
            velX *= scale;
            velY *= scale;
            velZ *= scale;
        }
        
        double newX = pos.x() + velX;
        double newY = pos.y() + velY;
        double newZ = pos.z() + velZ;
        
        Pos newPos = new Pos(newX, newY, newZ, pos.yaw(), pos.pitch());
        return new SimulationOutput(newPos, velX, velY, velZ, false);
    }
    
    private static SimulationOutput simulateLiquid(Player player, Pos pos, double velX, double velY, double velZ, InputCombination input, boolean isLava) {
        double gravity = isLava ? LAVA_GRAVITY : WATER_GRAVITY;
        double drag = isLava ? LAVA_DRAG : WATER_DRAG;
        double terminal = isLava ? 0.2 : WATER_TERMINAL_VELOCITY;
        
        // 수직 이동
        if (input.jump) {
            velY = SWIM_UP_SPEED;  // 위로 수영
        } else if (input.sneak) {
            velY = -SWIM_UP_SPEED; // 아래로 잠수
        } else {
            velY -= gravity;  // 중력
        }
        
        // 속도 제한
        if (velY > terminal) velY = terminal;
        if (velY < -terminal) velY = -terminal;
        
        // 수평 이동 (물 속에서 느림)
        double speedModifier = getSpeedModifier(player);
        double moveSpeed = WALK_SPEED * speedModifier * 0.3;  // 물에서 30% 속도
        
        double moveX = 0, moveZ = 0;
        if (input.forward) moveZ -= 1;
        if (input.backward) moveZ += 1;
        if (input.left) moveX -= 1;
        if (input.right) moveX += 1;
        
        if (moveX != 0 && moveZ != 0) {
            double len = Math.sqrt(moveX * moveX + moveZ * moveZ);
            moveX /= len;
            moveZ /= len;
        }
        
        velX += moveX * moveSpeed * 0.05;
        velZ += moveZ * moveSpeed * 0.05;
        
        // 저항
        velX *= drag;
        velZ *= drag;
        velY *= drag;
        
        double newX = pos.x() + velX;
        double newY = pos.y() + velY;
        double newZ = pos.z() + velZ;
        
        Pos newPos = new Pos(newX, newY, newZ, pos.yaw(), pos.pitch());
        return new SimulationOutput(newPos, velX, velY, velZ, false);
    }
    
    private static SimulationOutput simulateCobweb(Pos pos, double velX, double velY, double velZ) {
        // 거미줄: 극도의 마찰로 거의 멈춤
        velX *= COBWEB_FRICTION;
        velY *= COBWEB_FRICTION;
        velZ *= COBWEB_FRICTION;
        
        // 천천히 아래로 떨어짐
        velY = -0.08;
        
        double newX = pos.x() + velX;
        double newY = pos.y() + velY;
        double newZ = pos.z() + velZ;
        
        Pos newPos = new Pos(newX, newY, newZ, pos.yaw(), pos.pitch());
        return new SimulationOutput(newPos, velX, velY, velZ, false);
    }
    
    private static SimulationOutput simulateClimbing(Pos pos, double velX, double velY, double velZ, InputCombination input) {
        // 등반 중
        if (input.jump) {
            velY = CLIMB_SPEED;  // 위로
        } else if (input.sneak) {
            velY = CLIMB_FALL_SPEED;  // 아래로 (천천히)
        } else {
            // 아무 입력 없으면 멈춤
            velY = 0;
        }
        
        // 수평 이동 최소화
        velX *= 0.1;
        velZ *= 0.1;
        
        double newX = pos.x() + velX;
        double newY = pos.y() + velY;
        double newZ = pos.z() + velZ;
        
        Pos newPos = new Pos(newX, newY, newZ, pos.yaw(), pos.pitch());
        return new SimulationOutput(newPos, velX, velY, velZ, false);
    }
    
    private static SimulationOutput simulateNormal(Player player, Instance instance, Pos pos,
                                                   double velX, double velY, double velZ,
                                                   InputCombination input, boolean onGround) {
        double speedModifier = getSpeedModifier(player);
        double friction = calculateFriction(instance, pos);
        
        // 이동 방향 계산
        double moveX = 0, moveZ = 0;
        
        if (input.forward) moveZ -= 1;
        if (input.backward) moveZ += 1;
        if (input.left) moveX -= 1;
        if (input.right) moveX += 1;
        
        // 대각선 정규화
        if (moveX != 0 && moveZ != 0) {
            double len = Math.sqrt(moveX * moveX + moveZ * moveZ);
            moveX /= len;
            moveZ /= len;
        }
        
        // 이동 속도 적용
        double moveSpeed = WALK_SPEED * speedModifier;
        
        if (input.sprint && input.forward) {
            moveSpeed *= SPRINT_MULTIPLIER;
        }
        if (input.sneak) {
            moveSpeed *= SNEAK_MULTIPLIER;
        }
        
        // 입력에 의한 가속을 현재 속도(velX, velZ)에 적용 (틱당 속도로 변환 전)
        if (onGround) {
            double f = friction * 0.91;
            double acceleration = moveSpeed * (0.16277136 / (f * f * f));
            velX += moveX * acceleration;
            velZ += moveZ * acceleration;
            
            if (input.jump) {
                velY = getJumpVelocity(player);
                if (input.sprint) {
                    float yaw = pos.yaw() * ((float)Math.PI / 180F);
                    velX -= (double)(Math.sin(yaw) * 0.2F);
                    velZ += (double)(Math.cos(yaw) * 0.2F);
                }
                onGround = false;
            }
        } else {
            double airAcceleration = input.sprint ? 0.026 : 0.02;
            velX += moveX * moveSpeed * airAcceleration;
            velZ += moveZ * moveSpeed * airAcceleration;
        }

        // Minestom의 정확한 물리 엔진을 통해 이동 및 충돌 계산
        Vec velocityPerTick = new Vec(velX, velY, velZ);
        BoundingBox boundingBox = player.getBoundingBox();
        Aerodynamics aerodynamics = player.getAerodynamics();
        
        if (velY < 0 && player.hasEffect(PotionEffect.SLOW_FALLING)) {
            aerodynamics = aerodynamics.withGravity(0.01);
        }

        PhysicsResult physicsResult = PhysicsUtils.simulateMovement(pos, velocityPerTick, boundingBox,
                instance.getWorldBorder(), instance, aerodynamics, player.hasNoGravity(), player.hasPhysics(), onGround, player.isFlying(), null);

        Pos newPos = physicsResult.newPosition().withView(pos.yaw(), pos.pitch());
        Vec newVel = physicsResult.newVelocity();

        return new SimulationOutput(newPos, newVel.x(), newVel.y(), newVel.z(), physicsResult.isOnGround());
    }
    
    /**
     * 내부 시뮬레이션 출력
     */
    private static class SimulationOutput {
        final Pos position;
        final double velocityX, velocityY, velocityZ;
        final boolean onGround;
        
        SimulationOutput(Pos position, double vx, double vy, double vz, boolean onGround) {
            this.position = position;
            this.velocityX = vx;
            this.velocityY = vy;
            this.velocityZ = vz;
            this.onGround = onGround;
        }
    }
    
    // === 헬퍼 메서드 ===
    
    private static double getSpeedModifier(Player player) {
        double modifier = 1.0;
        if (player.hasEffect(PotionEffect.SPEED)) {
            int amplifier = player.getEffect(PotionEffect.SPEED).potion().amplifier() + 1;
            modifier += 0.2 * amplifier;
        }
        if (player.hasEffect(PotionEffect.SLOWNESS)) {
            int amplifier = player.getEffect(PotionEffect.SLOWNESS).potion().amplifier() + 1;
            modifier -= 0.15 * amplifier;
        }
        return Math.max(0, modifier);
    }
    
    private static double getJumpVelocity(Player player) {
        double velocity = 0.42;
        if (player.hasEffect(PotionEffect.JUMP_BOOST)) {
            int amplifier = player.getEffect(PotionEffect.JUMP_BOOST).potion().amplifier() + 1;
            velocity += 0.1 * amplifier;
        }
        return velocity;
    }
    
    private static double calculateFriction(Instance instance, Pos pos) {
        Block blockBelow = instance.getBlock(pos.sub(0, 1, 0));
        
        if (isSlippery(blockBelow)) return ICE_FRICTION;
        if (blockBelow == Block.SLIME_BLOCK) return SLIME_FRICTION;
        if (blockBelow == Block.SOUL_SAND || blockBelow == Block.SOUL_SOIL) return SOUL_SAND_FRICTION;
        
        return BASE_GROUND_FRICTION;
    }
    
    private static boolean isSlippery(Block block) {
        return block == Block.ICE || block == Block.PACKED_ICE || 
               block == Block.BLUE_ICE || block == Block.FROSTED_ICE;
    }
    
    private static boolean isOnGround(Instance instance, Pos pos) {
        Block blockBelow = instance.getBlock(new Pos(pos.x(), pos.y() - 0.1, pos.z()));
        return blockBelow != Block.AIR && blockBelow.isSolid();
    }
    
    private static boolean isInWater(Instance instance, Pos pos) {
        Block blockAt = instance.getBlock(pos);
        return blockAt == Block.WATER || blockAt == Block.BUBBLE_COLUMN;
    }
    
    private static boolean isInLava(Instance instance, Pos pos) {
        Block blockAt = instance.getBlock(pos);
        return blockAt == Block.LAVA;
    }
    
    private static boolean isInCobweb(Instance instance, Pos pos) {
        Block blockAt = instance.getBlock(pos);
        return blockAt == Block.COBWEB;
    }
    
    private static boolean isOnClimbable(Instance instance, Pos pos) {
        Block blockAt = instance.getBlock(pos);
        Block blockBelow = instance.getBlock(pos.sub(0, 1, 0));
        return isClimbable(blockAt) || isClimbable(blockBelow);
    }
    
    private static boolean isClimbable(Block block) {
        return block == Block.LADDER || 
               block == Block.VINE || 
               block == Block.TWISTING_VINES || 
               block == Block.TWISTING_VINES_PLANT ||
               block == Block.WEEPING_VINES ||
               block == Block.WEEPING_VINES_PLANT ||
               block == Block.SCAFFOLDING;
    }
    
    /**
     * 최대 허용 오프셋 계산 (정밀 물리 엔진 기반)
     */
    public static double getMaxAllowedOffset(int ping) {
        // 물리 엔진이 완벽하게 동기화되므로 허용치를 극단적으로 낮춤
        return 0.005 + (ping / 50.0) * 0.002;
    }
}
