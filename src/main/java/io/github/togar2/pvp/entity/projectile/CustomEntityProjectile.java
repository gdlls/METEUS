package io.github.togar2.pvp.entity.projectile;

import io.github.togar2.pvp.utils.ProjectileUtil;
import io.github.togar2.pvp.utils.VanillaProjectileMath;
import net.minestom.server.ServerFlag;
import net.minestom.server.collision.*;
import net.minestom.server.coordinate.BlockVec;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.*;
import net.minestom.server.entity.metadata.projectile.ProjectileMeta;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.entity.projectile.ProjectileCollideWithBlockEvent;
import net.minestom.server.event.entity.projectile.ProjectileCollideWithEntityEvent;
import net.minestom.server.event.entity.projectile.ProjectileUncollideEvent;
import net.minestom.server.instance.Chunk;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.utils.chunk.ChunkCache;
import net.minestom.server.utils.chunk.ChunkUtils;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.Collection;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ThreadLocalRandom;

public class CustomEntityProjectile extends Entity {
	private static final BoundingBox POINT_BOX = new BoundingBox(0, 0, 0);
	private static final BoundingBox UNSTUCK_BOX = new BoundingBox(0.12, 0.6, 0.12);

	protected Entity shooter;
	protected boolean noClip;
	
	protected Vec collisionDirection;
	protected Pos lastCollisionPosition;
	
	private PhysicsResult previousPhysicsResult = null;
	
	/**
	 * Constructs new projectile.
	 *
	 * @param shooter          shooter of the projectile: may be null.
	 * @param entityType       type of the projectile.
	 */
	public CustomEntityProjectile(@Nullable Entity shooter, @NotNull EntityType entityType) {
		super(entityType);
		this.shooter = shooter;
		setup();
	}
	
	private void setup() {
		collidesWithEntities = false;
		preventBlockPlacement = false;
		setAerodynamics(new Aerodynamics(getAerodynamics().gravity(), 0.99, 0.99));
		if (getEntityMeta() instanceof ProjectileMeta) {
			((ProjectileMeta) getEntityMeta()).setShooter(shooter);
		}
		setSynchronizationTicks(getUpdateInterval());
	}
	
	public @Nullable Entity getShooter() {
		return shooter;
	}

	public static boolean isInCobweb(InstanceContainer instance, Vec pos) {
		return instance.getBlock(pos).compare(Block.COBWEB);
	}

	public static boolean sharesVehicleRoot(Entity a, Entity b) {
		if (a == b) return true;
		if (a == null || b == null) return false;
		Entity rootA = a;
		while (rootA.getVehicle() != null) rootA = rootA.getVehicle();
		Entity rootB = b;
		while (rootB.getVehicle() != null) rootB = rootB.getVehicle();
		return rootA == rootB;
	}
	
	/**
	 * Called when this projectile is stuck in blocks.
	 * Probably you want to do nothing with arrows in such case and to remove other types of projectiles.
	 *
	 * @return Whether this entity should be removed
	 */
	public boolean onStuck() {
		return false;
	}
	
	/**
	 * Called when this projectile unstucks.
	 * Probably you want to add some random velocity to arrows in such case.
	 */
	public void onUnstuck() {
	
	}
	
	/**
	 * @return Whether this entity should be removed
	 */
	public boolean onHit(Entity entity) {
		return false;
	}

	protected boolean canHitMultipleEntitiesPerTick() {
		return false;
	}
	
	public void shootFrom(Pos from, double power, double spread) {
		Point to = from.add(shooter.getPosition().direction());
		shoot(from, to, power, spread);
	}
	
	@Deprecated
	public void shootTo(Point to, double power, double spread) {
		final var from = this.shooter.getPosition().add(0D, shooter.getEyeHeight(), 0D);
		shoot(from, to, power, spread);
	}
	
	public void shootFromRotation(float pitch, float yaw, float yBias, double power, double spread) {
		shootFromDirection(
				VanillaProjectileMath.projectileRotationVector(pitch, yaw, yBias),
				power, spread);
	}

	public void shootFromDirection(Vec direction, double power, double spread) {
		shootDirection(direction, power, spread);
		if (this.shooter != null) {
			Vec movement = this.shooter instanceof Player player
					? io.github.togar2.pvp.utils.KnownMovement.realVelocity(player)
					: this.shooter.getVelocity();
			this.velocity = this.velocity.add(
					movement.x(),
					this.shooter.isOnGround() ? 0.0 : movement.y(),
					movement.z());
		}
	}
	
	public void shootDirection(Vec direction, double power, double spread) {
		if (direction.lengthSquared() == 0) {
			this.velocity = Vec.ZERO;
			return;
		}
		shoot(direction.x(), direction.y(), direction.z(), power, spread);
	}

	public void shoot(double dx, double dy, double dz, double power, double spread) {
		this.velocity = VanillaProjectileMath.shootVector(
				dx, dy, dz, power, spread, ThreadLocalRandom.current());
		setView(
				(float) Math.toDegrees(Math.atan2(velocity.x(), velocity.z())),
				(float) Math.toDegrees(Math.atan2(
						velocity.y(),
						Math.sqrt(velocity.x() * velocity.x() + velocity.z() * velocity.z())))
		);
	}
	
