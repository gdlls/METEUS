package org.qoneq.minestom.anticheat.util;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.collision.PhysicsUtils;
import net.minestom.server.collision.PhysicsResult;
import net.minestom.server.collision.Aerodynamics;
import net.minestom.server.collision.BoundingBox;

public class MovementSimulator {
    
    // 바닐라 상수
    private static final double GRAVITY = 0.08;
    private static final double TERMINAL_VELOCITY = 3.92;
    private static final double AIR_DRAG = 0.98;
    private static final double DEFAULT_BLOCK_SLIPPERINESS = 0.6;
    private static final double GROUND_FRICTION_MULTIPLIER = 0.91;
    private static final double DEFAULT_GROUND_FRICTION = DEFAULT_BLOCK_SLIPPERINESS * GROUND_FRICTION_MULTIPLIER;
    private static final double VANILLA_JUMP_VELOCITY = 0.42;
    private static final double VANILLA_JUMP_HEIGHT = 1.25220334025373;
    
    // 블록별 마찰 계수
    private static final double ICE_FRICTION = 0.98 * GROUND_FRICTION_MULTIPLIER;
    private static final double SLIME_BLOCK_FRICTION = 0.8 * GROUND_FRICTION_MULTIPLIER;
    private static final double SOUL_SAND_FRICTION = 0.4 * GROUND_FRICTION_MULTIPLIER;
    private static final double HONEY_BLOCK_FRICTION = 0.4 * GROUND_FRICTION_MULTIPLIER;
    private static final double MUD_FRICTION = 0.4 * GROUND_FRICTION_MULTIPLIER;
    
    public static class SimulationResult {
        public final Pos predictedPosition;
        public final double predictedHorizontalSpeed;
        public final double predictedVerticalSpeed;
        public final boolean predictedOnGround;
        
        public SimulationResult(Pos predictedPosition, double predictedHorizontalSpeed, 
                               double predictedVerticalSpeed, boolean predictedOnGround) {
            this.predictedPosition = predictedPosition;
            this.predictedHorizontalSpeed = predictedHorizontalSpeed;
            this.predictedVerticalSpeed = predictedVerticalSpeed;
            this.predictedOnGround = predictedOnGround;
        }
    }
    
    /**
     * 다음 틱의 예상 위치를 시뮬레이션합니다.
     */
    public static SimulationResult simulateNextPosition(Player player, Pos currentPos, 
                                                         double velocityX, double velocityY, double velocityZ) {
        Instance instance = player.getInstance();
        if (instance == null) {
            return new SimulationResult(currentPos, 0, 0, false);
        }
        
        Vec velocityPerTick = new Vec(velocityX, velocityY, velocityZ);
        BoundingBox boundingBox = player.getBoundingBox();
        Aerodynamics aerodynamics = player.getAerodynamics();
        
        if (velocityY < 0 && player.hasEffect(PotionEffect.SLOW_FALLING)) {
            aerodynamics = aerodynamics.withGravity(0.01);
        }
        
        boolean onGround = isOnGround(instance, currentPos.x(), currentPos.y(), currentPos.z());

        PhysicsResult physicsResult = PhysicsUtils.simulateMovement(currentPos, velocityPerTick, boundingBox,
                instance.getWorldBorder(), instance, aerodynamics, player.hasNoGravity(), player.hasPhysics(), onGround, player.isFlying(), null);

        Pos predictedPos = physicsResult.newPosition().withView(currentPos.yaw(), currentPos.pitch());
        Vec newVelocity = physicsResult.newVelocity();
        
        double predictedHorizontalSpeed = Math.sqrt(newVelocity.x() * newVelocity.x() + newVelocity.z() * newVelocity.z());
        
        return new SimulationResult(predictedPos, predictedHorizontalSpeed, newVelocity.y(), physicsResult.isOnGround());
    }
    
