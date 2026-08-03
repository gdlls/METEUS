package org.qoneq.minestom.listener;

import io.github.togar2.pvp.entity.projectile.AbstractArrow;
import io.github.togar2.pvp.entity.projectile.CustomEntityProjectile;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;
import io.github.togar2.pvp.utils.FluidUtil;
import net.minestom.server.collision.BoundingBox;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.ExperienceOrb;
import net.minestom.server.entity.ItemEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityTickEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;
import org.qoneq.minestom.util.FluidFlowVectorCalculator;

import java.util.Random;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Fluid motion for the non-player entities this server can actually spawn:
 * combat projectiles, drops, experience orbs, primed TNT, end crystals,
 * endermites and the invisible /sit armor stand. Player fluid motion remains
 * client-authored, as in the vanilla protocol.
 */
public final class FluidPhysicsListener {
    private static final BoundingBox FULL_BLOCK_BOX =
            new BoundingBox(Vec.ZERO, new Vec(1.0D, 1.0D, 1.0D));

    private static final double WATER_PUSH_FACTOR = 0.014D;
    private static final double LAVA_PUSH_FACTOR = 0.0023333333333333335D;
    private static final double SHALLOW_PUSH_DEPTH = 0.4D;
    private static final double SLOW_VELOCITY_THRESHOLD = 0.003D;
    private static final double MIN_PUSH = 0.0045000000000000005D;

    private static final double ITEM_SUBMERGED_THRESHOLD = 0.10000000149011612D;
    private static final double ITEM_WATER_FACTOR = 0.9900000095367432D;
    private static final double ITEM_LAVA_FACTOR = 0.949999988079071D;
    private static final double ITEM_RISE_CAP = 0.05999999865889549D;
    private static final double ITEM_RISE_STEP = 5.0E-4D;

    private static final double ORB_WATER_FACTOR = 0.9900000095367432D;
    private static final double ORB_WATER_RISE_CAP = 0.05999999865889549D;
    private static final double ORB_WATER_RISE_STEP = 5.000000237487257E-4D;
    private static final double ORB_LAVA_HORIZONTAL = 0.20000000298023224D;
    private static final double ORB_LAVA_VERTICAL = 0.20000000298023224D;

    private static final double BUBBLE_UP_INSIDE_ACCELERATION = 0.06D;
    private static final double BUBBLE_UP_ABOVE_ACCELERATION = 0.1D;
    private static final double BUBBLE_DOWN_ACCELERATION = -0.03D;
    private static final double BUBBLE_UP_INSIDE_LIMIT = 0.7D;
    private static final double BUBBLE_UP_ABOVE_LIMIT = 1.8D;
    private static final double BUBBLE_DOWN_INSIDE_LIMIT = -0.3D;
    private static final double BUBBLE_DOWN_ABOVE_LIMIT = -0.9D;