	public void shoot(@NotNull Pos from, @NotNull Point to, double power, double spread) {
		// Mostly copied from Minestom PlayerProjectile
		float pitch = -from.pitch();
		double pitchDiff = pitch - 45;
		if (pitchDiff == 0) pitchDiff = 0.0001;
		double pitchAdjust = pitchDiff * 0.002145329238474369D;
		
		double dx = to.x() - from.x();
		double dy = to.y() - from.y() + pitchAdjust;
		double dz = to.z() - from.z();
		if (!hasNoGravity()) {
			final double xzLength = Math.sqrt(dx * dx + dz * dz);
			dy += xzLength * 0.20000000298023224D;
		}
		
		shoot(dx, dy, dz, power, spread);
	}
	
	@Override
	public void remove() {
		this.shooter = null;
		super.remove();
	}

	public void setShooter(@Nullable Entity shooter) {
		this.shooter = shooter;
		if (getEntityMeta() instanceof ProjectileMeta) {
			((ProjectileMeta) getEntityMeta()).setShooter(shooter);
		}
		org.qoneq.minestom.util.CombatEntityOwnership.mark(this, shooter);
	}
	
	@Override
	public void tick(long time) {
		if (isRemoved() || instance == null) return;
		try {
			super.tick(time);
		} catch (NullPointerException exception) {
			if (isRemoved() || instance == null || isInstanceLifecycleException(exception)) {
				scheduler().scheduleNextProcess(this::remove);
				return;
			}
			throw exception;
		}
		if (isRemoved() || instance == null) return;
		
		if (isStuck() && shouldUnstuck()) {
			EventDispatcher.call(new ProjectileUncollideEvent(this));
			collisionDirection = null;
			lastCollisionPosition = null;
			setNoGravity(false);
			onUnstuck();
		}
	}
	
	public boolean isStuck() {
		return collisionDirection != null;
	}
	
	private boolean shouldUnstuck() {
		var instance = this.instance;
		if (instance == null || collisionDirection == null) return false;
		Point collidedPoint = position.add(collisionDirection.mul(0.003)); // Move slightly inside the collided block
		Point collidedBlockVec = new BlockVec(collidedPoint);
		Block block = instance.getBlock(collidedPoint);
		
		return !block.registry().collisionShape().intersectBox(collidedPoint.sub(collidedBlockVec).sub(0, 0.6, 0), UNSTUCK_BOX);
	}

	private boolean isInstanceLifecycleException(NullPointerException exception) {
		String message = exception.getMessage();
		return message != null && message.contains("this.instance");
	}
	
	private boolean isOutsideShooterCollisionRange(Vec velocity) {
		if (shooter == null) return true;
		Entity root = shooter;
		while (root.getVehicle() != null) root = root.getVehicle();
		return !intersectsTree(this.getBoundingBox(), this.position, root);
	}

	private boolean intersectsTree(BoundingBox box, Pos pos, Entity entity) {
		if (box.intersectBox(pos.sub(entity.getPosition()), entity.getBoundingBox())) return true;
		for (Entity passenger : entity.getPassengers()) {
			if (intersectsTree(box, pos, passenger)) return true;
		}
		return false;
	}

	protected boolean canHit(Entity entity) {
		return entity instanceof LivingEntity && !(entity instanceof Player player && player.getGameMode() == GameMode.SPECTATOR);
	}

	protected double getHitboxMargin() {
		return Math.min(0.3, Math.max(0.0, (this.gravityTickCount - 2) * 0.05));
	}

	protected float getWaterInertia() {
		return 0.8f;
	}
	
	@Override
	protected void synchronizePosition() {
		// For some reason, sending a synchronization when stuck means the position of the arrow will change slightly
		// on the client even though the position on the server has not changed at all. Why? No clue.
		// This check does solve the issue though.
		if (isStuck()) return;
		
		super.synchronizePosition();
	}
	
	private float prevYaw, prevPitch;
	
