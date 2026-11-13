package com.meteus.leaderboard;

import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.player.PlayerInteractAtEntityEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.world.ChunkLoadEvent;

public final class LeaderboardListener implements Listener {

    /** 한 번의 우클릭에 interact-at + interact 패킷이 모두 와서 필터가 두 칸씩 넘어가던 문제 방지. */
    private static final long CLICK_DEBOUNCE_MS = 250L;

    private final LeaderboardService leaderboardService;
    private final java.util.Map<java.util.UUID, Long> lastClick = new java.util.concurrent.ConcurrentHashMap<>();

    public LeaderboardListener(LeaderboardService leaderboardService) {
        this.leaderboardService = leaderboardService;
    }

    private void click(LeaderboardHologram holo, Player player, boolean right) {
        long now = System.currentTimeMillis();
        // 타임스탬프를 먼저 덮어쓰면 연타할 때 매번 갱신되어 클릭이 영원히 무시된다.
        Long last = lastClick.get(player.getUniqueId());
        if (last != null && now - last < CLICK_DEBOUNCE_MS) return;
        lastClick.put(player.getUniqueId(), now);
        leaderboardService.handleClick(holo, player, right);
    }

    /** 이전 버전이 청크에 저장해 둔 홀로그램 엔티티가 늦게 로드되면 현재 홀로그램과 겹치므로 제거한다. */
    @EventHandler
    public void onEntitiesLoad(org.bukkit.event.world.EntitiesLoadEvent event) {
        org.bukkit.NamespacedKey key = new org.bukkit.NamespacedKey(leaderboardService.plugin(), LeaderboardHologram.TAG_KEY);
        for (Entity entity : event.getEntities()) {
            if (entity.getPersistentDataContainer().has(key, org.bukkit.persistence.PersistentDataType.STRING)
                    && !leaderboardService.isTrackedEntity(entity.getUniqueId())) {
                entity.remove();
            }
        }
    }

    @EventHandler
    public void onQuit(org.bukkit.event.player.PlayerQuitEvent event) {
        lastClick.remove(event.getPlayer().getUniqueId());
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = false)
    public void onInteract(PlayerInteractEntityEvent event) {
        Entity target = event.getRightClicked();
        LeaderboardHologram holo = leaderboardService.getHologramByEntity(target);
        if (holo != null) {
            event.setCancelled(true);
            click(holo, event.getPlayer(), true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = false)
    public void onInteractAt(PlayerInteractAtEntityEvent event) {
        Entity target = event.getRightClicked();
        LeaderboardHologram holo = leaderboardService.getHologramByEntity(target);
        if (holo != null) {
            event.setCancelled(true);
            click(holo, event.getPlayer(), true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = false)
    public void onDamage(EntityDamageByEntityEvent event) {
        Entity target = event.getEntity();
        LeaderboardHologram holo = leaderboardService.getHologramByEntity(target);
        if (holo != null) {
            event.setCancelled(true);
            event.setDamage(0);
            if (event.getDamager() instanceof Player player) {
                click(holo, player, false);
            }
        }
    }

    @EventHandler
    public void onChunkLoad(ChunkLoadEvent event) {
        for (LeaderboardHologram holo : leaderboardService.getAllHolograms()) {
            if (holo.location() != null && holo.location().getWorld().equals(event.getWorld())) {
                int cx = holo.location().getBlockX() >> 4;
                int cz = holo.location().getBlockZ() >> 4;
                if (cx == event.getChunk().getX() && cz == event.getChunk().getZ()) {
                    holo.spawn();
                }
            }
        }
    }
}
