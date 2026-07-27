package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

public class BubbleColumnHandler {
    public static final double UPWARD_ACCELERATION = 0.06D;
    public static final double DOWNWARD_ACCELERATION = -0.03D;

    public static void updateBubbleColumn(Instance instance, Point basePos) {
        if (instance == null) return;
        Block base = instance.getBlock(basePos);
        boolean isSoulSand = base.compare(Block.SOUL_SAND);
        boolean isMagma = base.compare(Block.MAGMA_BLOCK);
        boolean isBubbleColumn = base.compare(Block.BUBBLE_COLUMN);
        
        Point current = basePos.add(0, 1, 0);
        
        if (!isSoulSand && !isMagma && !isBubbleColumn) {
            // Remove bubble columns if the base is broken
            while (true) {
                Block b = instance.getBlock(current);
                if (b.compare(Block.BUBBLE_COLUMN)) {
                    instance.setBlock(current, Block.WATER.withProperty("level", "0"));
                    FluidSimulation.scheduleFluidNeighbors(instance, current, false);
                    current = current.add(0, 1, 0);
                } else {
                    break;
                }
            }
        } else {
            // Create bubble columns upwards
            String drag = isBubbleColumn ? base.getProperty("drag") : isSoulSand ? "false" : "true";
            if (drag == null) drag = "true"; // vanilla default bubble-column state is drag-down.
            while (true) {
                Block b = instance.getBlock(current);
                if (b.compare(Block.BUBBLE_COLUMN) || isSourceWaterBlock(b)) {
                    instance.setBlock(current, Block.BUBBLE_COLUMN.withProperty("drag", drag));
                    current = current.add(0, 1, 0);
                } else {
                    break;
                }
            }
        }
    }
    
    public static boolean isBubbleColumn(Block block) {
        return block.compare(Block.BUBBLE_COLUMN);
    }

    private static boolean isSourceWaterBlock(Block block) {
        if (!block.compare(Block.WATER)) return false;
        String level = block.getProperty("level");
        return level == null || level.equals("0");
    }
}
