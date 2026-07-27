package io.github.togar2.pvp.utils;

import net.minestom.server.collision.BoundingBox;
import net.minestom.server.collision.CollisionUtils;
import net.minestom.server.collision.PhysicsResult;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.instance.WorldBorder;
import net.minestom.server.instance.block.Block;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

// Copied from Minestom, added singleCollision parameter and removed velocity update
public class ProjectileUtil {
	public static @Nullable Vec clipAabb(Vec start, Vec end,
	                                     double minX, double minY, double minZ,
	                                     double maxX, double maxY, double maxZ) {
		if (start.x() > minX && start.x() < maxX
				&& start.y() > minY && start.y() < maxY
				&& start.z() > minZ && start.z() < maxZ) {
			return null;
		}

		double[] range = {0.0, 1.0};
		if (!clipAxis(start.x(), end.x() - start.x(), minX, maxX, range)
				|| !clipAxis(start.y(), end.y() - start.y(), minY, maxY, range)
				|| !clipAxis(start.z(), end.z() - start.z(), minZ, maxZ, range)) {
			return null;
		}

		double entry = range[0];
		if (entry < 0.0 || entry > 1.0) return null;
		return new Vec(
				start.x() + (end.x() - start.x()) * entry,
				start.y() + (end.y() - start.y()) * entry,
				start.z() + (end.z() - start.z()) * entry
		);
	}

	public static @Nullable Vec clipAabb(Vec start, Vec end,
	                                     int minX, int minY, int minZ,
	                                     int maxX, int maxY, int maxZ) {
		return clipAabb(start, end,
				(double) minX, (double) minY, (double) minZ,
				(double) maxX, (double) maxY, (double) maxZ);
	}

	private static boolean clipAxis(double origin, double direction, double min, double max, double[] range) {
		if (Math.abs(direction) < 1.0E-12) {
			return origin >= min && origin <= max;
		}
		double first = (min - origin) / direction;
		double second = (max - origin) / direction;
		if (first > second) {
			double swap = first;
			first = second;
			second = swap;
		}
		range[0] = Math.max(range[0], first);
		range[1] = Math.min(range[1], second);
		return range[0] <= range[1];
	}
	public static @NotNull PhysicsResult simulateMovement(@NotNull Pos entityPosition, @NotNull Vec entityVelocityPerTick,
	                                                      @NotNull BoundingBox entityBoundingBox, @NotNull WorldBorder worldBorder,
	                                                      @NotNull Block.Getter blockGetter, boolean entityHasPhysics,
	                                                      @Nullable PhysicsResult previousPhysicsResult,
	                                                      boolean singleCollision) {
		final PhysicsResult physicsResult = entityHasPhysics ?
				CollisionUtils.handlePhysics(blockGetter, entityBoundingBox, entityPosition, entityVelocityPerTick, previousPhysicsResult, singleCollision) :
				CollisionUtils.blocklessCollision(entityPosition, entityVelocityPerTick);
		
		Pos newPosition = physicsResult.newPosition();
		Vec newVelocity = physicsResult.newVelocity();
		
		Pos positionWithinBorder = CollisionUtils.applyWorldBorder(worldBorder, entityPosition, newPosition);
		// Originally there was a call to update velocity here, but since projectiles handle it themselves it is not needed
		return new PhysicsResult(positionWithinBorder, newVelocity, physicsResult.isOnGround(), physicsResult.collisionX(), physicsResult.collisionY(), physicsResult.collisionZ(),
				physicsResult.originalDelta(), physicsResult.collisionPoints(), physicsResult.collisionShapes(), physicsResult.collisionShapePositions(), physicsResult.hasCollision(), physicsResult.res());
	}
}