    /**
     * 플레이어의 신속 포션 효과를 계산합니다.
     */
    private static double getSpeedModifier(Player player) {
        if (player.hasEffect(PotionEffect.SPEED)) {
            int amplifier = player.getEffect(PotionEffect.SPEED).potion().amplifier() + 1;
            return 1.0 + (0.2 * amplifier);
        }
        if (player.hasEffect(PotionEffect.SLOWNESS)) {
            int amplifier = player.getEffect(PotionEffect.SLOWNESS).potion().amplifier() + 1;
            return 1.0 - (0.15 * amplifier);
        }
        return 1.0;
    }
    
    /**
     * 플레이어의 도약 포션 효과를 계산합니다.
     */
    private static double getJumpModifier(Player player) {
        if (player.hasEffect(PotionEffect.JUMP_BOOST)) {
            int amplifier = player.getEffect(PotionEffect.JUMP_BOOST).potion().amplifier() + 1;
            return 1.0 + (0.5 * amplifier);
        }
        return 1.0;
    }
    
    /**
     * 현재 위치의 블록 마찰을 계산합니다.
     */
    private static double calculateFriction(Instance instance, Pos pos) {
        Block blockBelow = instance.getBlock(pos.sub(0, 1, 0));
        Block blockAt = instance.getBlock(pos);
        
        // 플레이어가 서 있는 블록 확인
        if (isSlippery(blockBelow)) {
            return ICE_FRICTION;
        }
        if (blockBelow == Block.SLIME_BLOCK || blockAt == Block.SLIME_BLOCK) {
            return SLIME_BLOCK_FRICTION;
        }
        if (blockBelow == Block.SOUL_SAND || blockBelow == Block.SOUL_SOIL) {
            return SOUL_SAND_FRICTION;
        }
        if (blockBelow == Block.HONEY_BLOCK) {
            return HONEY_BLOCK_FRICTION;
        }
        if (blockBelow == Block.MUD) {
            return MUD_FRICTION;
        }
        
        return DEFAULT_GROUND_FRICTION;
    }
    
    /**
     * 블록이 미끄러운지 확인합니다.
     */
    private static boolean isSlippery(Block block) {
        return block == Block.ICE || block == Block.PACKED_ICE || 
               block == Block.BLUE_ICE || block == Block.FROSTED_ICE;
    }
    
    /**
     * 플레이어가 지면에 있는지 확인합니다.
     */
    private static boolean isOnGround(Instance instance, double x, double y, double z) {
        Block blockBelow = instance.getBlock(new Pos(x, y - 0.1, z));
        return blockBelow != Block.AIR && blockBelow.isSolid();
    }
    
    /**
     * 최대 수평 속도를 계산합니다.
     */
    public static double getMaxHorizontalSpeed(Player player, boolean sprinting) {
        double baseSpeed = player.getAttributeValue(Attribute.MOVEMENT_SPEED);
        double modifier = getSpeedModifier(player);
        
        double maxSpeed = baseSpeed * modifier;
        
        if (sprinting) {
            maxSpeed *= 1.3;
        }
        
        return maxSpeed / DEFAULT_GROUND_FRICTION;
    }
    
    /**
     * 최대 점프 높이를 계산합니다.
     */
    public static double getMaxJumpHeight(Player player) {
        if (player.hasEffect(PotionEffect.JUMP_BOOST)) {
            int amplifier = player.getEffect(PotionEffect.JUMP_BOOST).potion().amplifier() + 1;
            return calculateJumpHeight(VANILLA_JUMP_VELOCITY + 0.1 * amplifier);
        }
        return VANILLA_JUMP_HEIGHT;
    }

    private static double calculateJumpHeight(double initialVelocity) {
        double height = 0;
        double velocity = initialVelocity;
        while (velocity > 0) {
            height += velocity;
            velocity = (velocity - GRAVITY) * AIR_DRAG;
        }
        return height;
    }
    
    /**
     * 예상 낙하 거리를 계산합니다.
     */
    public static double calculateFallDistance(double initialVelocity) {
        // v^2 = u^2 + 2as
        // s = (v^2 - u^2) / 2a
        double finalVelocity = TERMINAL_VELOCITY;
        double acceleration = GRAVITY;
        return (finalVelocity * finalVelocity - initialVelocity * initialVelocity) / (2 * acceleration);
    }
}
