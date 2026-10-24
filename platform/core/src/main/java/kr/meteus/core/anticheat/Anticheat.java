package kr.meteus.core.anticheat;

import io.papermc.paper.event.entity.EntityKnockbackEvent;
import io.papermc.paper.event.player.PlayerArmSwingEvent;
import java.lang.reflect.Method;
import java.util.Collection;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.entity.AbstractWindCharge;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.ProjectileHitEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRiptideEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.permissions.PermissionAttachment;

/**
 * The bridge to the embedded Grim: a game turns specific checks off for a player while it does
 * something Grim cannot predict (Combo knockback, later launch pads and TNT jumps) and turns them
 * back on afterwards. Exemptions are Grim's own per-check permissions ({@code grim.exempt.<check>});
 * Grim reads them when told to refresh, through its service API (looked up by name, so modules do
 * not need Grim on their classpath). Without Grim this does nothing.
 */
public final class Anticheat implements Listener {
    private static final String API = "ac.grim.grimac.api.GrimAbstractAPI";
    public static final java.util.List<String> MOVEMENT_CHECKS = java.util.List.of("Simulation", "GroundSpoof", "NoFall", "Knockback", "Timer");

    private final MeteusCore core;
    private final Map<UUID, PermissionAttachment> exempt = new ConcurrentHashMap<>();
    private final Map<UUID, PermissionAttachment> timed = new ConcurrentHashMap<>();
    private final Map<UUID, Long> timedUntil = new ConcurrentHashMap<>();

    public Anticheat(MeteusCore core) {
        this.core = core;
    }

    /** Turns off these checks (Grim check config names, e.g. "Simulation", "Knockback") until {@link #restore}. */
    public void exempt(Player player, Collection<String> checks) {
        restore(player);
        PermissionAttachment attachment = player.addAttachment(core);
        for (String check : checks) attachment.setPermission("grim.exempt." + check.toLowerCase(Locale.ROOT), true);
        exempt.put(player.getUniqueId(), attachment);
        refresh(player);
    }

    /** Temporarily turns off movement/knockback checks for {@code ticks} (launch pads, double-jumps, TNT/fireball jumps, cage drops). */
    public void exemptForTicks(Player player, int ticks) {
        exemptForTicks(player, MOVEMENT_CHECKS, ticks);
    }

    /** Temporarily turns off {@code checks} for {@code ticks} without disturbing permanent kit exemptions. */
    public void exemptForTicks(Player player, Collection<String> checks, int ticks) {
        if (player == null || ticks <= 0) return;
        UUID uuid = player.getUniqueId();
        long until = System.currentTimeMillis() + ticks * 50L;
        timedUntil.merge(uuid, until, Math::max);
        PermissionAttachment prev = timed.remove(uuid);
        if (prev != null) player.removeAttachment(prev);
        PermissionAttachment attachment = player.addAttachment(core);
        for (String check : checks) attachment.setPermission("grim.exempt." + check.toLowerCase(Locale.ROOT), true);
        timed.put(uuid, attachment);
        refresh(player);
        Bukkit.getScheduler().runTaskLater(core, () -> {
            if (System.currentTimeMillis() + 25L < timedUntil.getOrDefault(uuid, 0L)) return;
            timedUntil.remove(uuid);
            PermissionAttachment removed = timed.remove(uuid);
            if (removed != null && player.isOnline()) {
                player.removeAttachment(removed);
                refresh(player);
            }
        }, ticks);
    }

    public boolean exempted(Player player) {
        UUID u = player.getUniqueId();
        return exempt.containsKey(u) || timed.containsKey(u);
    }

    public void restore(Player player) {
        PermissionAttachment attachment = exempt.remove(player.getUniqueId());
        if (attachment == null) return;
        player.removeAttachment(attachment);
        refresh(player);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        UUID u = event.getPlayer().getUniqueId();
        exempt.remove(u);
        timed.remove(u);
        timedUntil.remove(u);
        quiet.remove(u);
    }

    // ---- quiet situations -------------------------------------------------------------------------
    //
    // Grim replays the whole client simulation on every movement packet. In a place where no fight can
    // happen - the hub lobby, the build server, a spectator - that simulation can never catch anything
    // a player could gain from, so it is turned off there and switched back on the moment the player is
    // back in a competitive area. Gamemode alone is not a signal: TNTRun plays in ADVENTURE, so an
    // ADVENTURE check would exempt a whole match (flying in TNTRun is exactly what Grim has to catch).

    private final Map<UUID, PermissionAttachment> quiet = new ConcurrentHashMap<>();

