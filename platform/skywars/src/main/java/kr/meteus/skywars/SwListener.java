package kr.meteus.skywars;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.profile.ProfileChangeEvent;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.entity.Egg;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.entity.Snowball;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityRegainHealthEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.event.player.PlayerSwapHandItemsEvent;

/** SkyWars rules on players: the lobby, waiting cages, the PvP timer, kills, the void, spectators. */
final class SwListener implements Listener {
    private static final long KILL_CREDIT_MS = 10_000;

    private record Hit(UUID by, long at) {}

    private final MeteusSkyWars plugin;
    private final Map<UUID, Hit> lastHit = new ConcurrentHashMap<>();

    SwListener(MeteusSkyWars plugin) {
        this.plugin = plugin;
    }

    private Game game(Player p) {
        return plugin.games().of(p).orElse(null);
    }

    private boolean inLobby(Player p) {
        return p.getWorld().equals(plugin.lobby().world);
    }

    // ---- arriving and leaving -----------------------------------------------------------------------

    @EventHandler
    public void onJoin(PlayerJoinEvent event) {
        plugin.lobby().send(event.getPlayer());
    }

    /** From the lobby with a mode ("skywars:solo") the player goes straight into a match of it. */
    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (!event.join()) return;
        Player player = event.player();
        plugin.refreshStats(player);
        MeteusCore.get().link().takeArrivalHint(player).ifPresent(hint -> {
            String mode = hint.contains(":") ? hint.substring(hint.indexOf(':') + 1) : "";
            if (!mode.equals("solo") && !mode.equals("team")) return;
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (player.isOnline() && game(player) == null) plugin.games().joinMode(player, mode);
            }, 5L);
        });
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g != null) {
            g.leave(p);
            g.everyone.remove(p.getUniqueId());
        }
        lastHit.remove(p.getUniqueId());
        plugin.stats.remove(p.getUniqueId());
    }

    // ---- damage, deaths -----------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        if (inLobby(p)) {
            event.setCancelled(true);
            if (event.getCause() == EntityDamageEvent.DamageCause.VOID) plugin.lobby().send(p);
            return;
        }
        Game g = game(p);
        if (g == null || !g.isAlive(p) || g.state != Game.State.PLAYING) {
            event.setCancelled(true);
            return;
        }
        if (g.damageOff && event.getCause() != EntityDamageEvent.DamageCause.VOID) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.NORMAL, ignoreCancelled = true)
    public void onHit(EntityDamageByEntityEvent event) {
        if (!(event.getEntity() instanceof Player victim)) return;
        Player attacker = null;
        if (event.getDamager() instanceof Player p) attacker = p;
        else if (event.getDamager() instanceof Projectile pr && pr.getShooter() instanceof Player p) attacker = p;
        if (attacker == null) return;
        Game g = game(victim);
        if (g == null || game(attacker) != g || !g.isAlive(attacker)) {
            event.setCancelled(true);
            return;
        }
        if (!g.map.friendlyFire() && g.map.teamSize() > 1 && g.sameTeam(attacker, victim) && !attacker.equals(victim)) {
            event.setCancelled(true);
            return;
        }
        // SkyWarsReloaded: snowballs and eggs hurt.
        if (event.getDamager() instanceof Snowball) event.setDamage(plugin.content().settings.snowballDamage());
        else if (event.getDamager() instanceof Egg) event.setDamage(plugin.content().settings.eggDamage());
        if (!attacker.equals(victim)) lastHit.put(victim.getUniqueId(), new Hit(attacker.getUniqueId(), System.currentTimeMillis()));
    }

    @EventHandler(ignoreCancelled = true)
    public void onWindKnockback(com.destroystokyo.paper.event.entity.EntityKnockbackByEntityEvent event) {
        if (!(event.getHitBy() instanceof org.bukkit.entity.AbstractWindCharge wc)) return;
        if (!(event.getEntity() instanceof Player victim)) return;
        if (!(wc.getShooter() instanceof Player attacker)) return;
        Game g = game(victim);
        if (g == null || game(attacker) != g || !g.isAlive(attacker) || g.state != Game.State.PLAYING || g.damageOff) {
            event.setCancelled(true);
            return;
        }
        if (!g.map.friendlyFire() && g.map.teamSize() > 1 && g.sameTeam(attacker, victim) && !attacker.equals(victim)) {
            event.setCancelled(true);
            return;
        }
        if (!attacker.equals(victim)) {
            lastHit.put(victim.getUniqueId(), new Hit(attacker.getUniqueId(), System.currentTimeMillis()));
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onWindExplode(org.bukkit.event.entity.EntityExplodeEvent event) {
        if (event.getEntity() instanceof org.bukkit.entity.AbstractWindCharge) {
            event.blockList().clear();
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onTridentLaunch(org.bukkit.event.entity.ProjectileLaunchEvent event) {
        if (!(event.getEntity() instanceof org.bukkit.entity.Trident trident)) return;
        if (!(trident.getShooter() instanceof Player shooter)) return;
        Game g = game(shooter);
        if (g == null || !trident.getItemStack().containsEnchantment(org.bukkit.enchantments.Enchantment.LOYALTY)) return;
        int killY = plugin.content().settings.quickDeathY();
        Bukkit.getScheduler().runTaskTimer(plugin, task -> {
            if (!trident.isValid() || trident.isDead() || trident.isInBlock()) {
                task.cancel();
                return;
            }
            if (trident.getLocation().getY() < killY) {
                task.cancel();
                if (g.isAlive(shooter) && g.state == Game.State.PLAYING) {
                    shooter.getInventory().addItem(trident.getItemStack());
                    shooter.playSound(shooter.getLocation(), org.bukkit.Sound.ITEM_TRIDENT_RETURN, 1.0f, 1.0f);
                }
                trident.remove();
            }
        }, 5L, 5L);
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onDeath(PlayerDeathEvent event) {
        Player p = event.getPlayer();
        event.deathMessage(null);
        Game g = game(p);
        if (g == null || !g.isAlive(p) || g.state != Game.State.PLAYING) {
            // Not in a running match (lobby, cage, after the end): nothing is lost, back to the same spot.
            event.getDrops().clear();
            event.setKeepInventory(true);
            event.setKeepLevel(true);
            return;
        }
        event.setKeepInventory(false);
        event.setDroppedExp(0);
        Player killer = p.getKiller();
        if (killer == null) {
            Hit hit = lastHit.get(p.getUniqueId());
            if (hit != null && System.currentTimeMillis() - hit.at() < KILL_CREDIT_MS) killer = Bukkit.getPlayer(hit.by());
        }
        lastHit.remove(p.getUniqueId());
        g.out(p, killer, false);
    }

    @EventHandler
    public void onRespawn(PlayerRespawnEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g != null && g.cageOf(p) != null) {
            event.setRespawnLocation(g.cageOf(p));
        } else if (g != null && g.spectating(p)) {
            event.setRespawnLocation(g.spectateLocation());
            Bukkit.getScheduler().runTask(plugin, () -> {
                if (p.isOnline() && game(p) == g) g.spectate(p);
            });
        } else {
            event.setRespawnLocation(plugin.lobby().spawn());
            Bukkit.getScheduler().runTask(plugin, () -> {
                if (p.isOnline() && game(p) == null) plugin.lobby().send(p);
            });
        }
    }

    /** SkyWarsReloaded's quick death: below the line you are out at once. */
    @EventHandler(ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        if (event.getTo().getBlockY() == event.getFrom().getBlockY()) return;
        Player p = event.getPlayer();
        if (inLobby(p)) {
            if (event.getTo().getY() < p.getWorld().getMinHeight()) plugin.lobby().send(p);
            return;
        }
        Game g = game(p);
        if (g == null || event.getTo().getY() >= plugin.content().settings.quickDeathY()) return;
        if (g.isAlive(p) && g.state == Game.State.PLAYING) {
            p.setHealth(0);
        } else if (g.state == Game.State.WAITING || g.state == Game.State.STARTING) {
            Location cage = g.cageOf(p.getUniqueId());
            p.teleport(cage != null ? cage.clone().add(0.5, 0.5, 0.5) : g.spectateLocation());
        } else if (g.spectating(p)) {
            p.teleport(g.spectateLocation());
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onRegain(EntityRegainHealthEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        Game g = game(p);
        if (g == null || !g.regenOff) return;
        if (event.getRegainReason() == EntityRegainHealthEvent.RegainReason.SATIATED
            || event.getRegainReason() == EntityRegainHealthEvent.RegainReason.REGEN) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onFood(FoodLevelChangeEvent event) {
        if (!(event.getEntity() instanceof Player p)) return;
        Game g = game(p);
        if (g == null || g.state != Game.State.PLAYING) event.setCancelled(true);
    }

    // ---- blocks, items ------------------------------------------------------------------------------

    private boolean frozen(Player p) {
        if (p.getGameMode() == GameMode.CREATIVE && MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false)) return false;
        Game g = game(p);
        return g == null || !g.isAlive(p) || g.state != Game.State.PLAYING;
    }

    @EventHandler(ignoreCancelled = true)
    public void onBreak(BlockBreakEvent event) {
        if (frozen(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        if (frozen(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onInteract(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL) return;
        String action = Items.action(event.getItem());
        if (action == null) return;
        event.setCancelled(true);
        if (event.getHand() != org.bukkit.inventory.EquipmentSlot.HAND) return;
        Player p = event.getPlayer();
        Game g = game(p);
        switch (action) {
            case "vote" -> { if (g != null) plugin.votes().open(p, g); }
            case "kit" -> { if (g != null) plugin.votes().kits(p, g); }
            case "leave" -> plugin.games().leave(p);
            case "play" -> plugin.games().openModes(p);
            case "cosmetics" -> MeteusCore.get().cosmetics().open(p);
            case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
            default -> { }
        }
        Sounds.click(p);
    }

    @EventHandler(ignoreCancelled = true)
    public void onClick(InventoryClickEvent event) {
        if (Items.action(event.getCurrentItem()) != null || Items.action(event.getCursor()) != null) event.setCancelled(true);
        if (event.getClick() == org.bukkit.event.inventory.ClickType.NUMBER_KEY && event.getWhoClicked() instanceof Player p
            && Items.action(p.getInventory().getItem(event.getHotbarButton())) != null) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent event) {
        if (Items.action(event.getItemDrop().getItemStack()) != null) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onSwap(PlayerSwapHandItemsEvent event) {
        if (Items.action(event.getMainHandItem()) != null || Items.action(event.getOffHandItem()) != null) event.setCancelled(true);
    }

    // ---- commands in a match ------------------------------------------------------------------------

    /** In a match only the allowed commands (SkyWarsReloaded's exceptions: msg, r, sw quit) and leaving work. */
    @EventHandler(ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null || !g.isAlive(p) || g.state != Game.State.PLAYING) return;
        if (MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false)) return;
        String line = event.getMessage().substring(1).toLowerCase(Locale.ROOT).strip();
        String label = line.split(" ")[0];
        if (label.contains(":")) label = label.substring(label.indexOf(':') + 1);
        for (String allowed : plugin.content().settings.commandsAllowedInGame()) {
            String a = allowed.toLowerCase(Locale.ROOT);
            if (line.equals(a) || line.startsWith(a + " ") || label.equals(a)) return;
        }
        if (label.equals("leave") || label.equals("sw") || label.equals("skywars") || label.equals("스카이워즈") || label.equals("나가기")) return;
        event.setCancelled(true);
        p.sendMessage(plugin.msg("game.command-blocked"));
    }
}