    private FluidPhysicsListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(EntityTickEvent.class, event -> {
            Entity entity = event.getEntity();
            if (!(entity instanceof Player) && entity.getEntityType() != EntityType.END_CRYSTAL) {
                if (entity.hasNoGravity()) return;
                tick(entity);
            }
        });
    }

    private static void tick(Entity entity) {
        Instance instance = entity.getInstance();
        if (instance == null) return;

        Point position = entity.getPosition();
        BoundingBox box = entity.getBoundingBox();
        double minX = position.x() - box.width() / 2.0D + 0.001D;
        double maxX = position.x() + box.width() / 2.0D - 0.001D;
        double minY = position.y() + 0.001D;
        double maxY = position.y() + box.height() - 0.001D;
        double minZ = position.z() - box.depth() / 2.0D + 0.001D;
        double maxZ = position.z() + box.depth() / 2.0D - 0.001D;

        Vec waterFlow = Vec.ZERO;
        Vec lavaFlow = Vec.ZERO;
        int waterSamples = 0;
        int lavaSamples = 0;
        double waterDepth = 0.0D;
        double lavaDepth = 0.0D;
        Bubble bubble = null;

        for (int x = (int) Math.floor(minX); x < (int) Math.ceil(maxX); x++) {
            for (int y = (int) Math.floor(minY); y < (int) Math.ceil(maxY); y++) {
                for (int z = (int) Math.floor(minZ); z < (int) Math.ceil(maxZ); z++) {
                    if (!instance.isChunkLoaded(x >> 4, z >> 4)) continue;
                    Block block = instance.getBlock(x, y, z);
                    boolean bubbleColumn = block.compare(Block.BUBBLE_COLUMN);
                    if (bubbleColumn) {
                        Bubble candidate = new Bubble(
                                isOpenAbove(instance, x, y, z),
                                "true".equals(block.getProperty("drag")),
                                x, y, z
                        );
                        if (bubble == null || candidate.above() && !bubble.above()) bubble = candidate;
                    }

                    if (block.compare(Block.WATER) || bubbleColumn) {
                        double top = y + (bubbleColumn ? 1.0D : FluidUtil.getHeight(block));
                        if (top >= minY) {
                            double depth = top - minY;
                            waterDepth = Math.max(waterDepth, depth);
                            Vec flow = bubbleColumn ? Vec.ZERO
                                    : FluidFlowVectorCalculator.getFlowVector(instance, x, y, z, block, false);
                            waterFlow = waterFlow.add(depth < SHALLOW_PUSH_DEPTH ? flow.mul(depth) : flow);
                            waterSamples++;
                        }
                    } else if (block.compare(Block.LAVA)) {
                        double top = y + FluidUtil.getHeight(block);
                        if (top >= minY) {
                            double depth = top - minY;
                            lavaDepth = Math.max(lavaDepth, depth);
                            Vec flow = FluidFlowVectorCalculator.getFlowVector(instance, x, y, z, block, true);
                            lavaFlow = lavaFlow.add(depth < SHALLOW_PUSH_DEPTH ? flow.mul(depth) : flow);
                            lavaSamples++;
                        }
                    }
                }
            }
        }

        if (waterDepth <= 0.0D && lavaDepth <= 0.0D) return;

        Vec original = entity.getVelocity();
        Vec velocity = original;
        boolean orb = entity instanceof ExperienceOrb;
        boolean orbInLava = orb && instance.getBlock(position.blockX(), position.blockY(), position.blockZ())
                .compare(Block.LAVA);

        if (!orbInLava && isPushedByFluid(entity)) {
            if (waterFlow.lengthSquared() > 0.0D) {
                velocity = applyPush(velocity, waterFlow, waterSamples, WATER_PUSH_FACTOR, waterDepth);
            }
            if (lavaFlow.lengthSquared() > 0.0D) {
                velocity = applyPush(velocity, lavaFlow, lavaSamples, LAVA_PUSH_FACTOR, lavaDepth);
            }
        }

        if (bubble != null) {
            velocity = bubble.above()
                    ? applyAboveBubble(velocity, bubble.dragDown())
                    : applyInsideBubble(velocity, bubble.dragDown());
            if (bubble.above()) {
                sendSplashParticles(entity, bubble.x(), bubble.y(), bubble.z(), ThreadLocalRandom.current());
            } else {
                entity.setTag(VanillaFallFeature.FALL_DISTANCE, 0.0D);
            }
        }

        if (orbInLava) {
            velocity = orbLavaVelocity(ThreadLocalRandom.current());
        } else if (entity instanceof ItemEntity) {
            if (waterDepth > ITEM_SUBMERGED_THRESHOLD) {
                velocity = itemFluidVelocity(velocity, ITEM_WATER_FACTOR);
            } else if (lavaDepth > ITEM_SUBMERGED_THRESHOLD) {
                velocity = itemFluidVelocity(velocity, ITEM_LAVA_FACTOR);
            }
        } else if (orb && waterDepth > 0.0D) {
            velocity = orbWaterVelocity(velocity);
        } else if (!(entity instanceof CustomEntityProjectile)) {
            double drag = lavaDepth > 0.0D ? 0.5D : 0.8D;
            velocity = velocity.mul(drag, drag, drag);
        }

        if (!velocity.equals(original)) entity.setVelocity(velocity);
    }

    private static boolean isPushedByFluid(Entity entity) {
        return !(entity instanceof AbstractArrow arrow && arrow.isStuck());
    }

    private static Vec applyPush(Vec velocity, Vec totalFlow, int samples, double factor, double maxDepth) {
        Vec push = samples == 0 ? totalFlow : totalFlow.mul(1.0D / samples);
        if (push.lengthSquared() == 0.0D) return velocity;
        push = push.normalize();
        double scalar = factor * 20.0D;
        if (maxDepth < SHALLOW_PUSH_DEPTH) {
            scalar *= maxDepth;
        }
        push = push.mul(scalar);
        if (Math.abs(velocity.x()) < SLOW_VELOCITY_THRESHOLD * 20.0D
                && Math.abs(velocity.z()) < SLOW_VELOCITY_THRESHOLD * 20.0D
                && push.length() < MIN_PUSH * 20.0D) {
            push = push.normalize().mul(MIN_PUSH * 20.0D);
        }
        return velocity.add(push);
    }

    private static Vec itemFluidVelocity(Vec velocity, double factor) {
        double riseCap = ITEM_RISE_CAP * 20.0D;
        double rise = (velocity.y() * factor) < riseCap ? ITEM_RISE_STEP * 20.0D : 0.0D;
        return new Vec(velocity.x() * factor, (velocity.y() * factor) + rise, velocity.z() * factor);
    }

    private static Vec orbWaterVelocity(Vec velocity) {
        return new Vec(
                velocity.x() * ORB_WATER_FACTOR,
                Math.min((velocity.y() * ORB_WATER_FACTOR) + ORB_WATER_RISE_STEP * 20.0D, ORB_WATER_RISE_CAP * 20.0D),
                velocity.z() * ORB_WATER_FACTOR
        );
    }

    private static Vec orbLavaVelocity(Random random) {
        double horizontal = ORB_LAVA_HORIZONTAL * 20.0D;
        return new Vec(
                (random.nextFloat() - random.nextFloat()) * horizontal,
                ORB_LAVA_VERTICAL * 20.0D,
                (random.nextFloat() - random.nextFloat()) * horizontal
        );
    }

    private static Vec applyAboveBubble(Vec velocity, boolean down) {
        double y = down
                ? Math.max(BUBBLE_DOWN_ABOVE_LIMIT * 20.0D,
                velocity.y() + BUBBLE_DOWN_ACCELERATION * 20.0D)
                : Math.min(BUBBLE_UP_ABOVE_LIMIT * 20.0D,
                velocity.y() + BUBBLE_UP_ABOVE_ACCELERATION * 20.0D);
        return velocity.withY(y);
    }

    private static Vec applyInsideBubble(Vec velocity, boolean down) {
        double y = down
                ? Math.max(BUBBLE_DOWN_INSIDE_LIMIT * 20.0D,
                velocity.y() + BUBBLE_DOWN_ACCELERATION * 20.0D)
                : Math.min(BUBBLE_UP_INSIDE_LIMIT * 20.0D,
                velocity.y() + BUBBLE_UP_INSIDE_ACCELERATION * 20.0D);
        return velocity.withY(y);
    }

    private static boolean isOpenAbove(Instance instance, int x, int y, int z) {
        Block above = instance.getBlock(x, y + 1, z);
        return !above.registry().collisionShape().intersectBox(Vec.ZERO, FULL_BLOCK_BOX)
                && !above.compare(Block.WATER)
                && !above.compare(Block.LAVA)
                && !above.compare(Block.BUBBLE_COLUMN);
    }

    private static void sendSplashParticles(Entity entity, int x, int y, int z, Random random) {
        for (int i = 0; i < 2; i++) {
            entity.sendPacketToViewers(new ParticlePacket(
                    Particle.SPLASH, false, false,
                    x + random.nextDouble(), y + 1.0D, z + random.nextDouble(),
                    0.0F, 0.0F, 0.0F, 1.0F, 1
            ));
        }
    }

    private record Bubble(boolean above, boolean dragDown, int x, int y, int z) {
    }
}
