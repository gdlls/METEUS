package kr.meteus.pvp;

import kr.meteus.core.MeteusCore;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;

/**
 * Fight arenas, the PvP server's procedural layouts kept as in-memory templates and cloned per fight
 * (map damage disappears with the clone, so nothing is rolled back block by block):
 * <ul>
 *   <li>duel: 100x100 box, noised grass/terracotta floor at y=1, dirt to y=-63, bedrock at -64, a
 *       3-block barrier ring up to the barrier ceiling at y=310..312;</li>
 *   <li>sumo: grass platform of radius 10 at y=64 over the void.</li>
 * </ul>
 */
final class Arenas {
    static final String DUEL = "pvp_arena_duel";
    static final String SUMO = "pvp_arena_sumo";
    static final int HALF = 50;
    static final int WALL = 3;
    static final int CEILING_Y = 310;
    static final int SUMO_RADIUS = 10;
    static final int SUMO_Y = 64;
    private static final Material[] SURFACE = {Material.GRASS_BLOCK, Material.LIME_TERRACOTTA, Material.GREEN_TERRACOTTA};

    /** A leased arena with its two spawn points. */
    record Arena(World world, Location spawn1, Location spawn2, Kit kit) {}

    private final MeteusCore core;

    Arenas(MeteusCore core) {
        this.core = core;
    }

    /** Builds both templates (once, at start). */
    void build() {
        core.worlds().buildTemplate(DUEL, Arenas::buildDuel);
        core.worlds().buildTemplate(SUMO, Arenas::buildSumo);
    }

    Arena lease(Kit kit) {
        boolean sumo = kit == Kit.SUMO;
        World world = core.worlds().lease(sumo ? SUMO : DUEL);
        if (sumo) {
            return new Arena(world, new Location(world, 0.5, SUMO_Y + 1, -8.0, 0f, 0f), new Location(world, 0.5, SUMO_Y + 1, 8.0, 180f, 0f), kit);
        }
        return new Arena(world, new Location(world, 0.5, 2.0, -10.5, 0f, 0f), new Location(world, 0.5, 2.0, 10.5, 180f, 0f), kit);
    }

    void release(Arena arena) {
        if (arena == null) return;
        World world = arena.world();
        for (var player : world.getPlayers()) {
            // Anyone still inside (spectators, late respawns) goes back to the hub first.
            MeteusPvp.get().hub().send(player);
        }
        core.worlds().releaseQuietly(world);
    }

    /** Below this height a sumo fighter has fallen off. */
    static boolean fellOff(Location at) {
        return at.getY() < SUMO_Y - 6;
    }

    private static Material surface(int x, int z) {
        int h = (x * 73856093) ^ (z * 19349663);
        h ^= (h >>> 13);
        return SURFACE[Math.floorMod(h, SURFACE.length)];
    }

    private static void buildDuel(World world) {
        for (int x = -HALF; x < HALF; x++) {
            for (int z = -HALF; z < HALF; z++) {
                boolean wall = x < -HALF + WALL || x >= HALF - WALL || z < -HALF + WALL || z >= HALF - WALL;
                world.getBlockAt(x, -64, z).setType(Material.BEDROCK, false);
                for (int y = -63; y <= 0; y++) world.getBlockAt(x, y, z).setType(Material.DIRT, false);
                world.getBlockAt(x, 1, z).setType(surface(x, z), false);
                if (wall) {
                    for (int y = -64; y < CEILING_Y; y++) world.getBlockAt(x, y, z).setType(Material.BARRIER, false);
                }
                for (int y = CEILING_Y; y <= CEILING_Y + 2; y++) world.getBlockAt(x, y, z).setType(Material.BARRIER, false);
            }
        }
    }

    private static void buildSumo(World world) {
        for (int x = -SUMO_RADIUS; x <= SUMO_RADIUS; x++) {
            for (int z = -SUMO_RADIUS; z <= SUMO_RADIUS; z++) {
                if (x * x + z * z > SUMO_RADIUS * SUMO_RADIUS) continue;
                world.getBlockAt(x, SUMO_Y, z).setType(Material.GRASS_BLOCK, false);
                world.getBlockAt(x, SUMO_Y - 1, z).setType(Material.DIRT, false);
                world.getBlockAt(x, SUMO_Y - 2, z).setType(Material.DIRT, false);
            }
        }
    }
}
