package org.qoneq.minestom.anticheat;

import io.github.togar2.pvp.events.EntityKnockbackEvent;
import io.github.togar2.pvp.events.ExplosionEvent;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.entity.EntityTeleportEvent;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.event.player.PlayerPacketEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerTickEndEvent;
import net.minestom.server.network.packet.client.play.ClientPlayerPositionAndRotationPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerPositionPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerRotationPacket;
import org.qoneq.minestom.config.Config;
import org.qoneq.minestom.manager.OpManager;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * A deliberately conservative, server-authoritative movement guard.
 *
 * <p>This is not a client-physics predictor. A predictor which does not model every
 * 1.21.11 collision, effect, impulse and packet timing rule produces false positives
 * in exactly the high-motion PvP situations this server supports. The guard therefore
 * enforces only protocol invariants and Minecraft's broad "moved too quickly" limit.
 * Ordinary anomalies are corrected, never converted into accumulated kick points.</p>
 */
public final class MinestomAntiCheatManager {
    private static final int SPAWN_GRACE_TICKS = 40;
    private static final int TELEPORT_GRACE_TICKS = 20;
    private static final int IMPULSE_GRACE_TICKS = 20;
    private static final int MAX_MOVEMENT_PACKETS_PER_TICK = 200;
    private static final long STALLED_TICK_NANOS = 150_000_000L;
    private static final long ALERT_COOLDOWN_NANOS = 5_000_000_000L;

    // Vanilla 1.21.11 compares squared displacement minus squared velocity against
    // 100 per packet (300 while fall-flying). These are intentionally not squared.
    private static final double NORMAL_MOVE_ALLOWANCE = 100.0;
    private static final double ELYTRA_MOVE_ALLOWANCE = 300.0;

    private final OpManager opManager;
    private final Map<UUID, MovementState> states = new ConcurrentHashMap<>();
    private final boolean enabled;

    public MinestomAntiCheatManager(Config config, OpManager opManager) {
        this.opManager = opManager;
        this.enabled = config.getBoolean("anticheat.enabled", false);

        if (!enabled) {
            System.out.println("[AntiCheat] Disabled by configuration.");
            return;
        }

        registerEvents(MinecraftServer.getGlobalEventHandler());
        System.out.println("[AntiCheat] Conservative 1.21.11 movement guard enabled.");
    }

    private void registerEvents(GlobalEventHandler events) {
        events.addListener(PlayerSpawnEvent.class, event -> {
            Player player = event.getPlayer();
            MovementState state = state(player);
            state.resetTick(player.getPosition(), SPAWN_GRACE_TICKS);
        });

        events.addListener(EntityTeleportEvent.class, event -> {
            if (event.getEntity() instanceof Player player) {
                MovementState state = state(player);
                state.resetTick(event.getNewPosition(), TELEPORT_GRACE_TICKS);
            }
        });

        events.addListener(EntityKnockbackEvent.class, event -> {
            if (event.getEntity() instanceof Player player) {
                state(player).grantGrace(IMPULSE_GRACE_TICKS);
            }
        });

        events.addListener(ExplosionEvent.class, event -> {
            for (var entity : event.getAffectedEntities()) {
                if (entity instanceof Player player) {
                    state(player).grantGrace(IMPULSE_GRACE_TICKS);
                }
            }
        });

        events.addListener(PlayerPacketEvent.class, this::handlePacket);

        events.addListener(PlayerTickEndEvent.class, event -> {
            Player player = event.getPlayer();
            MovementState state = states.get(player.getUuid());
            if (state != null) {
                state.endTick(player.getPosition());
            }
        });

        events.addListener(PlayerDisconnectEvent.class,
                event -> states.remove(event.getPlayer().getUuid()));
    }

