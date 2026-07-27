package org.qoneq.minestom.util;

import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.ItemEntity;
import net.minestom.server.item.ItemStack;
import net.minestom.server.utils.time.TimeUnit;

/**
 * ItemEntity with the vanilla 1.21.11 behaviors Minestom's generic physics loop lacks:
 * <ul>
 *   <li>landing bounce — vanilla ItemEntity.tick() inverts the post-drag vertical motion at
 *       -0.5 when on ground, so dropped items visibly pop once when they land</li>
 *   <li>LIFETIME 6000 ticks (Minestom items never despawn on their own)</li>
 *   <li>merge box inflate(0.5, 0, 0.5) instead of Minestom's 1.0 sphere</li>
 * </ul>
 * Minestom's shared loop already matches the rest (gravity 0.04 and drag 0.98 from the official
 * registry, ground friction = blockFriction x 0.98 like vanilla).
 */
public class VanillaItemEntity extends ItemEntity {
    private static final double GRAVITY = 0.04;
    private static final double VERTICAL_DRAG = 0.98;

    public VanillaItemEntity(ItemStack itemStack) {
        super(itemStack);
        scheduleRemove(6000, TimeUnit.SERVER_TICK);
        setMergeRange(0.5f);
    }

    @Override
    public void movementTick() {
        boolean wasOnGround = isOnGround();
        Vec before = getVelocity();
        super.movementTick();
        if (!wasOnGround && isOnGround() && before.y() < 0) {
            // vanilla ItemEntity.tick(): setDeltaMovement(dm.multiply(1.0, -0.5, 1.0)) while on
            // ground — reconstruct the post-gravity+drag vertical motion the collision consumed
            double landedPerTick = (before.y() / ServerFlag.SERVER_TICKS_PER_SECOND - GRAVITY) * VERTICAL_DRAG;
            setVelocity(getVelocity().withY(-0.5 * landedPerTick * ServerFlag.SERVER_TICKS_PER_SECOND));
        }
    }
}
