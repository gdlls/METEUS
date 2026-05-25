package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.instance.Instance;
import net.minestom.server.collision.BoundingBox;

public class VanillaExplosionUtils {

    /**
     * Calculates exposure percentage of an entity to an explosion center.
     * Matches vanilla Minecraft's ray-casting logic perfectly.
     */
    public static double getExposure(Pos center, Entity entity) {
        BoundingBox bb = entity.getBoundingBox();
        Instance instance = entity.getInstance();
        if (instance == null) return 0;

        double d0 = 1.0 / (bb.width() * 2.0 + 1.0);
        double d1 = 1.0 / (bb.height() * 2.0 + 1.0);
        double d2 = 1.0 / (bb.depth() * 2.0 + 1.0);
        
        if (d0 < 0 || d1 < 0 || d2 < 0) return 0;

        double d3 = (1.0 - Math.floor(1.0 / d0) * d0) / 2.0;
        double d4 = (1.0 - Math.floor(1.0 / d2) * d2) / 2.0;

        int j2 = 0;
        int k2 = 0;

        for (double f = 0.0; f <= 1.0; f += d0) {
            for (double f1 = 0.0; f1 <= 1.0; f1 += d1) {
                for (double f2 = 0.0; f2 <= 1.0; f2 += d2) {
                    double d5 = entity.getPosition().x() + bb.minX() + (bb.maxX() - bb.minX()) * f + d3;
                    double d6 = entity.getPosition().y() + bb.minY() + (bb.maxY() - bb.minY()) * f1;
                    double d7 = entity.getPosition().z() + bb.minZ() + (bb.maxZ() - bb.minZ()) * f2 + d4;

                    Pos target = new Pos(d5, d6, d7);
                    if (isUnobstructed(instance, center.add(0.0, 1.0 / 16.0, 0.0), target)) {
                        j2++;
                    }
                    k2++;
                }
            }
        }

        if (k2 == 0) return 0;
        return (double) j2 / (double) k2;
    }

    private static boolean isUnobstructed(Instance instance, Pos start, Pos end) {
        var direction = end.asVec().sub(start.asVec());
        double distance = direction.length();
        if (distance == 0.0D) return true;

        var step = direction.normalize().mul(0.1D);
        Pos current = start;
        int startX = start.blockX();
        int startY = start.blockY();
        int startZ = start.blockZ();

        for (double traveled = 0.0D; traveled < distance; traveled += 0.1D) {
            boolean startBlock = current.blockX() == startX
                    && current.blockY() == startY
                    && current.blockZ() == startZ;
            if (!startBlock && instance.getBlock(current).isSolid()) {
                return false;
            }
            current = current.add(step);
        }

        return true;
    }
}
