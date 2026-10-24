package kr.meteus.bridge;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.common.text.Messages;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.block.Block;
import org.bukkit.entity.Arrow;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityPickupItemEvent;
import org.bukkit.event.entity.EntityShootBowEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerPickupArrowEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.event.player.PlayerSwapHandItemsEvent;

/** The Bridge rules on its players (lobby and matches); players of other games on the server are left alone. */
final class BridgeListener implements Listener {
    private final MeteusBridge plugin;
    private final Map<UUID, Long> portalCooldown = new ConcurrentHashMap<>();
    private final Map<UUID, Long> bowReady = new ConcurrentHashMap<>();
    private final Map<UUID, Long> respawnedAt = new ConcurrentHashMap<>();

    BridgeListener(MeteusBridge plugin) {
        this.plugin = plugin;
    }

    void clearCooldowns(UUID uuid) {
        portalCooldown.remove(uuid);
        bowReady.remove(uuid);
    }

    private Game game(Player p) {
        return plugin.games().of(p).orElse(null);
    }

    private boolean playing(Game g) {
        return g != null && g.state == Game.State.PLAYING;
    }

    // ---- arriving and leaving -----------------------------------------------------------------------

    /**
     * Arrivals: a player sent for "bridge" (the hint may come just before or just after the join) goes to
     * tblobby, with a size straight into a match. When this is the server's default game, a player who
     * arrived for no game and is still in the main world a moment later comes here too.
     */
    @EventHandler(priority = EventPriority.HIGH)
    public void onJoin(PlayerJoinEvent event) {
        claim(event.getPlayer());
    }

