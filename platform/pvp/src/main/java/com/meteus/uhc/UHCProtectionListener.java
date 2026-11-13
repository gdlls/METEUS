package com.meteus.uhc;

import org.bukkit.Location;
import org.bukkit.entity.Entity;
import org.bukkit.entity.LivingEntity;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.CreatureSpawnEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.event.world.ChunkLoadEvent;

/**
 * UHC 월드 보호 및 몹 자연생성 완전 차단 리스너.
 * - 몹 자연 생성(괴물, 동물, 슬라임, 팬텀, 습격, 주민 등) 일체 차단
 * - 청크 로드 시 잔존 몹 자동 제거
 * - 500x500 월드보더 경계 및 Y=202 고도 제한 이탈 방지
 * - 사망 후 안전 지표면 리스폰 및 UHC 킷 재지급
 */
public final class UHCProtectionListener implements Listener {

    private final UHCService uhcService;
    /** 경계 이탈 보정/메시지 스팸 방지 (UUID → 마지막 처리 시각). */
    private final java.util.Map<java.util.UUID, Long> lastCorrection = new java.util.concurrent.ConcurrentHashMap<>();

    public UHCProtectionListener(UHCService uhcService) {
        this.uhcService = uhcService;
    }

    /**
     * UHC 월드 내 모든 몹 자연 생성을 완전 차단 (CUSTOM/관리자 소환 제외).
     */
    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = false)
    public void onCreatureSpawn(CreatureSpawnEvent event) {
        if (!uhcService.isUhcWorld(event.getLocation().getWorld())) return;

        // 플러그인/관리자의 의도적 소환(CUSTOM, /summon = COMMAND) 외에
        // 모든 자연생성(NATURAL, CHUNK_GEN, SPAWNER 등) 차단
        CreatureSpawnEvent.SpawnReason reason = event.getSpawnReason();
        if (reason != CreatureSpawnEvent.SpawnReason.CUSTOM
                && reason != CreatureSpawnEvent.SpawnReason.COMMAND) {
            event.setCancelled(true);
        }
    }

    /**
     * 지형 청크 로드 시 지형과 함께 생성되었던 잔존 몹/동물 자동 소거.
     */
    @EventHandler(priority = EventPriority.LOW)
    public void onChunkLoad(ChunkLoadEvent event) {
        if (!uhcService.isUhcWorld(event.getWorld())) return;
        for (Entity entity : event.getChunk().getEntities()) {
            if (entity instanceof LivingEntity && !(entity instanceof Player)) {
                entity.remove();
            }
        }
    }

    /**
     * 500x500 월드보더 경계 및 Y=202 고도 제한 이탈 방지.
     */
    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        if (!event.hasChangedBlock()) return;
        Player player = event.getPlayer();
        if (!uhcService.isUhcWorld(player.getWorld())) return;

        Location to = event.getTo();
        if (to == null) return;

        int minX = -UHCService.HALF_SIZE; // -250
        int maxX = UHCService.HALF_SIZE;  // 250
        int minZ = UHCService.MIN_Z;      // -366 (맵 중심 Z=-116)
        int maxZ = UHCService.MAX_Z;      // 134
        int ceiling = UHCService.MAX_Y;   // Y=202 위로는 올라갈 수 없다.
        if (to.getBlockX() < minX || to.getBlockX() > maxX
                || to.getBlockZ() < minZ || to.getBlockZ() > maxZ
                || to.getBlockY() > ceiling) {
            long now = System.currentTimeMillis();
            Long last = lastCorrection.get(player.getUniqueId());
            if (last != null && now - last < 1000L) {
                // 이동 이벤트마다 월드 스캔/텔레포트하지 않도록 1초에 1회만 보정.
                event.setTo(event.getFrom());
                return;
            }
            lastCorrection.put(player.getUniqueId(), now);
            Location from = event.getFrom();
            if (from.getBlockX() >= minX && from.getBlockX() <= maxX
                    && from.getBlockZ() >= minZ && from.getBlockZ() <= maxZ
                    && from.getBlockY() <= ceiling) {
                event.setTo(from);
            } else {
                Location safe = uhcService.findSafeSurfaceLocation();
                if (safe != null) {
                    // setTo 를 함께 지정하지 않으면 CraftBukkit 이 핸들러 종료 직후
                    // 범위를 벗어난 to 를 다시 적용해 텔레포트가 무효화된다.
                    event.setTo(safe);
                    player.teleport(safe);
                }
            }
            player.sendMessage(com.meteus.util.Text.legacy("§c월드 경계(500x500)와 높이 제한(Y=" + ceiling + ") 밖으로 나갈 수 없습니다."));
        }
    }

    /**
     * UHC 월드에서 사망 후 리스폰 시 새 안전 좌표로 스폰 및 UHC 킷 재지급.
     */
    @EventHandler(priority = EventPriority.HIGH)
    public void onRespawn(PlayerRespawnEvent event) {        Player player = event.getPlayer();
        if (true) return; // 사망 시 로비 복귀는 ConnectionListener 가 처리

        Location safe = uhcService.findSafeSurfaceLocation();
        if (safe != null) {
            event.setRespawnLocation(safe);
            org.bukkit.Bukkit.getScheduler().runTask(org.bukkit.plugin.java.JavaPlugin.getProvidingPlugin(getClass()), () -> {
                if (player.isOnline() && uhcService.isUhcWorld(player.getWorld())) {
                    uhcService.giveUhcKit(player);
                }
            });
        }
    }

    @EventHandler
    public void onQuit(org.bukkit.event.player.PlayerQuitEvent event) {
        lastCorrection.remove(event.getPlayer().getUniqueId());
    }
}
