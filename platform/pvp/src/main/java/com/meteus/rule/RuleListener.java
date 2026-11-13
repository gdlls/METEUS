package com.meteus.rule;

import com.meteus.MeteusPlugin;
import com.meteus.util.Text;
import io.papermc.paper.event.player.AsyncChatEvent;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityPickupItemEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryCloseEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.player.*;

public final class RuleListener implements Listener {

    private final MeteusPlugin plugin;
    private final RuleService ruleService;

    public RuleListener(MeteusPlugin plugin, RuleService ruleService) {
        this.plugin = plugin;
        this.ruleService = ruleService;
    }

    // MONITOR: 다른 플러그인이 이미 거부한 접속은 조회하지 않는다(캐시 누수 방지).
    @EventHandler(priority = EventPriority.MONITOR)
    public void onPreLogin(AsyncPlayerPreLoginEvent event) {
        if (event.getLoginResult() != AsyncPlayerPreLoginEvent.Result.ALLOWED) return;
        com.meteus.util.PreLoginWait.await(ruleService.loadPlayer(event.getUniqueId()), plugin.getLogger(), "rules");
    }

    @EventHandler(priority = EventPriority.NORMAL)
    public void onJoin(PlayerJoinEvent event) {
        Player player = event.getPlayer();
        if (!ruleService.isLoaded(player.getUniqueId())) {
            // 중복 접속 등으로 pre-login 결과가 사라진 경우: 다시 조회한 뒤 판정한다
            // (동의한 유저가 규칙 GUI에 갇히는 문제 방지). 조회 전까지는 기본값(미동의)으로 제한된다.
            ruleService.loadPlayer(player.getUniqueId()).thenAccept(accepted -> Bukkit.getScheduler().runTask(plugin, () -> {
                // 조회가 끝난 뒤에 /동의가 반영됐을 수 있다. 캡처된 false 로 다시 제한하지 않는다.
                if (player.isOnline() && !ruleService.isAccepted(player)) handleNotAccepted(player);
            }));
            return;
        }
        if (!ruleService.isAccepted(player)) handleNotAccepted(player);
    }

