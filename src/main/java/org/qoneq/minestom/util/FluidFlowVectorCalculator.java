package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

public class FluidFlowVectorCalculator {
    private static final int[][] HORIZONTAL_DIRECTIONS = {
            {1, 0}, {-1, 0}, {0, 1}, {0, -1}
    };

    /**
     * Calculates the flow vector for a fluid at the given position.
     * This simulates the vanilla FlowingFluid.getFlow() logic exactly.
     * 
     * @return Normalized flow direction vector
     */
    public static Vec getFlowVector(Instance instance, Point pos, Block currentBlock, boolean lava) {
        return getFlowVector(instance, pos.blockX(), pos.blockY(), pos.blockZ(), currentBlock, lava);
    }

    /**
     * Int-coordinate overload used by hot per-tick physics paths to avoid allocating a temporary
     * Point for every fluid block they inspect.
     */
    public static Vec getFlowVector(Instance instance, int x, int y, int z, Block currentBlock, boolean lava) {
        double d0 = 0.0D;
        double d1 = 0.0D;
        
        float currentHeight = getOwnHeight(currentBlock);

        // The falling-fluid pass below re-examines the same 4 horizontal neighbours. Cache them here
        // (only when this block is actually falling) so they are fetched once instead of twice —
        // identical result, 4 fewer getBlock() calls per falling fluid block.
        boolean falling = hasFallingFlag(currentBlock);
        Block[] horizontalNeighbors = falling ? new Block[HORIZONTAL_DIRECTIONS.length] : null;

        for (int dirIndex = 0; dirIndex < HORIZONTAL_DIRECTIONS.length; dirIndex++) {
            int[] dir = HORIZONTAL_DIRECTIONS[dirIndex];
            int neighborX = x + dir[0];
            int neighborZ = z + dir[1];
            Block neighborBlock = instance.getBlock(neighborX, y, neighborZ);
            if (horizontalNeighbors != null) horizontalNeighbors[dirIndex] = neighborBlock;

            if (affectsFlow(neighborBlock, lava)) {
                float f = getOwnHeight(neighborBlock);
                float f1 = 0.0F;
                
                if (f == 0.0F) {
                    if (!neighborBlock.registry().isSolid()) {
                        Block belowBlock = instance.getBlock(neighborX, y - 1, neighborZ);
                        if (affectsFlow(belowBlock, lava)) {
                            f = getOwnHeight(belowBlock);
                            if (f > 0.0F) {
                                f1 = currentHeight - (f - (8.0f / 9.0f));
                            }
                        }
                    }
                } else if (f > 0.0F) {
                    f1 = currentHeight - f;
                }

                if (f1 != 0.0F) {
                    d0 += (double) dir[0] * (double) f1;
                    d1 += (double) dir[1] * (double) f1;
                }
            }
        }
        
        Vec vec = new Vec(d0, 0.0D, d1);
        if (falling) {
            for (int dirIndex = 0; dirIndex < HORIZONTAL_DIRECTIONS.length; dirIndex++) {
                int[] dir = HORIZONTAL_DIRECTIONS[dirIndex];
                int neighborX = x + dir[0];
                int neighborZ = z + dir[1];
                if (isSolidFace(horizontalNeighbors[dirIndex]) ||
                    isSolidFace(instance.getBlock(neighborX, y + 1, neighborZ))) {
                    if (vec.lengthSquared() > 0) {
                        vec = vec.normalize();
                    }
                    vec = vec.add(0.0D, -6.0D, 0.0D);
                    break;
                }
            }
        }
        
        if (vec.lengthSquared() > 0) {
            vec = vec.normalize();
        }
        
        return vec;
    }

    public static float getOwnHeight(Block block) {
        if (!block.compare(Block.WATER) && !block.compare(Block.LAVA) && !block.compare(Block.BUBBLE_COLUMN)) {
            return 0.0f;
        }
        if (block.compare(Block.BUBBLE_COLUMN)) return 8.0f / 9.0f;
        String levelStr = block.getProperty("level");
        if (levelStr == null) return 8.0f / 9.0f;
        try {
            int level = Integer.parseInt(levelStr);
            if (level == 0) return 8.0f / 9.0f;
            if (level >= 8) return Math.clamp(16 - level, 1, 8) / 9.0f;
            return (8.0f - level) / 9.0f;
        } catch (NumberFormatException e) {
            return 8.0f / 9.0f;
        }
    }
    
    private static boolean isSolidFace(Block block) {
        if (!block.registry().isSolid()) return false;
        String name = block.name();
        return !name.contains("slab") && !name.contains("stairs") && !name.contains("fence") 
            && !name.contains("wall") && !name.contains("pane") && !name.contains("door") 
            && !name.contains("bed") && !name.contains("carpet") && !name.contains("snow");
    }
    
    private static boolean affectsFlow(Block block, boolean lava) {
        if (lava ? block.compare(Block.LAVA) : (block.compare(Block.WATER) || block.compare(Block.BUBBLE_COLUMN))) {
            return true;
        }
        return block.isAir() || FluidSimulation.canFluidReplace(block);
    }
    
    private static boolean hasFallingFlag(Block block) {
        String levelStr = block.getProperty("level");
        if (levelStr == null) return false;
        try {
            int level = Integer.parseInt(levelStr);
            return level >= 8;
        } catch (NumberFormatException e) {
            return false;
        }
    }
}
