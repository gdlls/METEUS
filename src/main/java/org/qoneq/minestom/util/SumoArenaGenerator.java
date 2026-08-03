package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.generator.Generator;
import net.minestom.server.world.biome.Biome;

/**
 * Procedural generator for the Sumo duel arena.
 * Generates a circular platform with a radius of 10 blocks.
 */
public final class SumoArenaGenerator {
    public static final int RADIUS = 10;
    public static final int PLATFORM_Y = 64;

    private SumoArenaGenerator() {
    }

    public static Generator create() {
        return unit -> {
            Point start = unit.absoluteStart();
            int cx0 = start.blockX();
            int cz0 = start.blockZ();
            
            // Chunk bounds
            int x0 = cx0;
            int x1 = cx0 + 16;
            int z0 = cz0;
            int z1 = cz0 + 16;
            
            var mod = unit.modifier();
            mod.fillBiome(Biome.PLAINS);

            for (int x = x0; x < x1; x++) {
                for (int z = z0; z < z1; z++) {
                    // Check if the block is within the circle
                    if (x * x + z * z <= RADIUS * RADIUS) {
                        mod.setBlock(x, PLATFORM_Y, z, Block.GRASS_BLOCK);
                        mod.setBlock(x, PLATFORM_Y - 1, z, Block.DIRT);
                        mod.setBlock(x, PLATFORM_Y - 2, z, Block.DIRT);
                    }
                }
            }
        };
    }
}