    private void handlePacket(PlayerPacketEvent event) {
        Player player = event.getPlayer();
        PacketMovement movement = movement(event, player);
        if (movement == null) return;

        if (!movement.hasFiniteValues()) {
            event.setCancelled(true);
            alert(player, state(player), "InvalidMovement",
                    "non-finite coordinate or rotation");
            player.kick(Component.translatable("multiplayer.disconnect.invalid_player_movement"));
            return;
        }

        if (!movement.hasPosition() || !shouldCheckMovement(player)) return;

        MovementState state = state(player);
        state.ensureAnchor(player.getPosition());
        int packetCount = ++state.movementPacketsThisTick;

        // Excess packets are dropped for resource safety, but never contribute to a
        // kick. Legitimate latency bursts recover automatically on the next tick.
        if (packetCount > MAX_MOVEMENT_PACKETS_PER_TICK) {
            event.setCancelled(true);
            alert(player, state, "PacketFlood",
                    packetCount + " movement packets in one server tick");
            return;
        }

        if (state.graceTicks > 0
                || player.getVehicle() != null
                || player.getLastSentTeleportId() != player.getLastReceivedTeleportId()
                || System.nanoTime() - state.lastServerTickNanos > STALLED_TICK_NANOS) {
            return;
        }

        Pos anchor = state.tickAnchor;
        Point target = movement.position();
        double dx = target.x() - anchor.x();
        double dy = target.y() - anchor.y();
        double dz = target.z() - anchor.z();
        double movedSquared = dx * dx + dy * dy + dz * dz;
        double velocitySquared = player.getVelocity().lengthSquared();

        // Unlike vanilla's log-spam clamp after five packets, retaining the actual
        // packet count avoids punishing a client whose queued packets arrive together.
        double perPacket = player.isFlyingWithElytra()
                ? ELYTRA_MOVE_ALLOWANCE
                : NORMAL_MOVE_ALLOWANCE;
        double allowance = perPacket * Math.max(1, packetCount);

        if (movedSquared - velocitySquared <= allowance) return;

        event.setCancelled(true);
        state.grantGrace(TELEPORT_GRACE_TICKS);
        alert(player, state, "MovedTooQuickly",
                String.format("delta=(%.3f, %.3f, %.3f), packets=%d",
                        dx, dy, dz, packetCount));

        // The packet event runs before Minestom's position listener. Re-sending the
        // current authoritative position gives the client an explicit correction.
        player.teleport(player.getPosition());
    }

    private PacketMovement movement(PlayerPacketEvent event, Player player) {
        if (event.getPacket() instanceof ClientPlayerPositionAndRotationPacket packet) {
            Pos pos = packet.position();
            return new PacketMovement(pos, pos.yaw(), pos.pitch(), true);
        }
        if (event.getPacket() instanceof ClientPlayerPositionPacket packet) {
            return new PacketMovement(packet.position(),
                    player.getPosition().yaw(), player.getPosition().pitch(), true);
        }
        if (event.getPacket() instanceof ClientPlayerRotationPacket packet) {
            return new PacketMovement(player.getPosition(),
                    packet.yaw(), packet.pitch(), false);
        }
        return null;
    }

    private boolean shouldCheckMovement(Player player) {
        if (player.getGameMode() == GameMode.CREATIVE
                || player.getGameMode() == GameMode.SPECTATOR
                || player.isAllowFlying()
                || player.isFlying()) {
            return false;
        }
        return !opManager.isOp(player);
    }

    private MovementState state(Player player) {
        return states.computeIfAbsent(player.getUuid(),
                ignored -> new MovementState(player.getPosition()));
    }

    private void alert(Player player, MovementState state, String reason, String detail) {
        long now = System.nanoTime();
        if (now - state.lastAlertNanos < ALERT_COOLDOWN_NANOS) return;
        state.lastAlertNanos = now;

        Component message = Component.text("[AntiCheat] ", NamedTextColor.RED)
                .append(Component.text(player.getUsername(), NamedTextColor.YELLOW))
                .append(Component.text(" " + reason, NamedTextColor.RED))
                .append(Component.text(" — " + detail, NamedTextColor.GRAY));

        MinecraftServer.getConnectionManager().getOnlinePlayers().stream()
                .filter(opManager::isOp)
                .forEach(operator -> operator.sendMessage(message));
        System.out.println("[AntiCheat] " + player.getUsername() + " "
                + reason + " - " + detail);
    }

    public boolean isEnabled() {
        return enabled;
    }

    private record PacketMovement(Point position, float yaw, float pitch,
                                  boolean hasPosition) {
        boolean hasFiniteValues() {
            return Double.isFinite(position.x())
                    && Double.isFinite(position.y())
                    && Double.isFinite(position.z())
                    && Float.isFinite(yaw)
                    && Float.isFinite(pitch);
        }
    }

    private static final class MovementState {
        private Pos tickAnchor;
        private int movementPacketsThisTick;
        private int graceTicks;
        private long lastServerTickNanos;
        private long lastAlertNanos;

        private MovementState(Pos initialPosition) {
            this.tickAnchor = initialPosition;
            this.lastServerTickNanos = System.nanoTime();
            this.graceTicks = SPAWN_GRACE_TICKS;
        }

        private void ensureAnchor(Pos currentPosition) {
            if (tickAnchor == null) tickAnchor = currentPosition;
        }

        private void grantGrace(int ticks) {
            graceTicks = Math.max(graceTicks, ticks);
        }

        private void resetTick(Pos anchor, int grace) {
            tickAnchor = anchor;
            movementPacketsThisTick = 0;
            grantGrace(grace);
            lastServerTickNanos = System.nanoTime();
        }

        private void endTick(Pos currentPosition) {
            tickAnchor = currentPosition;
            movementPacketsThisTick = 0;
            if (graceTicks > 0) graceTicks--;
            lastServerTickNanos = System.nanoTime();
        }
    }
}