	@Override
	protected void movementTick() {
		// Mostly copied from Minestom
		this.gravityTickCount = isStuck() ? 0 : gravityTickCount + 1;
		if (vehicle != null) return;
		
		// Keep a stable instance reference for this tick; projectiles can be removed mid-tick.
		var instance = this.instance;
		if (instance == null || isRemoved()) return;
		
		if (!isStuck()) {
			Vec diff = velocity.div(ServerFlag.SERVER_TICKS_PER_SECOND);
			// Prevent entity infinitely in the void
			if (instance.isInVoid(position)) {
				scheduler().scheduleNextProcess(this::remove);
				return;
			}
			
			ChunkCache blockGetter = new ChunkCache(instance, currentChunk, Block.AIR);
			PhysicsResult physicsResult = ProjectileUtil.simulateMovement(position, diff, POINT_BOX,
					instance.getWorldBorder(), blockGetter, hasPhysics, previousPhysicsResult, true);
			this.previousPhysicsResult = physicsResult;
			
			Pos newPosition = physicsResult.newPosition();
			
			if (!noClip) {
				// We won't check collisions with self for first ticks of projectile's life, because it spawns in the
				// shooter and will immediately be triggered by him.
				boolean noCollideShooter = !isOutsideShooterCollisionRange(diff);
				double hitboxMargin = getHitboxMargin();
				BoundingBox projectileHitbox = new BoundingBox(
						hitboxMargin * 2.0,
						hitboxMargin * 2.0,
						hitboxMargin * 2.0);
				Collection<EntityCollisionResult> entityResult = CollisionUtils.checkEntityCollisions(
						instance, projectileHitbox,
						position.add(0, -hitboxMargin, 0), diff, 3, e -> {
							if (noCollideShooter && sharesVehicleRoot(shooter, e)) return false;
							return e != this && canHit(e)
									&& io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(shooter, e);
						}, physicsResult);
				
				if (!entityResult.isEmpty()) {
					Vec prevVelocity = velocity;
					var collisions = new java.util.ArrayList<>(entityResult);
					collisions.sort(EntityCollisionResult::compareTo);
					for (EntityCollisionResult collided : collisions) {
						this.lastCollisionPosition = Pos.fromPoint(collided.collisionPoint());
						
						var event = new ProjectileCollideWithEntityEvent(
								this, Pos.fromPoint(collided.collisionPoint()), collided.entity());
						EventDispatcher.call(event);
						if (event.isCancelled()) continue;
						if (onHit(collided.entity())) {
							// Don't remove now because rest of Entity#tick might throw errors
							scheduler().scheduleNextProcess(this::remove);
							// Prevent hitting blocks
							return;
						}
						// If velocity has been changed because of bounce, prevent
						// the projectile from moving further.
						if (velocity != prevVelocity) {
							newPosition = position;
							break;
						}
						if (!canHitMultipleEntitiesPerTick()) break;
					}
				}
			}
			
			Chunk finalChunk = ChunkUtils.retrieve(instance, currentChunk, physicsResult.newPosition());
			if (!ChunkUtils.isLoaded(finalChunk)) return;
			
			if (physicsResult.hasCollision() && !isStuck()) {
				double signumX = physicsResult.collisionX() ? Math.signum(velocity.x()) : 0;
				double signumY = physicsResult.collisionY() ? Math.signum(velocity.y()) : 0;
				double signumZ = physicsResult.collisionZ() ? Math.signum(velocity.z()) : 0;
				Vec collisionDirection = new Vec(signumX, signumY, signumZ);
				this.lastCollisionPosition = physicsResult.newPosition();
				
				Point collidedPosition = collisionDirection.add(physicsResult.newPosition()).apply(Vec.Operator.FLOOR);
				Block block = instance.getBlock(collidedPosition);
				
				var event = new ProjectileCollideWithBlockEvent(this, physicsResult.newPosition().withCoord(collidedPosition), block);
				EventDispatcher.call(event);
				if (!event.isCancelled()) {
					setNoGravity(true);
					setVelocity(Vec.ZERO);
					this.collisionDirection = collisionDirection;
					
					if (onStuck()) {
						// Don't remove now because rest of Entity#tick might throw errors
						scheduler().scheduleNextProcess(this::remove);
						return;
					}
					if (isRemoved()) return;
				}
			}
			
			Aerodynamics aerodynamics = getAerodynamics();
			if (io.github.togar2.pvp.utils.FluidUtil.isTouchingWater(this)) {
				velocity = velocity.mul(getWaterInertia());
			} else {
				velocity = velocity.mul(
						aerodynamics.horizontalAirResistance(),
						aerodynamics.verticalAirResistance(),
						aerodynamics.horizontalAirResistance()
				);
			}
			velocity = velocity.sub(
					0, hasNoGravity() ? 0 : getAerodynamics().gravity() * ServerFlag.SERVER_TICKS_PER_SECOND, 0);
			onGround = physicsResult.isOnGround();
			
			float yaw = position.yaw();
			float pitch = position.pitch();
			
			if (!noClip) {
				yaw = (float) Math.toDegrees(Math.atan2(diff.x(), diff.z()));
				pitch = (float) Math.toDegrees(
						Math.atan2(diff.y(), Math.sqrt(diff.x() * diff.x() + diff.z() * diff.z())));
				
				// Vanilla really likes to use variables from the render code
				// on the server side in a way that does not make sense at all
				yaw = lerp(prevYaw, yaw);
				pitch = lerp(prevPitch, pitch);
			}
			
			this.prevYaw = yaw;
			this.prevPitch = pitch;
			
			refreshPosition(newPosition.withView(yaw, pitch), noClip, isStuck());
		}
	}
	
	private static float lerp(float first, float second) {
		return first + (second - first) * 0.2f;
	}
	
	@Override
	public void setView(float yaw, float pitch) {
		this.prevYaw = yaw;
		this.prevPitch = pitch;
		
		super.setView(yaw, pitch);
	}
	
	@Override
	public @NotNull CompletableFuture<Void> teleport(@NotNull Pos position) {
		this.prevYaw = position.yaw();
		this.prevPitch = position.pitch();
		
		return super.teleport(position);
	}
	
	protected int getUpdateInterval() {
		return 20;
	}
}
