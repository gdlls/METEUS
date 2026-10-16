package com.andrei1058.bedwars.arena.upgrades;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.configuration.ConfigPath;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.scheduler.BukkitRunnable;

import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ThreadLocalRandom;

import static com.andrei1058.bedwars.BedWars.config;
import static com.andrei1058.bedwars.BedWars.plugin;

public class HealPoolTask extends BukkitRunnable {

    private ITeam bwt;
    private int maxX, minX, maxY, minY, maxZ, minZ;
    private IArena arena;

    // Creation/removal can be triggered by arena lifecycle callbacks while a
    // scheduled run is finishing.  Copy-on-write keeps lifecycle iteration
    // safe; the list is tiny and writes are rare.
    private static final List<HealPoolTask> healPoolTasks = new CopyOnWriteArrayList<>();

    public HealPoolTask(ITeam bwt){
        this.bwt = bwt;
        if (bwt == null || bwt.getSpawn() == null){
            removeForTeam(this.bwt);
            cancel();
            return;
        }
        int radius = bwt.getArena().getConfig().getInt(ConfigPath.ARENA_ISLAND_RADIUS);
        Location teamspawn = bwt.getSpawn();
        this.maxX = (teamspawn.getBlockX() + radius);
        this.minX = (teamspawn.getBlockX() - radius);
        this.maxY = (teamspawn.getBlockY() + radius);
        this.minY = (teamspawn.getBlockY() - radius);
        this.maxZ = (teamspawn.getBlockZ() + radius);
        this.minZ = (teamspawn.getBlockZ() - radius);
        this.arena = bwt.getArena();
        // Bukkit world, block and player APIs are not async-safe.  The old
        // asynchronous task could race a reset/unload and corrupt world state
        // or throw from CraftWorld.  Keep the original 80-tick cadence while
        // running on the owning server thread, and avoid Location allocation
        // for non-effect blocks below.
        this.runTaskTimer(plugin, 0, 80L);
        healPoolTasks.add(this);
    }

    @Override
    public void run(){
        //null checks
        if ((bwt == null) || (bwt.getSpawn() == null) || (arena == null) || arena.getWorld() == null){
            healPoolTasks.remove(this);
            cancel();
            return;
        }

        World world = arena.getWorld();
        boolean teamOnly = config.getBoolean(ConfigPath.GENERAL_CONFIGURATION_HEAL_POOL_SEEN_TEAM_ONLY);
        for (int x = minX; x <= maxX; x++) {
            for (int y = minY; y <= maxY; y++) {
                for (int z = minZ; z <= maxZ; z++) {
                    // getBlockAt is allocation-free compared with creating a
                    // Location for every voxel.  Construct the effect
                    // location only for the roughly 1/9 sampled air blocks.
                    if (world.getBlockAt(x, y, z).getType() != Material.AIR
                            || ThreadLocalRandom.current().nextInt(9) != 0) {
                        continue;
                    }
                    Location effectLocation = new Location(world, x + .5, y + .5, z + .5);
                    if (teamOnly) {
                        for (Player p : bwt.getMembers()) {
                            BedWars.nms.playVillagerEffect(p, effectLocation);
                        }
                    } else {
                        for (Player p : arena.getPlayers()) {
                            BedWars.nms.playVillagerEffect(p, effectLocation);
                        }
                    }
                }
            }
        }
    }

    public static boolean exists(IArena arena, ITeam bwt){
        if (healPoolTasks.isEmpty()) return false;
        for (HealPoolTask hpt : healPoolTasks) {
            if (hpt != null && hpt.getArena() == arena && hpt.getBwt() == bwt) return true;
        }
        return false;
    }
    public static void removeForArena(IArena a){
        if (healPoolTasks.isEmpty() || a == null) return;
        for (HealPoolTask hpt: healPoolTasks) {
            if (hpt == null) continue;
            if (hpt.getArena() != null && hpt.getArena().equals(a)){
                hpt.cancel();
                healPoolTasks.remove(hpt);
            }
        }
    }

    public  static void removeForArena(String a){
        if (healPoolTasks == null || healPoolTasks.isEmpty()  || (a == null)) return;
        for (HealPoolTask hpt: healPoolTasks) {
            if (hpt == null) continue;
            if (hpt.getArena() != null && a.equals(hpt.getArena().getWorldName())){
                hpt.cancel();
                healPoolTasks.remove(hpt);
            }
        }
    }

    public  static void removeForTeam(ITeam team){
        if (healPoolTasks == null || healPoolTasks.isEmpty()  || (team == null)) return;
        for (HealPoolTask hpt:healPoolTasks) {
            if (hpt == null) continue;
            if (hpt.getBwt() != null && hpt.getBwt().equals(team)){
                hpt.cancel();
                healPoolTasks.remove(hpt);
            }
        }
    }

    public ITeam getBwt() {return bwt;}

    public IArena getArena() {return arena;}
}
