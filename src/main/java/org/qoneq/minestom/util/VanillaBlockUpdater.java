package org.qoneq.minestom.util;

import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.Chunk;
import java.util.concurrent.CompletableFuture;

public class VanillaBlockUpdater {

    public static void updateInstance(Instance instance) {
        // Not practical to loop over the entire instance at once if it's huge,
        // but for Lobby and Kit Arena which are small, we can just update all loaded chunks.
        for (Chunk chunk : instance.getChunks()) {
            updateChunk(instance, chunk);
        }
    }

    public static void updateChunk(Instance instance, Chunk chunk) {
        int minX = chunk.getChunkX() * 16;
        int minZ = chunk.getChunkZ() * 16;
        int maxX = minX + 16;
        int maxZ = minZ + 16;
        
        for (int x = minX; x < maxX; x++) {
            for (int z = minZ; z < maxZ; z++) {
                // Determine limits dynamically based on the chunk or just use reasonable limits
                for (int y = -64; y < 320; y++) {
                    try {
                        Block block = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
                        if (block.isAir()) continue;

                        Block updated = updateBlock(instance, x, y, z, block);
                        if (updated != block) {
                            instance.setBlock(x, y, z, updated);
                        }
                    } catch (Exception e) {
                        // ignore unloaded chunks bounds
                    }
                }
            }
        }
    }

    public static Block updateBlock(Block.Getter instance, int x, int y, int z, Block block) {
        String name = block.name();
        
        // Fences
        if (name.endsWith("_fence")) {
            return updateFence(instance, x, y, z, block);
        }
        // Glass Panes and Iron Bars
        if (name.endsWith("_pane") || name.equals("minecraft:iron_bars")) {
            return updatePane(instance, x, y, z, block);
        }
        // Walls
        if (name.endsWith("_wall")) {
            return updateWall(instance, x, y, z, block);
        }
        // Stairs
        if (name.endsWith("_stairs")) {
            return updateStairs(instance, x, y, z, block);
        }
        
        return block;
    }

    private static Block updateFence(Block.Getter instance, int x, int y, int z, Block block) {
        boolean north = connectsToFence(instance, x, y, z - 1);
        boolean south = connectsToFence(instance, x, y, z + 1);
        boolean west = connectsToFence(instance, x - 1, y, z);
        boolean east = connectsToFence(instance, x + 1, y, z);

        return block.withProperty("north", String.valueOf(north))
                .withProperty("south", String.valueOf(south))
                .withProperty("west", String.valueOf(west))
                .withProperty("east", String.valueOf(east));
    }
    
    private static boolean connectsToFence(Block.Getter instance, int x, int y, int z) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        if (target.name().endsWith("_fence") || target.name().endsWith("_fence_gate")) return true;
        return target.isSolid();
    }

    private static Block updatePane(Block.Getter instance, int x, int y, int z, Block block) {
        boolean north = connectsToPane(instance, x, y, z - 1);
        boolean south = connectsToPane(instance, x, y, z + 1);
        boolean west = connectsToPane(instance, x - 1, y, z);
        boolean east = connectsToPane(instance, x + 1, y, z);

        return block.withProperty("north", String.valueOf(north))
                .withProperty("south", String.valueOf(south))
                .withProperty("west", String.valueOf(west))
                .withProperty("east", String.valueOf(east));
    }

    private static boolean connectsToPane(Block.Getter instance, int x, int y, int z) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        return target.name().endsWith("_pane") || target.name().equals("minecraft:iron_bars") || target.isSolid();
    }

    private static Block updateWall(Block.Getter instance, int x, int y, int z, Block block) {
        boolean north = connectsToWall(instance, x, y, z - 1);
        boolean south = connectsToWall(instance, x, y, z + 1);
        boolean west = connectsToWall(instance, x - 1, y, z);
        boolean east = connectsToWall(instance, x + 1, y, z);
        boolean up = instance.getBlock(x, y + 1, z, Block.Getter.Condition.TYPE).isSolid();

        return block.withProperty("north", north ? "low" : "none")
                .withProperty("south", south ? "low" : "none")
                .withProperty("west", west ? "low" : "none")
                .withProperty("east", east ? "low" : "none")
                .withProperty("up", String.valueOf(up || (!north && !south && !west && !east)));
    }

    private static boolean connectsToWall(Block.Getter instance, int x, int y, int z) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        return target.name().endsWith("_wall") || target.name().endsWith("_fence_gate") || target.isSolid();
    }

    private static Block updateStairs(Block.Getter instance, int x, int y, int z, Block block) {
        String facing = block.getProperty("facing");
        if (facing == null) return block;

        Block front = instance.getBlock(x + (facing.equals("east") ? 1 : facing.equals("west") ? -1 : 0), 
                                        y, 
                                        z + (facing.equals("south") ? 1 : facing.equals("north") ? -1 : 0),
                                        Block.Getter.Condition.TYPE);
        
        Block back = instance.getBlock(x - (facing.equals("east") ? 1 : facing.equals("west") ? -1 : 0), 
                                       y, 
                                       z - (facing.equals("south") ? 1 : facing.equals("north") ? -1 : 0),
                                       Block.Getter.Condition.TYPE);

        String shape = "straight";
        
        if (front.name().endsWith("_stairs") && block.getProperty("half").equals(front.getProperty("half"))) {
            String frontFacing = front.getProperty("facing");
            if (facing.equals("north") && frontFacing.equals("west")) shape = "outer_left";
            else if (facing.equals("north") && frontFacing.equals("east")) shape = "outer_right";
            else if (facing.equals("south") && frontFacing.equals("east")) shape = "outer_left";
            else if (facing.equals("south") && frontFacing.equals("west")) shape = "outer_right";
            else if (facing.equals("east") && frontFacing.equals("north")) shape = "outer_left";
            else if (facing.equals("east") && frontFacing.equals("south")) shape = "outer_right";
            else if (facing.equals("west") && frontFacing.equals("south")) shape = "outer_left";
            else if (facing.equals("west") && frontFacing.equals("north")) shape = "outer_right";
        }
        
        if (shape.equals("straight") && back.name().endsWith("_stairs") && block.getProperty("half").equals(back.getProperty("half"))) {
            String backFacing = back.getProperty("facing");
            if (facing.equals("north") && backFacing.equals("west")) shape = "inner_left";
            else if (facing.equals("north") && backFacing.equals("east")) shape = "inner_right";
            else if (facing.equals("south") && backFacing.equals("east")) shape = "inner_left";
            else if (facing.equals("south") && backFacing.equals("west")) shape = "inner_right";
            else if (facing.equals("east") && backFacing.equals("north")) shape = "inner_left";
            else if (facing.equals("east") && backFacing.equals("south")) shape = "inner_right";
            else if (facing.equals("west") && backFacing.equals("south")) shape = "inner_left";
            else if (facing.equals("west") && backFacing.equals("north")) shape = "inner_right";
        }

        return block.withProperty("shape", shape);
    }
}
