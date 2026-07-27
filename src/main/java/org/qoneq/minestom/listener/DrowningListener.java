package org.qoneq.minestom.listener;

import io.github.togar2.pvp.utils.FluidUtil;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.instance.block.Block;
import org.qoneq.minestom.util.BubbleColumnHandler;

import java.util.concurrent.ThreadLocalRandom;

/**
 * Player air-supply handling for the only drowning-capable entity exposed by
 * this server. The value lives in vanilla's AIR_TICKS entity metadata so the
 * client breath meter and server damage logic cannot diverge.
 */
public final class DrowningListener {
    private static final int MAX_AIR_SUPPLY = 300;
    private static final float DROWNING_DAMAGE = 2.0F;

    private DrowningListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(PlayerTickEvent.class, event -> tick(event.getPlayer()));
    }

    private static void tick(Player player) {
        if (player.isDead()) return;

        int air = player.getEntityMeta().getAirTicks();
        Block eyeBlock = eyeBlock(player);
        boolean eyeInWater = isEyeInWater(player, eyeBlock);
        boolean inBubbleColumn = BubbleColumnHandler.isBubbleColumn(eyeBlock);

        if (eyeInWater && !inBubbleColumn && !player.getGameMode().invulnerable()) {
            int oxygenBonus = (int) Math.floor(player.getAttributeValue(Attribute.OXYGEN_BONUS));
            if (oxygenBonus == 0
                    || ThreadLocalRandom.current().nextDouble() < 1.0D / (oxygenBonus + 1.0D)) {
                air--;
            }
            if (air <= -20) {
                air = 0;
                player.damage(new Damage(DamageType.DROWN, null, null, null, DROWNING_DAMAGE));
            }
        } else if (air < MAX_AIR_SUPPLY) {
            air = Math.min(air + 4, MAX_AIR_SUPPLY);
        }

        if (air != player.getEntityMeta().getAirTicks()) {
            player.getEntityMeta().setAirTicks(air);
        }
    }

    private static Block eyeBlock(Player player) {
        if (player.getInstance() == null) return Block.AIR;
        double eyeY = player.getPosition().y() + player.getEyeHeight();
        return player.getInstance().getBlock(
                (int) Math.floor(player.getPosition().x()),
                (int) Math.floor(eyeY),
                (int) Math.floor(player.getPosition().z())
        );
    }

    private static boolean isEyeInWater(Player player, Block block) {
        if (!block.compare(Block.WATER)) return false;
        double eyeY = player.getPosition().y() + player.getEyeHeight();
        return eyeY < Math.floor(eyeY) + FluidUtil.getHeight(block);
    }
}
