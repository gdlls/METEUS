package org.qoneq.minestom.listener;

import net.minestom.server.coordinate.BlockVec;
import net.minestom.server.coordinate.Point;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerPacketEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.network.packet.client.play.ClientPlayerBlockPlacementPacket;
import net.minestom.server.network.packet.server.play.AcknowledgeBlockChangePacket;
import net.minestom.server.network.packet.server.play.BlockChangePacket;
import net.minestom.server.tag.Tag;

/** Rejects forged use-on-block coordinates before Minestom's placement listener mutates the world. */
public final class PlacementAuthorityListener {
    private static final Tag<Boolean> CAN_BUILD = Tag.Boolean("can_build");

    private PlacementAuthorityListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(PlayerPacketEvent.class, event -> {
            if (!(event.getPacket() instanceof ClientPlayerBlockPlacementPacket packet)) return;
            Player player = event.getPlayer();
            Instance instance = player.getInstance();
            if (instance == null || !Boolean.TRUE.equals(instance.getTag(CAN_BUILD))) return;

            BlockVec clicked = new BlockVec(packet.blockPosition());
            boolean valid = !org.qoneq.minestom.manager.CountdownManager.isCountdowning(player)
                    && !packet.hitWorldBorder()
                    && validCursor(packet.cursorPositionX(), packet.cursorPositionY(), packet.cursorPositionZ())
                    && withinBlockReach(player, clicked)
                    && instance.getWorldBorder().inBounds(clicked)
                    && instance.isChunkLoaded(clicked);
            if (valid) return;

            event.setCancelled(true);
            player.sendPacket(new AcknowledgeBlockChangePacket(packet.sequence()));
            if (instance.isChunkLoaded(clicked)) {
                player.sendPacket(new BlockChangePacket(clicked, instance.getBlock(clicked)));
                Point adjacent = clicked.relative(packet.blockFace());
                if (instance.isChunkLoaded(adjacent)) {
                    player.sendPacket(new BlockChangePacket(adjacent, instance.getBlock(adjacent)));
                }
            }
            player.getInventory().update();
        });
    }

    static boolean validCursor(float x, float y, float z) {
        return Float.isFinite(x) && Float.isFinite(y) && Float.isFinite(z)
                && x >= 0.0F && x <= 1.0F
                && y >= 0.0F && y <= 1.0F
                && z >= 0.0F && z <= 1.0F;
    }

    static boolean withinBlockReach(Player player, BlockVec block) {
        net.minestom.server.coordinate.Pos eye = player.getPosition().add(0, player.getEyeHeight(), 0);
        double x = Math.clamp(eye.x(), block.blockX(), block.blockX() + 1.0);
        double y = Math.clamp(eye.y(), block.blockY(), block.blockY() + 1.0);
        double z = Math.clamp(eye.z(), block.blockZ(), block.blockZ() + 1.0);
        double dx = eye.x() - x;
        double dy = eye.y() - y;
        double dz = eye.z() - z;
        double reach = player.getAttributeValue(Attribute.BLOCK_INTERACTION_RANGE);
        return dx * dx + dy * dy + dz * dz <= reach * reach;
    }
}
