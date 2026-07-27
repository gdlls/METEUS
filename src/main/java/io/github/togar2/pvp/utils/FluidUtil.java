package io.github.togar2.pvp.utils;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;

import java.util.ArrayList;
import java.util.List;

public class FluidUtil {
	public static double heightFromLevel(int level) {
		return Math.max(0, Math.min(8, level)) / 9.0;
	}

	public static int getLevel(Block block) {
		String levelStr = block.getProperty("level");
		if (levelStr == null) return 8;
		int level = Integer.parseInt(levelStr);
		return 8 - (level & 7);
	}
	
	public static double getHeight(Block block) {
		return heightFromLevel(getLevel(block));
	}
	
	public static boolean isTouchingWater(Entity entity, Block block, int blockY) {
		if (!block.compare(Block.WATER)) return false;
		if (entity.getPosition().y() + entity.getBoundingBox().height() < blockY) return false;
		if (entity.getPosition().y() > (blockY + getHeight(block))) return false;
		return true;
	}

    record PairXZ(int x, int z) {}
	
	public static boolean isTouchingWater(Entity entity) {
		Pos position = entity.getPosition();
		double x = position.x();
		int blockX = position.blockX();
		double z = position.z();
		int blockZ = position.blockZ();
		double y = position.y();
		int blockY = position.blockY();
		
		List<PairXZ> points = new ArrayList<>();
		points.add(new PairXZ(blockX, blockZ));
		
		if (x - blockX > 0.7) {
			if (z - blockZ > 0.7) {
				points.add(new PairXZ(blockX + 1, blockZ + 1));
			}
			points.add(new PairXZ(blockX + 1, blockZ));
		} else if (x - blockX < 0.2) {
			if (z - blockZ < 0.2) {
				points.add(new PairXZ(blockX - 1, blockZ - 1));
			}
			points.add(new PairXZ(blockX - 1, blockZ));
		}
		if (z - blockZ > 0.7) {
			if (x - blockX < 0.2) {
				points.add(new PairXZ(blockX - 1, blockZ + 1));
			}
			points.add(new PairXZ(blockX, blockZ + 1));
		} else if (z - blockZ < 0.2) {
			if (x - blockX > 0.7) {
				points.add(new PairXZ(blockX + 1, blockZ - 1));
			}
			points.add(new PairXZ(blockX, blockZ - 1));
		}
		
		Instance instance = entity.getInstance();
		if (instance == null) return false;
		
		for (PairXZ pair : points) {
			Block block = instance.getBlock(pair.x(), blockY, pair.z());
			if (isTouchingWater(entity, block, blockY)) return true;
			block = instance.getBlock(pair.x(), blockY + 1, pair.z());
			if (isTouchingWater(entity, block, blockY + 1)) return true;
			
			if (y - blockY >= 2 - entity.getBoundingBox().height()) {
				block = instance.getBlock(pair.x(), blockY + 2, pair.z());
				if (isTouchingWater(entity, block, blockY + 2)) return true;
			}
		}
		
		return false;
	}
}
