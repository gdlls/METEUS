package com.andrei1058.bedwars.listeners;

import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.configuration.ConfigPath;
import com.andrei1058.bedwars.arena.Arena;
import com.andrei1058.bedwars.arena.LastHit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Fireball;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.ExplosionPrimeEvent;
import org.bukkit.event.entity.ProjectileHitEvent;
import org.bukkit.projectiles.ProjectileSource;
import org.bukkit.util.Vector;

import java.util.*;

import static com.andrei1058.bedwars.BedWars.config;
import static com.andrei1058.bedwars.BedWars.getAPI;

public class FireballListener implements Listener {

    private final double fireballExplosionSize;
    private final boolean fireballMakeFire;
    private final double fireballHorizontal;
    private final double fireballVertical;

    private final double damageSelf;
    private final double damageEnemy;
    private final double damageTeammates;

    public FireballListener() {
        this.fireballExplosionSize = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_EXPLOSION_SIZE);
        this.fireballMakeFire = config.getYml().getBoolean(ConfigPath.GENERAL_FIREBALL_MAKE_FIRE);
        this.fireballHorizontal = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_KNOCKBACK_HORIZONTAL) * -1;
        this.fireballVertical = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_KNOCKBACK_VERTICAL);

        this.damageSelf = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_DAMAGE_SELF);
        this.damageEnemy = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_DAMAGE_ENEMY);
        this.damageTeammates = config.getYml().getDouble(ConfigPath.GENERAL_FIREBALL_DAMAGE_TEAMMATES);
    }

    @EventHandler
    public void fireballHit(ProjectileHitEvent e) {
        if (e.getEntity() instanceof org.bukkit.entity.AbstractWindCharge windCharge) {
            if (!(windCharge.getShooter() instanceof Player source)) return;
            IArena arena = Arena.getArenaByPlayer(source);
            if (arena == null) return;
            ITeam sourceTeam = arena.getTeam(source);
            if (sourceTeam == null) return;
            Location loc = windCharge.getLocation();
            World w = loc.getWorld();
            if (w == null) return;
            for (Entity entity : w.getNearbyEntities(loc, 4.5, 4.5, 4.5)) {
                if (!(entity instanceof Player player)) continue;
                if (!getAPI().getArenaUtil().isPlaying(player)) continue;
                kr.meteus.core.MeteusCore.get().anticheat().exemptForTicks(player, 60);
                ITeam playerTeam = arena.getTeam(player);
                if (playerTeam != null && !playerTeam.equals(sourceTeam)) {
                    LastHit lh = LastHit.getLastHit(player);
                    if (lh != null) {
                        lh.setDamager(source);
                        lh.setTime(System.currentTimeMillis());
                    } else {
                        new LastHit(player, source, System.currentTimeMillis());
                    }
                }
            }
            return;
        }
        if(!(e.getEntity() instanceof Fireball)) return;
        Location location = e.getEntity().getLocation();

        ProjectileSource projectileSource = e.getEntity().getShooter();
        if(!(projectileSource instanceof Player)) return;
        Player source = (Player) projectileSource;

        IArena arena = Arena.getArenaByPlayer(source);
        if (arena == null) return;
        // The source team is stable for the lifetime of this synchronous hit
        // event.  Resolve it once instead of doing a map lookup for every
        // nearby player, and avoid a null-team failure for stale projectiles.
        ITeam sourceTeam = arena.getTeam(source);
        if (sourceTeam == null) return;

        Vector vector = location.toVector();

        World world = location.getWorld();

        assert world != null;
        Collection<Entity> nearbyEntities = world
                .getNearbyEntities(location, fireballExplosionSize, fireballExplosionSize, fireballExplosionSize);
        for(Entity entity : nearbyEntities) {
            if(!(entity instanceof Player)) continue;
            Player player = (Player) entity;
            if(!getAPI().getArenaUtil().isPlaying(player)) continue;


            // Vector.subtract mutates its receiver.  The old code mutated the
            // explosion vector on the first player, so knockback for every
            // later player depended on iteration order.  Clone the center for
            // each target while retaining the existing normalisation/scaling
            // order and therefore the single-target physics contract.
            Vector normalizedVector = vector.clone().subtract(player.getLocation().toVector()).normalize();
            Vector horizontalVector = normalizedVector.multiply(fireballHorizontal);
            double y = normalizedVector.getY();
            if(y < 0 ) y += 1.5;
            if(y <= 0.5) {
                y = fireballVertical*1.5; // kb for not jumping
            } else {
                y = y*fireballVertical*1.5; // kb for jumping
            }
            kr.meteus.core.MeteusCore.get().anticheat().exemptForTicks(player, 60);
            player.setVelocity(horizontalVector.setY(y));

            LastHit lh = LastHit.getLastHit(player);
            if (lh != null) {
                lh.setDamager(source);
                lh.setTime(System.currentTimeMillis());
            } else {
                new LastHit(player, source, System.currentTimeMillis());
            }

            if(player.equals(source)) {
                if(damageSelf > 0) {
                    player.damage(damageSelf); // damage shooter
                }
            } else {
                ITeam playerTeam = arena.getTeam(player);
                if (playerTeam == null) continue;
                if (playerTeam.equals(sourceTeam)) {
                    if(damageTeammates > 0) {
                        player.damage(damageTeammates); // damage teammates
                    }
                } else if (damageEnemy > 0) {
                    player.damage(damageEnemy); // damage enemies
                }
            }
        }
    }


    @EventHandler
    public void fireballDirectHit(EntityDamageByEntityEvent e) {
        if (e.getDamager() instanceof org.bukkit.entity.AbstractWindCharge) return;
        if(!(e.getDamager() instanceof Fireball)) return;
        if(!(e.getEntity() instanceof Player)) return;

        if(Arena.getArenaByPlayer((Player) e.getEntity()) == null) return;

        e.setCancelled(true);
    }

    @EventHandler
    public void fireballPrime(ExplosionPrimeEvent e) {
        if (e.getEntity() instanceof org.bukkit.entity.AbstractWindCharge) return;
        if(!(e.getEntity() instanceof Fireball)) return;
        ProjectileSource shooter = ((Fireball)e.getEntity()).getShooter();
        if(!(shooter instanceof Player)) return;
        Player player = (Player) shooter;

        if(Arena.getArenaByPlayer(player) == null) return;

        e.setFire(fireballMakeFire);
    }

    @EventHandler(ignoreCancelled = true)
    public void onWindKnockback(com.destroystokyo.paper.event.entity.EntityKnockbackByEntityEvent e) {
        if (!(e.getHitBy() instanceof org.bukkit.entity.AbstractWindCharge wc)) return;
        if (!(e.getEntity() instanceof Player target)) return;
        if (!(wc.getShooter() instanceof Player shooter)) return;
        if (target.equals(shooter)) return;
        IArena arena = Arena.getArenaByPlayer(shooter);
        if (arena == null) return;
        ITeam shooterTeam = arena.getTeam(shooter);
        if (shooterTeam != null && shooterTeam.equals(arena.getTeam(target))) {
            e.setCancelled(true);
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onTridentLaunch(org.bukkit.event.entity.ProjectileLaunchEvent e) {
        if (!(e.getEntity() instanceof org.bukkit.entity.Trident trident)) return;
        if (!(trident.getShooter() instanceof Player shooter)) return;
        IArena arena = Arena.getArenaByPlayer(shooter);
        if (arena == null) return;
        if (!trident.getItemStack().containsEnchantment(org.bukkit.enchantments.Enchantment.LOYALTY)) return;
        int killY = arena.getConfig().getInt(ConfigPath.ARENA_Y_LEVEL_KILL);
        org.bukkit.Bukkit.getScheduler().runTaskTimer(com.andrei1058.bedwars.BedWars.plugin, task -> {
            if (!trident.isValid() || trident.isDead() || trident.isInBlock()) {
                task.cancel();
                return;
            }
            if (trident.getLocation().getY() < killY) {
                task.cancel();
                if (arena.isPlayer(shooter) && !arena.isReSpawning(shooter)) {
                    shooter.getInventory().addItem(trident.getItemStack());
                    shooter.playSound(shooter.getLocation(), org.bukkit.Sound.ITEM_TRIDENT_RETURN, 1.0f, 1.0f);
                }
                trident.remove();
            }
        }, 5L, 5L);
    }

}
