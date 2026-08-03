package org.qoneq.minestom.listener;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import net.minestom.server.coordinate.BlockVec;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerPacketEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.network.packet.client.play.ClientPlayerActionPacket;
import net.minestom.server.network.packet.server.play.AcknowledgeBlockChangePacket;
import net.minestom.server.network.packet.server.play.BlockChangePacket;
import net.minestom.server.tag.Tag;
import net.minestom.server.utils.block.BlockBreakCalculation;

/** Server-authoritative timing for survival mining in buildable combat instances. */
public final class MiningAuthorityListener {
    private static final Tag<Boolean> CAN_BUILD = Tag.Boolean("can_build");
    private static final Map<UUID, MiningSession> SESSIONS = new ConcurrentHashMap<>();
    private static final Map<UUID, Long> LAST_BREAK = new ConcurrentHashMap<>();

    private record MiningSession(Instance instance, BlockVec position, int stateId,
                                 long startTick, int requiredTicks) {
    }

    private MiningAuthorityListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(PlayerPacketEvent.class, event -> {
            if (!(event.getPacket() instanceof ClientPlayerActionPacket packet)) return;
            Player player = event.getPlayer();
            Instance instance = player.getInstance();
            if (instance == null || !Boolean.TRUE.equals(instance.getTag(CAN_BUILD))) return;

            UUID uuid = player.getUuid();
            BlockVec position = new BlockVec(packet.blockPosition());
            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(player)) {
                SESSIONS.remove(uuid);
                if (packet.status() == ClientPlayerActionPacket.Status.STARTED_DIGGING
                        || packet.status() == ClientPlayerActionPacket.Status.FINISHED_DIGGING) {
                    event.setCancelled(true);
                    player.sendPacket(new AcknowledgeBlockChangePacket(packet.sequence()));
                    if (instance.isChunkLoaded(position)) {
                        player.sendPacket(new BlockChangePacket(position, instance.getBlock(position)));
                    }
                }
                return;
            }
            switch (packet.status()) {
                case STARTED_DIGGING -> {
                    long lastBreak = LAST_BREAK.getOrDefault(uuid, 0L);
                    if (player.getAliveTicks() - lastBreak < 5) {
                        event.setCancelled(true);
                        player.sendPacket(new AcknowledgeBlockChangePacket(packet.sequence()));
                        if (instance.isChunkLoaded(position)) {
                            player.sendPacket(new BlockChangePacket(position, instance.getBlock(position)));
                        }
                    } else {
                        start(player, instance, position);
                    }
                }
                case CANCELLED_DIGGING -> SESSIONS.computeIfPresent(uuid,
                        (ignored, session) -> session.instance == instance && session.position.equals(position)
                                ? null : session);
                case FINISHED_DIGGING -> {
                    MiningSession session = SESSIONS.remove(uuid);
                    if (!canFinish(player, instance, position, session)) {
                        event.setCancelled(true);
                        player.sendPacket(new AcknowledgeBlockChangePacket(packet.sequence()));
                        if (instance.isChunkLoaded(position)) {
                            player.sendPacket(new BlockChangePacket(position, instance.getBlock(position)));
                        }
                    } else {
                        LAST_BREAK.put(uuid, player.getAliveTicks());
                    }
                }
                default -> {
                }
            }
        });
    }

    private static void start(Player player, Instance instance, BlockVec position) {
        if (!instance.isChunkLoaded(position) || !withinBlockReach(player, position)) {
            SESSIONS.remove(player.getUuid());
            return;
        }
        Block block = instance.getBlock(position);
        int requiredTicks = BlockBreakCalculation.breakTicks(block, player);
        SESSIONS.put(player.getUuid(), new MiningSession(instance, position, block.stateId(),
                player.getAliveTicks(), requiredTicks));
    }

    private static boolean canFinish(Player player, Instance instance, BlockVec position,
            MiningSession session) {
        if (!instance.isChunkLoaded(position) || session == null || session.instance != instance || !session.position.equals(position)
                || !withinBlockReach(player, position)) return false;
        Block current = instance.getBlock(position);
        if (current.stateId() != session.stateId || session.requiredTicks < 0) return false;

        int currentTicks = BlockBreakCalculation.breakTicks(current, player);
        if (currentTicks < 0) return false;
        int required = Math.max(session.requiredTicks, currentTicks);
        return !isEarly(session.startTick, player.getAliveTicks(), required);
    }

    static boolean isEarly(long startTick, long finishTick, int requiredTicks) {
        if (requiredTicks <= 0) return false;
        long elapsed = Math.max(0L, finishTick - startTick);
        // Packet processing can straddle the tick boundary used by the client; one tick of tolerance
        // avoids rejecting an honest exact-boundary finish without making slow blocks exploitable.
        return elapsed + 1L < requiredTicks;
    }

    static boolean withinBlockReach(Player player, BlockVec block) {
        net.minestom.server.coordinate.Pos eye = player.getPosition().add(0, player.getEyeHeight(), 0);
        double x = Math.clamp(eye.x(), block.blockX(), block.blockX() + 1.0);
        double y = Math.clamp(eye.y(), block.blockY(), block.blockY() + 1.0);
        double z = Math.clamp(eye.z(), block.blockZ(), block.blockZ() + 1.0);
        double dx = eye.x() - x;
        double dy = eye.y() - y;
        double dz = eye.z() - z;
        double reach = player.getAttributeValue(net.minestom.server.entity.attribute.Attribute.BLOCK_INTERACTION_RANGE);
        return dx * dx + dy * dy + dz * dz <= reach * reach;
    }

    public static void clear(UUID playerUuid) {
        if (playerUuid != null) {
            SESSIONS.remove(playerUuid);
            LAST_BREAK.remove(playerUuid);
        }
    }
}
