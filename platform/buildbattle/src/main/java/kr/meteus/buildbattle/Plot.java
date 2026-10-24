package kr.meteus.buildbattle;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CopyOnWriteArrayList;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Particle;
import org.bukkit.World;
import org.bukkit.WeatherType;
import org.bukkit.block.Biome;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;

/** A building plot (BuildBattle's Plot): its box, members, points and the options set on it. */
final class Plot {
    /** BuildBattle's plot times: the world's, day, sunset, night, sunrise. */
    enum Time {
        WORLD(-1), DAY(1000), SUNSET(12000), NIGHT(13000), SUNRISE(23000);

        final long ticks;

        Time(long ticks) {
            this.ticks = ticks;
        }
    }

    record PlacedParticle(Particle particle, Location at) {}

    final int index;
    final int minX, minY, minZ, maxX, maxY, maxZ;
    final List<UUID> members = new CopyOnWriteArrayList<>();
    final List<PlacedParticle> particles = new CopyOnWriteArrayList<>();
    int points;
    Time time = Time.WORLD;
    WeatherType weather = WeatherType.CLEAR;
    int mobs;

    Plot(int index, List<int[]> corners) {
        this.index = index;
        int[] a = corners.get(0), b = corners.get(1);
        minX = Math.min(a[0], b[0]);
        minY = Math.min(a[1], b[1]);
        minZ = Math.min(a[2], b[2]);
        maxX = Math.max(a[0], b[0]);
        maxY = Math.max(a[1], b[1]);
        maxZ = Math.max(a[2], b[2]);
    }

    boolean contains(Location l) {
        return contains(l.getBlockX(), l.getBlockY(), l.getBlockZ());
    }

    boolean contains(int x, int y, int z) {
        return x >= minX && x <= maxX && y >= minY && y <= maxY && z >= minZ && z <= maxZ;
    }

    boolean containsWithMargin(Location l, double m) {
        return l.getX() >= minX - m && l.getX() <= maxX + 1 + m && l.getY() >= minY - m && l.getY() <= maxY + 1 + m && l.getZ() >= minZ - m
            && l.getZ() <= maxZ + 1 + m;
    }

    boolean member(Player p) {
        return members.contains(p.getUniqueId());
    }

    /** BuildBattle: the centre, raised until two blocks of air (and above anything built over it). */
    Location teleport(World w) {
        int cx = (minX + maxX) / 2, cz = (minZ + maxZ) / 2;
        int y = minY + 1;
        int top = y;
        for (int yy = minY + 1; yy <= maxY; yy++) {
            if (!w.getBlockAt(cx, yy, cz).getType().isAir() && w.getBlockAt(cx, yy, cz).getType() != Material.BARRIER) top = yy + 1;
        }
        y = Math.max(y, top);
        while (y < maxY + 2 && (!w.getBlockAt(cx, y, cz).getType().isAir() || !w.getBlockAt(cx, y + 1, cz).getType().isAir())) y++;
        return new Location(w, cx + 0.5, y, cz + 0.5);
    }

    /** The floor: the lowest layer of the plot. */
    void floor(World w, Material m) {
        for (int x = minX; x <= maxX; x++) for (int z = minZ; z <= maxZ; z++) w.getBlockAt(x, minY, z).setType(m, false);
    }

    void biome(World w, Biome biome) {
        for (int x = minX; x <= maxX; x += 4) for (int z = minZ; z <= maxZ; z += 4) for (int y = minY; y <= maxY; y += 4) w.setBiome(x, y, z, biome);
        for (int cx = minX >> 4; cx <= maxX >> 4; cx++) for (int cz = minZ >> 4; cz <= maxZ >> 4; cz++) w.refreshChunk(cx, cz);
    }

    /** Back to an empty plot with the default floor (BuildBattle's plot reset). */
    void reset(World w, Material floor) {
        for (int x = minX; x <= maxX; x++) for (int y = minY + 1; y <= maxY; y++) for (int z = minZ; z <= maxZ; z++) {
            var b = w.getBlockAt(x, y, z);
            if (!b.getType().isAir()) b.setType(Material.AIR, false);
        }
        floor(w, floor);
        particles.clear();
        org.bukkit.util.BoundingBox box = new org.bukkit.util.BoundingBox(minX - 1, minY, minZ - 1, maxX + 1, maxY + 1, maxZ + 1);
        for (Entity e : w.getNearbyEntities(box)) {
            if (!(e instanceof Player) && !e.getPersistentDataContainer().getKeys().stream()
                .anyMatch(k -> k.getNamespace().equals("meteus"))) e.remove();
        }
        mobs = 0;
        time = Time.WORLD;
        weather = WeatherType.CLEAR;
    }

    /** What viewers of this plot see: its time and weather. */
    void show(Player viewer) {
        if (time == Time.WORLD) viewer.resetPlayerTime();
        else viewer.setPlayerTime(time.ticks, false);
        viewer.setPlayerWeather(weather);
    }
}