    /** True where nothing competitive can happen: the hub role, the build role, or a spectator. */
    public static boolean quiet(Player player) {
        if (player.getGameMode() == org.bukkit.GameMode.SPECTATOR) return true;
        String role = kr.meteus.common.Meteus.role();
        return role.equals("lobby") || role.equals("build");
    }

    private void applyQuiet(Player player) {
        UUID uuid = player.getUniqueId();
        boolean wanted = quiet(player);
        boolean have = quiet.containsKey(uuid);
        if (wanted == have) return;
        if (wanted) {
            PermissionAttachment attachment = player.addAttachment(core);
            for (String check : MOVEMENT_CHECKS) attachment.setPermission("grim.exempt." + check.toLowerCase(Locale.ROOT), true);
            quiet.put(uuid, attachment);
        } else {
            PermissionAttachment attachment = quiet.remove(uuid);
            if (attachment != null) player.removeAttachment(attachment);
        }
        refresh(player);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onJoinQuiet(org.bukkit.event.player.PlayerJoinEvent event) {
        Bukkit.getScheduler().runTask(core, () -> applyQuiet(event.getPlayer()));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onGameModeQuiet(org.bukkit.event.player.PlayerGameModeChangeEvent event) {
        Bukkit.getScheduler().runTask(core, () -> applyQuiet(event.getPlayer()));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onWorldQuiet(org.bukkit.event.player.PlayerChangedWorldEvent event) {
        applyQuiet(event.getPlayer());
    }

    /** 1.21+ wind charges propel nearby players; exempt them from Grim movement prediction checks. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onWindChargeHit(ProjectileHitEvent event) {
        if (!(event.getEntity() instanceof AbstractWindCharge windCharge)) return;
        var loc = windCharge.getLocation();
        if (loc.getWorld() == null) return;
        for (Entity nearby : loc.getWorld().getNearbyEntities(loc, 5.0, 5.0, 5.0)) {
            if (nearby instanceof Player p) exemptForTicks(p, 60);
        }
    }

    /** Explosion knockback (Wind Charge, Mace Wind Burst, TNT/Fireball) exemptions. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onExplosionKnockback(EntityKnockbackEvent event) {
        if (event.getEntity() instanceof Player p && event.getCause() == EntityKnockbackEvent.Cause.EXPLOSION) {
            exemptForTicks(p, 60);
        }
    }

    /** 1.21.11 Spear Lunge enchantment propels the player forward/upward on jab swing. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onLungeSwing(PlayerArmSwingEvent event) {
        Player p = event.getPlayer();
        ItemStack hand = p.getInventory().getItem(event.getHand());
        if (hand != null && hand.getEnchantmentLevel(Enchantment.LUNGE) > 0) {
            exemptForTicks(p, 40);
        }
    }

    /** 1.21 Mace Wind Burst and 1.21.11 Spear Lunge combat hits. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onModernWeaponHit(EntityDamageByEntityEvent event) {
        if (!(event.getDamager() instanceof Player attacker)) return;
        ItemStack weapon = attacker.getInventory().getItemInMainHand();
        if (weapon.getEnchantmentLevel(Enchantment.LUNGE) > 0) {
            exemptForTicks(attacker, 40);
        }
        if (weapon.getEnchantmentLevel(Enchantment.WIND_BURST) > 0) {
            exemptForTicks(attacker, 60);
            if (event.getEntity() instanceof Player victim) exemptForTicks(victim, 60);
            var loc = event.getEntity().getLocation();
            if (loc.getWorld() != null) {
                for (Entity nearby : loc.getWorld().getNearbyEntities(loc, 4.5, 4.5, 4.5)) {
                    if (nearby instanceof Player p) exemptForTicks(p, 60);
                }
            }
        }
    }

    /** Trident Riptide launch exemption. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onRiptide(PlayerRiptideEvent event) {
        exemptForTicks(event.getPlayer(), 60);
    }

    private void refresh(Player player) {
        try {
            for (Class<?> service : Bukkit.getServicesManager().getKnownServices()) {
                if (!service.getName().equals(API)) continue;
                Object api = Bukkit.getServicesManager().load(service);
                Object user = service.getMethod("getGrimUser", Player.class).invoke(api, player);
                if (user == null) return;
                Method update = user.getClass().getMethod("updatePermissions");
                update.invoke(user);
                return;
            }
        } catch (ReflectiveOperationException | RuntimeException e) {
            core.getLogger().warning("Could not refresh anticheat exemptions of " + player.getName() + ": " + e);
        }
    }
}
