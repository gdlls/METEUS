package io.github.togar2.pvp.feature.fall;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.state.PlayerStateFeature;
import net.kyori.adventure.key.Key;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityTickEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.registry.Registries;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.tag.Tag;

/**
 * Vanilla implementation of {@link FallFeature}
 */
public class VanillaFallFeature implements FallFeature, RegistrableFeature {
	public static int calculateFallDamage(double distance, double safeDistance, double multiplier) {
		if (distance <= safeDistance) return 0;
		return (int) Math.floor((distance + 1E-6 - safeDistance) * multiplier);
	}
	public static boolean resetsFallDistance(net.minestom.server.instance.block.Block b) {
		if (b == null) return false;
		return b.compare(net.minestom.server.instance.block.Block.COBWEB) || b.isLiquid();
	}
	public static net.minestom.server.sound.SoundEvent getFallSound(boolean isPlayer, int damage) {
		boolean bigFall = damage > 4;
		if (isPlayer) {
			return bigFall ? net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_BIG_FALL : net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_SMALL_FALL;
		} else {
			return bigFall ? net.minestom.server.sound.SoundEvent.ENTITY_GENERIC_BIG_FALL : net.minestom.server.sound.SoundEvent.ENTITY_GENERIC_SMALL_FALL;
		}
	}
	public static void startImpulseContext(net.minestom.server.entity.Player p, boolean ignoreFall) {
		p.setTag(IMPULSE_GRACE_TICKS, ignoreFall ? IMPULSE_GRACE_TIME : 0);
		p.setTag(IMPULSE_IMPACT_Y, p.getPosition().y());
		p.setTag(IMPULSE_IGNORE_FALL, ignoreFall);
	}
	public static void startMaceImpulseContext(net.minestom.server.entity.Player player) {
		Double existingImpactY = player.getTag(IMPULSE_IMPACT_Y);
		boolean preserveExisting = Boolean.TRUE.equals(player.getTag(IMPULSE_IGNORE_FALL))
				&& existingImpactY != null && existingImpactY <= player.getPosition().y();
		player.setTag(IMPULSE_GRACE_TICKS, Math.max(
				player.getTag(IMPULSE_GRACE_TICKS) == null ? 0 : player.getTag(IMPULSE_GRACE_TICKS),
				IMPULSE_GRACE_TIME));
		player.setTag(IMPULSE_IMPACT_Y,
				preserveExisting ? existingImpactY : player.getPosition().y());
		player.setTag(IMPULSE_IGNORE_FALL, true);
	}
	public static final int IMPULSE_GRACE_TIME = 40;
	public static final net.minestom.server.tag.Tag<Integer> IMPULSE_GRACE_TICKS = net.minestom.server.tag.Tag.Integer("impulse_grace_ticks");
	public static final net.minestom.server.tag.Tag<Double> IMPULSE_IMPACT_Y = net.minestom.server.tag.Tag.Double("impulse_impact_y");
	public static final net.minestom.server.tag.Tag<Boolean> IMPULSE_IGNORE_FALL = net.minestom.server.tag.Tag.Boolean("impulse_ignore_fall");
	private static final Tag<Long> LAST_LAVA_FALL_TICK = Tag.Transient("lastLavaFallTick");
	
	private static final Key FENCES_KEY = Key.key("minecraft:fences");
	private static final Key WALLS_KEY = Key.key("minecraft:walls");
	private static final Key FENCE_GATES_KEY = Key.key("minecraft:fence_gates");

	public static void resetImpulseContext(net.minestom.server.entity.Player p) {
		p.removeTag(IMPULSE_GRACE_TICKS);
		p.removeTag(IMPULSE_IMPACT_Y);
		p.removeTag(IMPULSE_IGNORE_FALL);
	}

	private static void tickImpulseContext(Player player) {
		Integer remaining = player.getTag(IMPULSE_GRACE_TICKS);
		if (remaining == null || remaining <= 0) return;
		player.setTag(IMPULSE_GRACE_TICKS, remaining - 1);
	}

	private static void tryResetImpulseContext(Player player) {
		Integer remaining = player.getTag(IMPULSE_GRACE_TICKS);
		if (remaining == null || remaining <= 0) resetImpulseContext(player);
	}

	public static final DefinedFeature<VanillaFallFeature> DEFINED = new DefinedFeature<>(
			FeatureType.FALL, VanillaFallFeature::new,
			VanillaFallFeature::initPlayer,
			FeatureType.PLAYER_STATE
	);
	
	public static final Tag<Double> FALL_DISTANCE = Tag.Transient("fallDistance");
	public static final Tag<Boolean> EXTRA_FALL_PARTICLES = Tag.Transient("extraFallParticles");
	
	private final FeatureConfiguration configuration;
	
	private PlayerStateFeature playerStateFeature;
	
