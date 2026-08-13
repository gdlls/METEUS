package io.github.togar2.pvp.player;

import net.minestom.server.ServerFlag;
import net.minestom.server.collision.Aerodynamics;
import net.minestom.server.collision.PhysicsResult;
import net.minestom.server.collision.PhysicsUtils;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.entity.EntityVelocityEvent;
import net.minestom.server.instance.Chunk;
import net.minestom.server.instance.block.Block;
import net.minestom.server.network.player.GameProfile;
import net.minestom.server.network.player.PlayerConnection;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.potion.TimedPotion;
import net.minestom.server.utils.chunk.ChunkCache;
import net.minestom.server.utils.chunk.ChunkUtils;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.function.Function;
public class CombatPlayerImpl extends Player implements CombatPlayer {
	private boolean velocityUpdate = false;
	private int velocityBatchDepth = 0;
	private PhysicsResult previousPhysicsResult = null;
	private volatile String usernameOverride;
	
	private ChunkCache chunkCache;
	private Chunk lastChunk;
	private net.minestom.server.instance.Instance lastInstance;
	
	private ChunkCache getChunkCache() {
		if (this.chunkCache == null || this.lastChunk != currentChunk || this.lastInstance != instance) {
			this.chunkCache = new ChunkCache(instance, currentChunk, Block.AIR);
			this.lastChunk = currentChunk;
			this.lastInstance = instance;
		}
		return this.chunkCache;
	}
	
	public CombatPlayerImpl(@NotNull PlayerConnection playerConnection, GameProfile profile) {
		super(playerConnection, profile);
		// Vanilla permits one experience-orb pickup every two ticks. Minestom's
		// default is ten ticks, which makes bottle mending five times slower.
		this.experiencePickupCooldown = new net.minestom.server.utils.time.Cooldown(
				java.time.Duration.of(2, net.minestom.server.utils.time.TimeUnit.SERVER_TICK),
				net.minestom.server.utils.time.TimeUnit.SERVER_TICK);
		
		// Default value is 2.0, but base value is 1.0 for players in vanilla
		// This is difficult to implement as a feature and assumed everyone using
		// this extension would want it to match vanilla
		getAttribute(Attribute.ATTACK_DAMAGE).setBaseValue(1.0);
	}
	
	@Override
	public void setVelocity(@NotNull Vec velocity) {
		EntityVelocityEvent entityVelocityEvent = new EntityVelocityEvent(this, velocity);
		EventDispatcher.callCancellable(entityVelocityEvent, () -> {
			this.velocity = entityVelocityEvent.getVelocity();
			velocityUpdate = true;
			sendImmediateVelocityUpdate();
		});
	}
	
	@Override
	public void setVelocityNoUpdate(Function<Vec, Vec> function) {
		velocity = function.apply(velocity);
	}
	
	@Override
	public void sendImmediateVelocityUpdate() {
		if (velocityBatchDepth > 0) {
			return;
		}
		if (velocityUpdate) {
			velocityUpdate = false;
			sendPacketToViewersAndSelf(getVelocityPacket());
		}
	}
	
	@Override
	public boolean hasPendingVelocityUpdate() {
		return velocityUpdate;
	}

	@Override
	public void setLastDamageSource(Damage damage) {
		this.lastDamage = damage;
	}

	@Override
	public void setUsernameOverride(@Nullable String username) {
		this.usernameOverride = username;
	}

	@Override
	public String getUsername() {
		String override = usernameOverride;
		return override != null ? override : super.getUsername();
	}

	@Override
	public void beginVelocityBatch() {
		velocityBatchDepth++;
	}

	@Override
	public void endVelocityBatch() {
		if (velocityBatchDepth > 0) {
			velocityBatchDepth--;
		}
		if (velocityBatchDepth == 0) {
			sendImmediateVelocityUpdate();
		}
	}
	
	public boolean isOnGroundAfterTicks(int ticks) {
		if (vehicle != null || instance == null) return false;
		
		final double tps = ServerFlag.SERVER_TICKS_PER_SECOND;
		Vec velocity = this.velocity.div(tps);
		Pos position = this.position;
		
		// Slow falling effect
		Aerodynamics aerodynamics = getAerodynamics();
		if (velocity.y() < 0 && hasEffect(PotionEffect.SLOW_FALLING))
			aerodynamics = aerodynamics.withGravity(0.01);
		
		// Do movementTick() calculations for the given amount of ticks
		PhysicsResult prevPhysicsResult = previousPhysicsResult;
		ChunkCache blockGetter = getChunkCache();
		for (int i = 0; i < ticks; i++) {
			PhysicsResult physicsResult;
			if (!ChunkUtils.isLoaded(ChunkUtils.retrieve(instance, currentChunk, position))) {
				return false;
			}
			physicsResult = PhysicsUtils.simulateMovement(position, velocity, boundingBox,
					instance.getWorldBorder(), blockGetter, aerodynamics, hasNoGravity(), hasPhysics, onGround, isFlying(), prevPhysicsResult);
			prevPhysicsResult = physicsResult;
			
			if (physicsResult.isOnGround()) return true;
			
			velocity = physicsResult.newVelocity();
			position = physicsResult.newPosition();
			
			// Levitation effect
			TimedPotion levitation = getEffect(PotionEffect.LEVITATION);
			if (levitation != null) {
				velocity = velocity.withY(
						((0.05 * (double) (levitation.potion().amplifier() + 1) - (velocity.y())) * 0.2)
				);
			}
		}
		
		return false;
	}
	
	@Override
	protected void movementTick() {
		this.gravityTickCount = onGround ? 0 : gravityTickCount + 1;
		if (vehicle != null || instance == null) return;
		
		Chunk current = ChunkUtils.retrieve(instance, currentChunk, position);
		if (!ChunkUtils.isLoaded(current)) return;
		
		final double tps = ServerFlag.SERVER_TICKS_PER_SECOND;
		
		// Slow falling effect
		Aerodynamics aerodynamics = getAerodynamics();
		if (velocity.y() < 0 && hasEffect(PotionEffect.SLOW_FALLING))
			aerodynamics = aerodynamics.withGravity(0.01);
		
		ChunkCache blockGetter = getChunkCache();
		PhysicsResult physicsResult;
		if (!ChunkUtils.isLoaded(ChunkUtils.retrieve(instance, currentChunk, position))) {
			return;
		}
		physicsResult = PhysicsUtils.simulateMovement(position, velocity.div(tps), boundingBox,
				instance.getWorldBorder(), blockGetter, aerodynamics, hasNoGravity(), hasPhysics, onGround, isFlying(), previousPhysicsResult);
		this.previousPhysicsResult = physicsResult;
		
		Chunk finalChunk = ChunkUtils.retrieve(instance, currentChunk, physicsResult.newPosition());
		if (!ChunkUtils.isLoaded(finalChunk)) return;
		
		velocity = physicsResult.newVelocity().mul(tps);
		//onGround = physicsResult.isOnGround();
		
		// Levitation effect
		TimedPotion levitation = getEffect(PotionEffect.LEVITATION);
		if (levitation != null) {
			double targetY = 0.05 * (levitation.potion().amplifier() + 1);
			double currentY = velocity.y() / tps;
			velocity = velocity.withY(velocity.y() + ((targetY - currentY) * 0.2) * tps);
		}
		
		sendImmediateVelocityUpdate();
	}
}
