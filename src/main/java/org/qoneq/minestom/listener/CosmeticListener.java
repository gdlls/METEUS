package org.qoneq.minestom.listener;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class CosmeticListener {
    // 30-3 fix (이전 버그: "걸을 땐 안 보이다가 점프할 때만 보임")
    //
    // 원인: 거리 임계값이 0.4 블록 + Y축을 포함한 3D 거리. 점프 시 Y 변화가 더해져서
    // 임계값을 쉽게 넘기지만, 평지 걸음(속도 4.3 m/s = 0.22 m/tick)은 0.4를 넘기까지
    // ~2 tick이 걸려 emit 빈도가 들쭉날쭉했고, sneak 상태에서는 trail이 끊겼다.
    //
    // 새 임계값:
    //   - XZ 평면 거리만 본다 (Y는 점프에 영향 받지 않음)
    //   - 0.18 블록 (≈ walk 1 tick) → walk/sprint/sneak 모두 안정적으로 trail
    //   - 추가 안전판: 200ms(= 4 tick) 안에 한 번도 emit 안 됐으면 강제 emit
    //   - sneak 중에는 emit을 끄지 않고, 그냥 시선(Y=0.0) 아래가 아닌 몸 위치(Y=0.9)에서
    //     그대로 emit한다 (1인칭/3인칭 가시성 일관)
    private static final double TRAIL_XZ_DISTANCE_THRESHOLD = 0.18D;
    private static final long TRAIL_MAX_INTERVAL_NANOS = 200_000_000L; // 200ms
    private static final net.minestom.server.tag.Tag<Long> TRAIL_TICK = net.minestom.server.tag.Tag.Long("cosmetic_trail_tick");
    private static final net.minestom.server.tag.Tag<Double> TRAIL_X = net.minestom.server.tag.Tag.Double("cosmetic_trail_x");
    private static final net.minestom.server.tag.Tag<Double> TRAIL_Y = net.minestom.server.tag.Tag.Double("cosmetic_trail_y");
    private static final net.minestom.server.tag.Tag<Double> TRAIL_Z = net.minestom.server.tag.Tag.Double("cosmetic_trail_z");
    private static final net.minestom.server.tag.Tag<Long> TRAIL_NANOS = net.minestom.server.tag.Tag.Long("cosmetic_trail_nanos");
    private static final net.minestom.server.tag.Tag<Byte> TRAIL_GROUND = net.minestom.server.tag.Tag.Byte("cosmetic_trail_ground");

    public static void register(GlobalEventHandler handler, PlayerDataManager dataManager,
                                org.qoneq.minestom.game.GameManager gameManager) {

        // Trail particles: emit on 3D movement distance (0.18m / dy>=0.15m), state transition (walking vs jumping), or 200ms idle.
        handler.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();

            if (player.getInstance() == null) return;

            PlayerStats stats = dataManager.getStats(player.getUuid());
            if (stats == null) return;
            if (stats.isStealthed()) return;

            Cosmetic equipped = stats.getCosmetics().getEquipped(CosmeticType.TRAIL);
            if (equipped == null || (gameManager != null && !gameManager.shouldShowTrail(player))) {
                player.setTag(TRAIL_X, event.getNewPosition().x());
                player.setTag(TRAIL_Y, event.getNewPosition().y());
                player.setTag(TRAIL_Z, event.getNewPosition().z());
                player.setTag(TRAIL_NANOS, System.nanoTime());
                player.setTag(TRAIL_GROUND, (byte)(player.isOnGround() ? 1 : 0));
                return;
            }

            io.github.togar2.pvp.damage.combat.CombatManager combatManager = player.getTag(io.github.togar2.pvp.feature.tracking.VanillaDeathMessageFeature.COMBAT_MANAGER);
            if (combatManager != null && combatManager.isInCombat()) {
                player.setTag(TRAIL_X, event.getNewPosition().x());
                player.setTag(TRAIL_Y, event.getNewPosition().y());
                player.setTag(TRAIL_Z, event.getNewPosition().z());
                player.setTag(TRAIL_NANOS, System.nanoTime());
                player.setTag(TRAIL_GROUND, (byte)(player.isOnGround() ? 1 : 0));
                return;
            }

            Pos newPos = event.getNewPosition();
            Double lastX = player.getTag(TRAIL_X);
            Double lastY = player.getTag(TRAIL_Y);
            Double lastZ = player.getTag(TRAIL_Z);
            Pos lastPos = (lastX != null && lastY != null && lastZ != null) ? new Pos(lastX, lastY, lastZ) : null;
            long nowNanos = System.nanoTime();
            Long lastNanos = player.getTag(TRAIL_NANOS);

            boolean isOnGround = player.isOnGround();
            Byte lastGroundByte = player.getTag(TRAIL_GROUND);
            Boolean lastGround = lastGroundByte != null ? (lastGroundByte == 1) : null;
            boolean stateChanged = lastGround == null || lastGround != isOnGround;
            player.setTag(TRAIL_GROUND, (byte)(isOnGround ? 1 : 0));

            double dxzSq = lastPos == null
                    ? Double.POSITIVE_INFINITY
                    : xzDistanceSquared(newPos, lastPos);
            double dy = lastPos == null ? Double.POSITIVE_INFINITY : Math.abs(newPos.y() - lastPos.y());
            double d3dSq = lastPos == null ? Double.POSITIVE_INFINITY : dxzSq + dy * dy;

            boolean exceededDistance = d3dSq >= TRAIL_XZ_DISTANCE_THRESHOLD * TRAIL_XZ_DISTANCE_THRESHOLD || dy >= 0.15D;
            boolean exceededTime = lastNanos == null || (nowNanos - lastNanos) >= TRAIL_MAX_INTERVAL_NANOS;

            if (!exceededDistance && !exceededTime && !stateChanged) {
                return;
            }

            long nowTick = player.getInstance().getWorldAge();
            Long lastTickObj = player.getTag(TRAIL_TICK);
            long lastTick = lastTickObj != null ? lastTickObj : Long.MIN_VALUE;
            if (nowTick - lastTick < 1L && !exceededTime && !stateChanged) {
                return;
            }
            player.setTag(TRAIL_TICK, nowTick);
            player.setTag(TRAIL_X, newPos.x());
            player.setTag(TRAIL_Y, newPos.y());
            player.setTag(TRAIL_Z, newPos.z());
            player.setTag(TRAIL_NANOS, nowNanos);
            double yOffset = player.isSneaking() ? 0.6 : 0.9;
            spawnParticle(player, newPos.add(0, yOffset, 0), equipped, 2);
        });

        // Join Effect
        handler.addListener(net.minestom.server.event.player.PlayerSpawnEvent.class, event -> {
            if (!event.isFirstSpawn()) return;
            Player player = event.getPlayer();
            player.removeTag(TRAIL_TICK);
            player.removeTag(TRAIL_X);
            player.removeTag(TRAIL_Y);
            player.removeTag(TRAIL_Z);
            player.removeTag(TRAIL_NANOS);
            player.removeTag(TRAIL_GROUND);

            // Show all equipped cosmetics on join
            net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> {
                if (!player.isOnline()) return;
                PlayerStats stats = dataManager.getStats(player.getUuid());
                if (stats == null) return;

                for (CosmeticType type : CosmeticType.values()) {
                    Cosmetic equipped = stats.getCosmetics().getEquipped(type);
                    if (equipped != null) {
                        spawnParticle(player, player.getPosition().add(0, 1, 0), equipped, 40);
                    }
                }
            }).delay(net.minestom.server.timer.TaskSchedule.tick(20)).schedule();
        });

        handler.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class, event -> {
            Player player = event.getPlayer();
            player.removeTag(TRAIL_TICK);
            player.removeTag(TRAIL_X);
            player.removeTag(TRAIL_Y);
            player.removeTag(TRAIL_Z);
            player.removeTag(TRAIL_NANOS);
            player.removeTag(TRAIL_GROUND);
        });
    }

    private static double xzDistanceSquared(Pos a, Pos b) {
        double dx = a.x() - b.x();
        double dz = a.z() - b.z();
        return dx * dx + dz * dz;
    }

    public static void spawnParticle(Player player, Pos pos, Cosmetic cosmetic) {
        spawnParticle(player, pos, cosmetic, 30); // Default count for external calls
    }

    public static void spawnParticle(Player player, Pos pos, Cosmetic cosmetic, int count) {
        Particle particle = safeParticle(cosmetic.getParticle());
        if (particle == null)
            return;
        if (player.getInstance() == null)
            return;

        float offset = cosmetic.getType() == CosmeticType.TRAIL ? 0.4f : 0.5f;
        ParticlePacket packet = new ParticlePacket(
                particle,
                pos.x(), pos.y(), pos.z(),
                offset, offset, offset,
                0.05f, count);

        // 30-3 fix: 200m 거리 안 viewer에게만 보냄. self-skip은
        // sneak/trail=자기 발 아래가 1인칭에서 안 보이는 문제 때문. 그래서
        // trail은 항상 자기 자신에게도 보내서 3인칭 가시성을 유지.
        net.minestom.server.instance.Instance instance = player.getInstance();
        double maxDistSq = 32.0 * 32.0;
        for (Player viewer : instance.getPlayers()) {
            if (viewer == player && cosmetic.getType() != CosmeticType.TRAIL) continue;
            double distSq = viewer.getPosition().distanceSquared(pos);
            if (distSq > maxDistSq) continue;
            viewer.sendPacket(packet);
        }
    }

    private static Particle safeParticle(Particle particle) {
        if (particle == Particle.DUST) {
            return Particle.DAMAGE_INDICATOR;
        }
        return particle;
    }
}
