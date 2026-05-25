package org.qoneq.minestom.listener;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerDeathEvent;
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
    private static final long TRAIL_COOLDOWN_MS = 150L;
    private static final Map<UUID, Long> lastTrailAt = new ConcurrentHashMap<>();
    private static final Map<UUID, Pos> lastTrailPosition = new ConcurrentHashMap<>();

    public static void register(GlobalEventHandler handler, PlayerDataManager dataManager, org.qoneq.minestom.game.GameManager gameManager) {

        // Trail Effects
        handler.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            
            // 전투 중에는 파티클을 표시하지 않음
            if (gameManager != null && gameManager.isInCombat(player)) return;

            Pos from = player.getPosition();
            Pos to = event.getNewPosition();

            if (from.sameBlock(to))
                return;

            // 이동 거리가 0.5 미만이면 무시 (최적화)
            double distance = from.distance(to);
            if (distance < 0.5) return;

            long now = System.currentTimeMillis();
            long lastSpawn = lastTrailAt.getOrDefault(player.getUuid(), 0L);
            if (now - lastSpawn < TRAIL_COOLDOWN_MS) {
                return;
            }

            Pos lastPosition = lastTrailPosition.get(player.getUuid());
            if (lastPosition != null && lastPosition.distanceSquared(to) < 1.0) {
                return;
            }

            PlayerStats stats = dataManager.getStats(player.getUuid());
            if (stats == null)
                return;

            Cosmetic equipped = stats.getCosmetics().getEquipped(CosmeticType.TRAIL);
            if (equipped != null) {
                lastTrailAt.put(player.getUuid(), now);
                lastTrailPosition.put(player.getUuid(), to);
                spawnParticle(player, to.add(0, 0.2, 0), equipped, 2);
            }
        });

        // Join Effect
        handler.addListener(net.minestom.server.event.player.PlayerSpawnEvent.class, event -> {
            if (!event.isFirstSpawn()) return;
            Player player = event.getPlayer();
            lastTrailAt.remove(player.getUuid());
            lastTrailPosition.remove(player.getUuid());
            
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
            lastTrailAt.remove(event.getPlayer().getUuid());
            lastTrailPosition.remove(event.getPlayer().getUuid());
        });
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

        // Spawn for everyone nearby
        player.getInstance().sendGroupedPacket(new ParticlePacket(
                particle,
                pos.x(), pos.y(), pos.z(),
                offset, offset, offset,
                0.05f, count));
    }

    private static Particle safeParticle(Particle particle) {
        if (particle == Particle.DUST) {
            return Particle.DAMAGE_INDICATOR;
        }
        return particle;
    }
}