    private void handleNotAccepted(Player player) {
        ruleService.applyRestrictions(player);
        // 요청 사항: 메시지는 안 뜨고 GUI만 열리도록 수정
        if (ruleService.config().isAutoOpenGui()) {
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (player.isOnline() && !ruleService.isAccepted(player)) {
                    ruleService.openGui(player);
                }
            }, 2L);
        }
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        ruleService.unloadPlayer(event.getPlayer().getUniqueId());
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        if (!ruleService.config().isBlockMovement()) return;
        Player player = event.getPlayer();
        if (ruleService.isAccepted(player)) return;

        Location from = event.getFrom();
        Location to = event.getTo();
        if (to == null) return;

        // X, Y, Z 좌표 이동 감지 시 취소 (시선 회전 Yaw, Pitch는 허용하여 답답함 완화)
        if (from.getX() != to.getX() || from.getY() != to.getY() || from.getZ() != to.getZ()) {
            Location reset = from.clone();
            reset.setYaw(to.getYaw());
            reset.setPitch(to.getPitch());
            event.setTo(reset);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onBlockBreak(BlockBreakEvent event) {
        if (!ruleService.config().isBlockBreak()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onBlockPlace(BlockPlaceEvent event) {
        if (!ruleService.config().isBlockPlace()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onBucketEmpty(PlayerBucketEmptyEvent event) {
        if (!ruleService.config().isBlockPlace()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onBucketFill(PlayerBucketFillEvent event) {
        if (!ruleService.config().isBlockBreak()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onInteract(PlayerInteractEvent event) {
        if (!ruleService.config().isBlockInteract()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onInteractEntity(PlayerInteractEntityEvent event) {
        if (!ruleService.config().isBlockInteract()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onInteractAtEntity(PlayerInteractAtEntityEvent event) {
        if (!ruleService.config().isBlockInteract()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent event) {
        if (!ruleService.config().isBlockDamage()) return;
        if (event.getEntity() instanceof Player p && !ruleService.isAccepted(p)) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onDamageByEntity(EntityDamageByEntityEvent event) {
        if (!ruleService.config().isBlockDamage()) return;
        if (event.getDamager() instanceof Player damager && !ruleService.isAccepted(damager)) {
            event.setCancelled(true);
            return;
        }
        if (event.getEntity() instanceof Player victim && !ruleService.isAccepted(victim)) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent event) {
        if (!ruleService.config().isBlockItemDropPickup()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onPickup(EntityPickupItemEvent event) {
        if (!ruleService.config().isBlockItemDropPickup()) return;
        if (event.getEntity() instanceof Player p && !ruleService.isAccepted(p)) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onSwapHand(PlayerSwapHandItemsEvent event) {
        if (!ruleService.config().isBlockInventoryClick()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onItemHeld(PlayerItemHeldEvent event) {
        if (!ruleService.config().isBlockInventoryClick()) return;
        if (!ruleService.isAccepted(event.getPlayer())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onInventoryClick(InventoryClickEvent event) {
        if (!(event.getWhoClicked() instanceof Player player)) return;

        // 1. 규칙 동의 GUI 클릭 처리
        if (event.getInventory().getHolder() instanceof RuleMenuHolder) {
            event.setCancelled(true);
            int rawSlot = event.getRawSlot();
            if (rawSlot == 11) {
                // 동의 버튼 클릭
                ruleService.accept(player);
            } else if (rawSlot == 15) {
                // 거절 버튼 클릭
                ruleService.handleDecline(player);
            }
            return;
        }

        // 2. 미동의 플레이어의 일반 인벤토리 조작 차단
        if (ruleService.config().isBlockInventoryClick() && !ruleService.isAccepted(player)) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onInventoryDrag(InventoryDragEvent event) {
        if (event.getInventory().getHolder() instanceof RuleMenuHolder) {
            event.setCancelled(true);
            return;
        }
        if (event.getWhoClicked() instanceof Player player && ruleService.config().isBlockInventoryClick()) {
            if (!ruleService.isAccepted(player)) {
                event.setCancelled(true);
            }
        }
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onInventoryClose(InventoryCloseEvent event) {
        if (!(event.getPlayer() instanceof Player player)) return;
        if (!player.isOnline()) return;

        if (event.getInventory().getHolder() instanceof RuleMenuHolder) {
            // 아직 동의하지 않았는데 닫힌 경우 재오픈 설정에 따라 다시 오픈
            if (!ruleService.isAccepted(player) && ruleService.config().isReopenGuiOnClose()) {
                ruleService.markReopening(player.getUniqueId());
                Bukkit.getScheduler().runTaskLater(plugin, () -> {
                    ruleService.clearReopening(player.getUniqueId());
                    if (player.isOnline() && !ruleService.isAccepted(player)) {
                        ruleService.openGui(player);
                    }
                }, 2L);
            }
        }
    }

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onChat(AsyncChatEvent event) {
        if (!ruleService.config().isBlockChat()) return;
        Player player = event.getPlayer();
        if (!ruleService.isAccepted(player)) {
            event.setCancelled(true);
            player.sendMessage(Text.auto(ruleService.config().getChatBlocked()));
        }
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onCommandPreprocess(PlayerCommandPreprocessEvent event) {
        if (!ruleService.config().isBlockCommands()) return;
        Player player = event.getPlayer();
        if (ruleService.isAccepted(player)) return;

        String raw = event.getMessage();
        if (raw == null || raw.length() <= 1) return;

        String body = raw.substring(1).trim();
        String cmd = body.split(" ")[0].toLowerCase();
        if (cmd.contains(":")) {
            cmd = cmd.substring(cmd.indexOf(':') + 1);
        }

        // 허용된 명령어 목록에 있는지 확인
        if (!ruleService.config().getAllowedCommands().contains(cmd)) {
            event.setCancelled(true);
            player.sendMessage(Text.auto(ruleService.config().getCommandBlocked()));
        }
    }
}
