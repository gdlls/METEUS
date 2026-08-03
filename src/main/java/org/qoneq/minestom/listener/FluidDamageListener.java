package org.qoneq.minestom.listener;

import io.github.togar2.pvp.player.VanillaPlayerRules;
import io.github.togar2.pvp.utils.FluidUtil;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityTickEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

/**
 * Vanilla 1.21.11 fire, lava and hot-floor contact for reachable living
 * entities. Contact damage is offered every tick; the shared vanilla damage
 * cooldown decides whether that tick can actually hurt.
 */
public final class FluidDamageListener {
    private static final float LAVA_DAMAGE = 4.0F;
    private static final float FIRE_DAMAGE = 1.0F;
    private static final float SOUL_FIRE_DAMAGE = 2.0F;
    private static final float MAGMA_DAMAGE = 1.0F;
    private static final int LAVA_FIRE_TICKS = 15 * 20;
    private static final int FIRE_BLOCK_TICKS = 8 * 20;

    private FluidDamageListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(EntityTickEvent.class, event -> {
            if (!(event.getEntity() instanceof LivingEntity entity) || entity.isDead()) return;

            boolean inLava = isTouching(entity, Block.LAVA);
            Block fire = touchingFire(entity);

            // Entity.baseTick applies this before inside-block effects. The
            // Minestom tick already decremented once before EntityTickEvent.
            int fireTicks = entity.getFireTicks();
            if (fireTicks > 0 && !inLava && (fireTicks + 1) % 20 == 0) {
                entity.damage(new Damage(DamageType.ON_FIRE, null, null, null, FIRE_DAMAGE));
            }

            if (inLava) {
                igniteAtLeast(entity, LAVA_FIRE_TICKS);
                entity.damage(new Damage(DamageType.LAVA, null, null, null, LAVA_DAMAGE));
            } else if (fire != null) {
                igniteAtLeast(entity, FIRE_BLOCK_TICKS);
                float amount = fire.compare(Block.SOUL_FIRE) ? SOUL_FIRE_DAMAGE : FIRE_DAMAGE;
                entity.damage(new Damage(DamageType.IN_FIRE, null, null, null, amount));
            }

            if (isStandingOnMagma(entity) && !entity.isSneaking()) {
                entity.damage(new Damage(DamageType.HOT_FLOOR, null, null, null, MAGMA_DAMAGE));
            }
        });
    }

    private static void igniteAtLeast(LivingEntity entity, int ticks) {
        int requested = entity instanceof Player player
                ? VanillaPlayerRules.getAppliedFireTicks(ticks, player.getGameMode().invulnerable())
                : ticks;
        if (entity.getFireTicks() < requested) entity.setFireTicks(requested);
    }

    private static Block touchingFire(LivingEntity entity) {
        if (isTouching(entity, Block.SOUL_FIRE)) return Block.SOUL_FIRE;
        return isTouching(entity, Block.FIRE) ? Block.FIRE : null;
    }

    private static boolean isTouching(LivingEntity entity, Block material) {
        Instance instance = entity.getInstance();
        if (instance == null) return false;

        var box = entity.getBoundingBox();
        var pos = entity.getPosition();
        double epsilon = 1.0E-7D;
        int minX = (int) Math.floor(pos.x() + box.minX() + epsilon);
        int maxX = (int) Math.floor(pos.x() + box.maxX() - epsilon);
        int minY = (int) Math.floor(pos.y() + box.minY() + epsilon);
        int maxY = (int) Math.floor(pos.y() + box.maxY() - epsilon);
        int minZ = (int) Math.floor(pos.z() + box.minZ() + epsilon);
        int maxZ = (int) Math.floor(pos.z() + box.maxZ() - epsilon);
        for (int x = minX; x <= maxX; x++) {
            for (int y = minY; y <= maxY; y++) {
                for (int z = minZ; z <= maxZ; z++) {
                    if (!instance.isChunkLoaded(x >> 4, z >> 4)) continue;
                    Block block = instance.getBlock(x, y, z);
                    if (!block.compare(material)) continue;
                    if (!material.compare(Block.LAVA)
                            || pos.y() + box.minY() < y + FluidUtil.getHeight(block)) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    private static boolean isStandingOnMagma(LivingEntity entity) {
        if (!entity.isOnGround() || entity.getInstance() == null) return false;
        if (hasFrostWalker(entity)) return false;
        var pos = entity.getPosition();
        return entity.getInstance().getBlock(
                pos.blockX(),
                (int) Math.floor(pos.y() - 1.0E-5D),
                pos.blockZ()
        ).compare(Block.MAGMA_BLOCK);
    }

    private static boolean hasFrostWalker(LivingEntity entity) {
        net.minestom.server.item.ItemStack boots = entity.getEquipment(net.minestom.server.entity.EquipmentSlot.BOOTS);
        if (boots.isAir()) return false;
        net.minestom.server.item.component.EnchantmentList ench = boots.get(net.minestom.server.component.DataComponents.ENCHANTMENTS);
        return ench != null && ench.level(net.minestom.server.registry.RegistryKey.unsafeOf("minecraft:frost_walker")) > 0;
    }
}