    @EventHandler
    public void onProfile(kr.meteus.core.profile.ProfileChangeEvent event) {
        if (!event.join()) return;
        Player p = event.player();
        if (claim(p) || !plugin.isDefaultGame()) return;
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            if (p.isOnline() && p.getWorld().equals(Bukkit.getWorlds().getFirst()) && MeteusCore.get().link().peekArrivalHint(p).isEmpty()) {
                plugin.send(p);
            }
        }, 10L);
    }

    private boolean claim(Player p) {
        String hint = MeteusCore.get().link().peekArrivalHint(p).orElse("");
        if (!hint.equals("bridge") && !hint.startsWith("bridge:")) return false;
        MeteusCore.get().link().takeArrivalHint(p);
        plugin.send(p);
        if (hint.startsWith("bridge:")) {
            String group = hint.substring("bridge:".length());
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (p.isOnline() && game(p) == null && Games.GROUPS.contains(group)) plugin.games().joinGroup(p, group);
            }, 10L);
        }
        return true;
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g != null) g.leave(p);
        portalCooldown.remove(p.getUniqueId());
        bowReady.remove(p.getUniqueId());
        respawnedAt.remove(p.getUniqueId());
        plugin.forget(p);
    }

    // ---- moving: portals, the border, frozen rounds -------------------------------------------------

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        Player p = event.getPlayer();
        if (plugin.inLobby(p)) {
            if (event.getTo().getY() < p.getWorld().getMinHeight()) plugin.lobby().send(p);
            return;
        }
        Game g = game(p);
        // Every position change counts (TheBridge): a portal is often one block high, a fall through it
        // may never change the block between two moves.
        if (g == null || !event.hasChangedPosition()) return;
        if (!playing(g)) {
            if (event.getTo().getY() < g.world.getMinHeight() + 2) p.teleport(g.arena.waiting().at(g.world));
            return;
        }
        int own = g.baseOf(p.getUniqueId());
        if (own < 0 || p.getGameMode() == GameMode.SPECTATOR) return;
        if (g.resetting()) {
            // TheBridge: during a reset players without a cage cannot walk away.
            if (g.cages.get(own) == null && (event.getFrom().getX() != event.getTo().getX() || event.getFrom().getZ() != event.getTo().getZ())) {
                event.setCancelled(true);
            }
            return;
        }
        Location to = event.getTo();
        // More than 5 blocks outside the arena: out (TheBridge; a short grace right after respawning).
        if (!g.border.containsWithMargin(to, 5)) {
            Long at = respawnedAt.get(p.getUniqueId());
            if (at == null || System.currentTimeMillis() - at > 1500) p.setHealth(0);
            return;
        }
        long now = System.currentTimeMillis();
        Long last = portalCooldown.get(p.getUniqueId());
        if (last != null && now - last < 5000) return;
        if (g.portals.get(own).contains(to)) {
            portalCooldown.put(p.getUniqueId(), now);
            p.sendMessage(plugin.msg("game.own-portal"));
            int currentRound = g.round;
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (p.isOnline() && game(p) == g && playing(g) && g.round == currentRound && g.portals.get(own).containsWithMargin(p.getLocation(), 1)) p.setHealth(0);
            }, 60L);
            return;
        }
        for (int i = 0; i < g.portals.size(); i++) {
            if (i != own && g.portals.get(i).contains(to)) {
                portalCooldown.put(p.getUniqueId(), now);
                g.score(p, i);
                return;
            }
        }
    }

    // ---- damage, deaths -----------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        if (plugin.inLobby(p)) {
            event.setCancelled(true);
            return;
        }
        Game g = game(p);
        if (g == null) return;
        if (!playing(g) || g.resetting() || g.baseOf(p.getUniqueId()) < 0) {
            event.setCancelled(true);
            if (event.getCause() == EntityDamageEvent.DamageCause.VOID && !playing(g)) p.teleport(g.arena.waiting().at(g.world));
            return;
        }
        switch (event.getCause()) {
            case DROWNING -> event.setCancelled(true);
            case FALL -> {
                if (!plugin.content().settings.fallDamage() || g.noFall(p)) event.setCancelled(true);
            }
            case VOID -> event.setDamage(1000);
            default -> { }
        }
    }

    @EventHandler(priority = EventPriority.NORMAL, ignoreCancelled = true)
    public void onHit(EntityDamageByEntityEvent event) {
        if (!(event.getEntity() instanceof Player victim)) return;
        Game g = game(victim);
        if (g == null) return;
        Player attacker = event.getDamager() instanceof Player p ? p
            : event.getDamager() instanceof Projectile pr && pr.getShooter() instanceof Player p ? p : null;
        if (attacker == null) return;
        if (game(attacker) != g || attacker.equals(victim) || g.teammates(attacker, victim)) {
            event.setCancelled(true);
            return;
        }
        g.hits.put(victim.getUniqueId(), attacker.getUniqueId());
        if (event.getDamager() instanceof Arrow) {
            double left = victim.getHealth() - event.getFinalDamage();
            if (left > 0) attacker.sendMessage(plugin.msg("game.bow-hit", Messages.arg("victim", victim.getName()),
                Messages.arg("hearts", String.format(Locale.ROOT, "%.1f", left / 2))));
            victim.getWorld().playSound(victim.getLocation(), org.bukkit.Sound.ENTITY_PLAYER_HURT, 1f, 1f);
        }
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onDeath(PlayerDeathEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) return;
        event.deathMessage(null);
        event.getDrops().clear();
        event.setDroppedExp(0);
        event.setKeepLevel(false);
        if (playing(g) && g.baseOf(p.getUniqueId()) >= 0) g.died(p);
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onRespawn(PlayerRespawnEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) return;
        if (playing(g)) {
            event.setRespawnLocation(g.respawn(p));
            respawnedAt.put(p.getUniqueId(), System.currentTimeMillis());
            Bukkit.getScheduler().runTask(plugin, () -> {
                if (p.isOnline() && game(p) == g && playing(g)) g.respawned(p);
            });
        } else {
            event.setRespawnLocation(g.arena.waiting().at(g.world));
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onFood(FoodLevelChangeEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        Game g = game(p);
        if (plugin.inLobby(p) || g != null && (!playing(g) || !plugin.content().settings.foodLoss())) event.setCancelled(true);
    }

    // ---- bow, blocks, items -------------------------------------------------------------------------

    /** TheBridge: a bow shot every 5 seconds (Archer 3), none during a round reset. */
    @EventHandler(ignoreCancelled = true)
    public void onShoot(EntityShootBowEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        Game g = game(p);
        if (g == null) return;
        if (!playing(g) || g.resetting()) {
            event.setCancelled(true);
            return;
        }
        long now = System.currentTimeMillis();
        Long ready = bowReady.get(p.getUniqueId());
        if (ready != null && now < ready) {
            event.setCancelled(true);
            p.sendActionBar(plugin.msg("game.bow-cooldown", Messages.arg("seconds", (ready - now + 999) / 1000)));
            return;
        }
        Integer kitCooldown = g.kit(p).bowCooldown();
        int seconds = kitCooldown == null ? plugin.content().settings.bowCooldown() : kitCooldown;
        bowReady.put(p.getUniqueId(), now + seconds * 1000L);
        p.setCooldown(org.bukkit.Material.BOW, seconds * 20);
    }

    @EventHandler(ignoreCancelled = true)
    public void onArrowPickup(PlayerPickupArrowEvent event) {
        if (game(event.getPlayer()) != null) {
            event.getArrow().remove();
            event.setCancelled(true);
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onPickup(EntityPickupItemEvent event) {
        if (event.getEntity() instanceof Player p && (game(p) != null || plugin.inLobby(p))) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) {
            if (plugin.inLobby(p) && !staffBuilding(p)) event.setCancelled(true);
            return;
        }
        if (!playing(g) || !g.canBuild(event.getBlock().getLocation())) {
            event.setCancelled(true);
            if (playing(g)) p.sendActionBar(plugin.msg("game.cannot-build"));
            return;
        }
        g.placed.add(event.getBlock().getBlockKey());
    }

    /** Only blocks players placed can be broken (no drops); the map stays. */
    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onBreak(BlockBreakEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) {
            if (plugin.inLobby(p) && !staffBuilding(p)) event.setCancelled(true);
            return;
        }
        event.setCancelled(true);
        Block b = event.getBlock();
        if (playing(g) && g.canBuild(b.getLocation()) && g.placed.remove(b.getBlockKey())) b.setType(org.bukkit.Material.AIR);
        else if (playing(g)) p.sendActionBar(plugin.msg("game.cannot-build"));
    }

    private static boolean staffBuilding(Player p) {
        return p.getGameMode() == GameMode.CREATIVE && MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false);
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onInteract(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL) return;
        String action = Items.action(event.getItem());
        if (action == null) return;
        Player p = event.getPlayer();
        if (game(p) == null && !plugin.inLobby(p)) return;
        event.setCancelled(true);
        if (event.getHand() != org.bukkit.inventory.EquipmentSlot.HAND) return;
        Game g = game(p);
        switch (action) {
            case "kit" -> { if (g != null) plugin.games().openKits(p, g); }
            case "base" -> { if (g != null) plugin.games().openBases(p, g); }
            case "leave" -> plugin.games().leave(p);
            case "play" -> plugin.games().openGroups(p);
            case "cosmetics" -> MeteusCore.get().cosmetics().open(p);
            case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
            default -> { }
        }
        Sounds.click(p);
    }

    @EventHandler(ignoreCancelled = true)
    public void onClick(InventoryClickEvent event) {
        if (!(event.getWhoClicked() instanceof Player p) || game(p) == null && !plugin.inLobby(p)) return;
        if (Items.action(event.getCurrentItem()) != null || Items.action(event.getCursor()) != null) event.setCancelled(true);
        if (event.getClick() == org.bukkit.event.inventory.ClickType.NUMBER_KEY && Items.action(p.getInventory().getItem(event.getHotbarButton())) != null) {
            event.setCancelled(true);
        }
        // Wild Naked: no armour.
        Game g = game(p);
        if (g != null && Boolean.TRUE.equals(g.kit(p).noArmor()) && (event.getSlotType() == org.bukkit.event.inventory.InventoryType.SlotType.ARMOR
            || event.isShiftClick() && event.getCurrentItem() != null && event.getCurrentItem().getType().getEquipmentSlot().isArmor())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent event) {
        Player p = event.getPlayer();
        if (game(p) != null || plugin.inLobby(p)) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onSwap(PlayerSwapHandItemsEvent event) {
        if (Items.action(event.getMainHandItem()) != null || Items.action(event.getOffHandItem()) != null) event.setCancelled(true);
    }

    /** In a match only the allowed commands (TheBridge whitelist: me, help) and leaving work. */
    @EventHandler(ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (!playing(g)) return;
        if (MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false)) return;
        String label = event.getMessage().substring(1).toLowerCase(Locale.ROOT).strip().split(" ")[0];
        if (label.contains(":")) label = label.substring(label.indexOf(':') + 1);
        if (plugin.content().settings.commandsAllowedInGame().contains(label)) return;
        if (label.equals("bridge") || label.equals("tb") || label.equals("브릿지") || label.equals("leave")) return;
        event.setCancelled(true);
        p.sendMessage(plugin.msg("game.command-blocked"));
    }
}