	public VanillaFallFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.playerStateFeature = configuration.get(FeatureType.PLAYER_STATE);
	}
	
	public static void initPlayer(Player player, boolean firstInit) {
		player.setTag(FALL_DISTANCE, 0.0);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerTickEvent.class, event -> tickImpulseContext(event.getPlayer()));

		// For living non-player entities, handle fall damage every tick
		node.addListener(EntityTickEvent.class, event -> {
			if (!(event.getEntity() instanceof LivingEntity livingEntity)) return;
			if (livingEntity instanceof Player) return;
			
			Pos previousPosition = livingEntity.getPreviousPosition();
			handleFallDamage(livingEntity, previousPosition, livingEntity.getPosition(), livingEntity.isOnGround());
		});
		
		// For players, handle fall damage on move event
		node.addListener(PlayerMoveEvent.class, event -> {
			Player player = event.getPlayer();
			if (playerStateFeature.isClimbing(player)) player.setTag(FALL_DISTANCE, 0.0);
			
			handleFallDamage(
					player, player.getPosition(),
					event.getNewPosition(), event.isOnGround()
			);
		});
	}
	
	public void handleFallDamage(LivingEntity entity, Pos currPos, Pos newPos, boolean onGround) {
		// Water/cobweb reset fall distance. Lava only halves it once per tick.
		Instance instance = entity.getInstance();
		if (instance != null) {
			Point feetPos = newPos.add(0, 0, 0);
			// Boundary/void teleports can move the entity into a chunk that was
			// never sent to the client. Block.Getter.getBlock() throws NPE for
			// unloaded chunks, so guard the lookup. Unloaded → treat as air.
			Block feetBlock = null;
			Block aboveBlock = null;
			if (instance.isChunkLoaded(feetPos.blockX() >> 4, feetPos.blockZ() >> 4)) {
				feetBlock = instance.getBlock(feetPos);
				aboveBlock = instance.getBlock(feetPos.add(0, 1, 0));
			}

			if (feetBlock != null && (feetBlock.compare(Block.COBWEB) || aboveBlock.compare(Block.COBWEB))) {
				entity.setTag(FALL_DISTANCE, 0.0);
				if (entity instanceof Player player) tryResetImpulseContext(player);
				return;
			}
			if (isInWater(feetBlock) || isInWater(aboveBlock)) {
				entity.setTag(FALL_DISTANCE, 0.0);
				if (entity instanceof Player player) tryResetImpulseContext(player);
				return;
			}
			if (feetBlock != null && (feetBlock.compare(Block.LAVA) || aboveBlock.compare(Block.LAVA))) {
				long tick = entity.getAliveTicks();
				Long lastLavaTick = entity.getTag(LAST_LAVA_FALL_TICK);
				if (lastLavaTick == null || lastLavaTick != tick) {
					entity.setTag(FALL_DISTANCE, getFallDistance(entity) * 0.5);
					entity.setTag(LAST_LAVA_FALL_TICK, tick);
				}
				return;
			}
		}

		// If we were flying, using an elytra, or have levitation, don't do anything
		if (entity.hasEffect(PotionEffect.LEVITATION) || entity.hasEffect(PotionEffect.SLOW_FALLING)) {
			entity.setTag(FALL_DISTANCE, 0.0);
			return;
		}

		// ServerGamePacketListenerImpl resets a player's accumulated fall
		// distance whenever an accepted movement packet moves upwards.
		if (newPos.y() > currPos.y()) {
			entity.setTag(FALL_DISTANCE, 0.0);
			return;
		}
		
		double dy = newPos.y() - currPos.y();
		double fallDistance = getFallDistance(entity);
		
		if ((entity instanceof Player player && player.isFlying())
				|| entity.hasEffect(PotionEffect.LEVITATION)
				|| entity.hasEffect(PotionEffect.SLOW_FALLING) || dy > 0) {
			entity.setTag(FALL_DISTANCE, 0.0);
			return;
		}
		
		if (entity.isFlyingWithElytra()
				&& entity.getVelocity().y() > -0.5 * net.minestom.server.ServerFlag.SERVER_TICKS_PER_SECOND) {
			entity.setTag(FALL_DISTANCE, 1.0);
			return;
		}
		
		if (!onGround) {
			if (dy < 0) entity.setTag(FALL_DISTANCE, fallDistance - dy);
			return;
		}
		
		Point landingPos = getLandingPos(entity, newPos);
		// Same chunk-load guard as above: if the clamped landing position sits
		// outside the loaded region we cannot resolve a block. Bail out and
		// reset the accumulator instead of letting Block.Getter throw.
		if (instance == null
				|| !instance.isChunkLoaded(landingPos.blockX() >> 4, landingPos.blockZ() >> 4)) {
			entity.setTag(FALL_DISTANCE, 0.0);
			if (entity instanceof Player player) resetImpulseContext(player);
			return;
		}
		Block block = instance.getBlock(landingPos);
		
		if (entity.hasTag(EXTRA_FALL_PARTICLES) && entity.getTag(EXTRA_FALL_PARTICLES) && fallDistance > 0.0) {
			Vec position = Vec.fromPoint(landingPos).apply(Vec.Operator.FLOOR).add(0.5, 1, 0.5);
			int particleCount = (int) Math.max(0, Math.min(200, 50 * fallDistance));
			
			entity.sendPacketToViewersAndSelf(new ParticlePacket(
					Particle.BLOCK.withBlock(block),
					position.x(), position.y(), position.z(),
					0.3f, 0.3f, 0.3f,
					0.15f, particleCount
			));
			
			entity.removeTag(EXTRA_FALL_PARTICLES);
		}
		
		double safeFallDistance = entity.getAttributeValue(Attribute.SAFE_FALL_DISTANCE);
		if (fallDistance > safeFallDistance) {
			if (!block.isAir()) {
				double damageDistance = Math.ceil(fallDistance - safeFallDistance);
				double particleMultiplier = Math.min(0.2 + damageDistance / 15.0, 2.5);
				int particleCount = (int) (150 * particleMultiplier);
				
				entity.sendPacketToViewersAndSelf(new ParticlePacket(
						Particle.BLOCK.withBlock(block), false,
						false,
						newPos.x(), newPos.y(), newPos.z(),
						0, 0, 0,
						0.15f, particleCount
				));
			}
		}
		
		entity.setTag(FALL_DISTANCE, 0.0);

		if (entity instanceof Player player && player.getGameMode().invulnerable()) {
			tryResetImpulseContext(player);
			return;
		}
		double effectiveFallDistance = fallDistance;
		if (entity instanceof Player player
				&& Boolean.TRUE.equals(player.getTag(IMPULSE_IGNORE_FALL))) {
			Double impactY = player.getTag(IMPULSE_IMPACT_Y);
			if (impactY != null) {
				effectiveFallDistance = Math.min(fallDistance, impactY - newPos.y());
				if (effectiveFallDistance <= 0.0) {
					resetImpulseContext(player);
					return;
				}
			}
		}

		int damage = getFallDamage(entity, effectiveFallDistance);
		if (damage > 0) {
			playFallSound(entity, damage);
			entity.damage(DamageType.FALL, damage);
			if (entity instanceof Player player) resetImpulseContext(player);
		} else if (entity instanceof Player player) {
			tryResetImpulseContext(player);
		}
	}
	
	public void playFallSound(LivingEntity entity, int damage) {
		entity.getViewersAsAudience().playSound(Sound.sound(
				getFallSound(entity instanceof Player, damage),
				entity instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE,
				1.0f, 1.0f
		), entity);
	}
	
	@Override
	public int getFallDamage(LivingEntity entity, double fallDistance) {
		// vanilla 1.21.11: Feather Falling은 순수 EPF 인챈트(3×level)일 뿐이며
		// 안전낙하 거리 보정이 없다. (feather_falling.json: damage_protection
		// linear base 3.0, per_level_above_first 3.0, is_fall + !bypasses_invulnerability)
		// 이전 엔진의 safeFallDistance += FeatherFallingCalc.get(level)은 EPF와
		// 이중 적용되는 가짜 보정이라 제거했다.
		double safeFallDistance = entity.getAttributeValue(Attribute.SAFE_FALL_DISTANCE);
		return calculateFallDamage(fallDistance, safeFallDistance, entity.getAttributeValue(Attribute.FALL_DAMAGE_MULTIPLIER));
	}
	
	@Override
	public double getFallDistance(LivingEntity entity) {
		return entity.hasTag(FALL_DISTANCE) ? entity.getTag(FALL_DISTANCE) : 0.0;
	}
	
	@Override
	public void resetFallDistance(LivingEntity entity) {
		entity.setTag(FALL_DISTANCE, 0.0);
	}
	
	@Override
	public void setExtraFallParticles(LivingEntity entity, boolean extraFallParticles) {
		if (extraFallParticles) entity.setTag(EXTRA_FALL_PARTICLES, true);
		else entity.removeTag(EXTRA_FALL_PARTICLES);
	}
	
	protected Point getLandingPos(LivingEntity livingEntity, Pos position) {
		Point offset = position.add(0, -0.2, 0);
		Instance instance = livingEntity.getInstance();
		
		if (instance == null) return offset;
		// Defensive: same NPE-on-unloaded-chunk reason as handleFallDamage.
		if (!instance.isChunkLoaded(offset.blockX() >> 4, offset.blockZ() >> 4)) return offset;
		if (!instance.getBlock(offset).isAir()) return offset;
		
		Point offsetDown = offset.add(0, -1, 0);
		if (!instance.isChunkLoaded(offsetDown.blockX() >> 4, offsetDown.blockZ() >> 4)) return offset;
		Block block = instance.getBlock(offsetDown);
		
		Registries registries = MinecraftServer.process();
		var fences = registries.blocks().getTag(FENCES_KEY);
		var walls = registries.blocks().getTag(WALLS_KEY);
		var fenceGates = registries.blocks().getTag(FENCE_GATES_KEY);

		var key = block.asKey();
		
		assert fences != null;
		assert walls != null;
		assert fenceGates != null;
		assert key != null;
		
		if (fences.contains(key)
				|| walls.contains(key)
				|| fenceGates.contains(key)) {
			return offsetDown;
		}
		
		return offset;
	}

	private static boolean isInWater(Block block) {
		if (block == null) return false;
		if (block.compare(Block.WATER)) return true;
		String waterlogged = block.getProperty("waterlogged");
		return "true".equals(waterlogged);
	}
}
