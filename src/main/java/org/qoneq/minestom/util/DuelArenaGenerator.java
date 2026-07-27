package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.generator.Generator;
import net.minestom.server.world.biome.Biome;

/**
 * Procedural generator for the 150×150 duel arena, shared by the pooled (UHC/CRYSTAL/MACE) and the
 * shared (SWORD/AXE/…) duel instances so every duel looks identical.
 *
 * <p>Centred on the origin (columns x,z ∈ [-75, 74]). Each column, top-down:
 * <ul>
 *   <li>y = 0: a flat surface randomly noised between grass, lime terracotta and green terracotta;</li>
 *   <li>y = -1, -2: dirt;</li>
 *   <li>y = -3 … -63: stone;</li>
 *   <li>y = -64: bedrock.</li>
 * </ul>
 * The outer {@value #WALL_THICKNESS}-block ring rises as a solid barrier wall from y = 1 to
 * y = {@value #CEILING_Y}, and a barrier ceiling caps the whole footprint at y = {@value #CEILING_Y},
 * sealing the arena.
 */
public final class DuelArenaGenerator {
    /** Half extent: the arena spans x,z ∈ [-HALF, HALF) = 150 blocks centred on the origin. */
    public static final int HALF = 75;
    public static final int WALL_THICKNESS = 3;
    public static final int CEILING_Y = 100;
    public static final int BEDROCK_Y = -64;
    public static final int SURFACE_Y = 0;

    private static final Block[] SURFACE = {
            Block.GRASS_BLOCK, Block.LIME_TERRACOTTA, Block.GREEN_TERRACOTTA
    };

    private DuelArenaGenerator() {
    }

    public static Generator create() {
        return unit -> {
            Point start = unit.absoluteStart();
            int cx0 = start.blockX();
            int cz0 = start.blockZ();
            // Clamp this chunk's footprint to the arena bounds (exclusive upper).
            int x0 = Math.max(cx0, -HALF);
            int x1 = Math.min(cx0 + 16, HALF);
            int z0 = Math.max(cz0, -HALF);
            int z1 = Math.min(cz0 + 16, HALF);
            if (x0 >= x1 || z0 >= z1) {
                return; // chunk entirely outside the arena — leave it void
            }

            var mod = unit.modifier();
            mod.fillBiome(Biome.PLAINS);

            // Sub-surface: stone (y -63..-3) then dirt (y -2..-1) as cuboid fills (end-exclusive).
            mod.fill(new Vec(x0, -63, z0), new Vec(x1, -2, z1), Block.STONE);
            mod.fill(new Vec(x0, -2, z0), new Vec(x1, SURFACE_Y, z1), Block.DIRT);
            // Ceiling barrier across the whole footprint at y = CEILING_Y.
            mod.fill(new Vec(x0, CEILING_Y, z0), new Vec(x1, CEILING_Y + 1, z1), Block.BARRIER);

            for (int x = x0; x < x1; x++) {
                for (int z = z0; z < z1; z++) {
                    mod.setBlock(x, BEDROCK_Y, z, Block.BEDROCK);
                    mod.setBlock(x, SURFACE_Y, z, surfaceBlock(x, z));
                    if (isWall(x, z)) {
                        // Perimeter wall column: barrier y = 1..CEILING_Y-1 (meets the ceiling above).
                        mod.fill(new Vec(x, 1, z), new Vec(x + 1, CEILING_Y, z + 1), Block.BARRIER);
                    }
                }
            }
        };
    }

    /** True for the outer {@value #WALL_THICKNESS}-block ring of the arena. */
    public static boolean isWall(int x, int z) {
        return x < -HALF + WALL_THICKNESS || x >= HALF - WALL_THICKNESS
                || z < -HALF + WALL_THICKNESS || z >= HALF - WALL_THICKNESS;
    }

    /** Deterministic per-column pick so chunks always regenerate the same noised surface. */
    private static Block surfaceBlock(int x, int z) {
        int h = (x * 73856093) ^ (z * 19349663);
        h ^= (h >>> 13);
        return SURFACE[Math.floorMod(h, SURFACE.length)];
    }
}
