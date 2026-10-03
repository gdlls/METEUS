package io.github.togar2.pvp.feature.food;

import net.minestom.server.entity.EntityPose;

import net.minestom.server.coordinate.Pos;

import net.minestom.server.instance.Instance;

import io.github.togar2.pvp.events.PlayerExhaustEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.provider.DifficultyProvider;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.instance.block.Block;
import net.minestom.server.tag.Tag;
import net.minestom.server.world.Difficulty;

import java.util.Objects;

/**
 * Vanilla implementation of {@link ExhaustionFeature}
 */
public class VanillaExhaustionFeature implements ExhaustionFeature, RegistrableFeature {
	public static final float MODERN_HUNGER_EFFECT_EXHAUSTION_PER_TICK = 0.005f;
	public static float getExhaustion(net.minestom.server.entity.Player p) {
		Float exhaustion = p.getTag(EXHAUSTION);
		return exhaustion == null ? 0.0f : exhaustion;
	}
	public static final float MAX_EXHAUSTION = 40.0f;
	public static final float EXHAUSTION_DRAIN_THRESHOLD = 4.0f;
	public static final float MODERN_BLOCK_BREAK_EXHAUSTION = 0.005f;
	public static final float MODERN_JUMP_EXHAUSTION = 0.05f;
	public static final float MODERN_SPRINT_JUMP_EXHAUSTION = 0.2f;
	public static final float MODERN_SPRINT_METER_EXHAUSTION = 0.1f;
	public static final float MODERN_SWIM_METER_EXHAUSTION = 0.01f;
	public static final float MODERN_ATTACK_EXHAUSTION = 0.1f;
	public static final DefinedFeature<VanillaExhaustionFeature> DEFINED = new DefinedFeature<>(
			FeatureType.EXHAUSTION, VanillaExhaustionFeature::new,
			VanillaExhaustionFeature::initPlayer,
			FeatureType.DIFFICULTY
	);
	
	public static final Tag<Float> EXHAUSTION = Tag.Float("exhaustion");
	
	private final FeatureConfiguration configuration;
	
	private DifficultyProvider difficultyFeature;
	
	public VanillaExhaustionFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.difficultyFeature = configuration.get(FeatureType.DIFFICULTY);
	}
	
	public static void initPlayer(Player player, boolean firstInit) {
		player.setTag(EXHAUSTION, 0.0f);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerTickEvent.class, event -> onTick(event.getPlayer()));
		
		node.addListener(PlayerBlockBreakEvent.class, event ->
				addExhaustion(event.getPlayer(), MODERN_BLOCK_BREAK_EXHAUSTION));
		
		node.addListener(PlayerMoveEvent.class, this::onMove);
	}
	
	protected void onTick(Player player) {
		if (player.getGameMode().invulnerable()) return;
		
		float exhaustion = getExhaustion(player);
		if (exhaustion > 4) {
			player.setTag(EXHAUSTION, exhaustion - 4);
			if (player.getFoodSaturation() > 0) {
				player.setFoodSaturation(Math.max(player.getFoodSaturation() - 1, 0));
			} else if (difficultyFeature == null || difficultyFeature.getValue(player) != Difficulty.PEACEFUL) {
				player.setFood(Math.max(player.getFood() - 1, 0));
			}
		}
	}
	
	protected void onMove(PlayerMoveEvent event) {
		Player player = event.getPlayer();
		if (player.getVehicle() != null) return;
		
		double xDiff = event.getNewPosition().x() - player.getPosition().x();
		double yDiff = event.getNewPosition().y() - player.getPosition().y();
		double zDiff = event.getNewPosition().z() - player.getPosition().z();
		boolean onGround = event.isOnGround();
		
		// ServerGamePacketListenerImpl: jumpFromGround when leaving the ground while moving up.
		if (player.isOnGround() && !onGround && yDiff > 0.0D) {
			addExhaustion(player, player.isSprinting() ? MODERN_SPRINT_JUMP_EXHAUSTION : MODERN_JUMP_EXHAUSTION);
		}
		
		// ServerPlayer.checkMovementStatistics
		Instance instance = player.getInstance();
		Pos pos = event.getNewPosition();
		boolean eyeInWater = instance != null && isWater(instance.getBlock(pos.add(0, player.getEyeHeight(), 0)));
		boolean inWater = eyeInWater || (instance != null && isWater(instance.getBlock(pos)));
		if (player.getPose() == EntityPose.SWIMMING || eyeInWater) {
			int l = Math.round((float) Math.sqrt(xDiff * xDiff + yDiff * yDiff + zDiff * zDiff) * 100.0F);
			if (l > 0) addExhaustion(player, MODERN_SWIM_METER_EXHAUSTION * l * 0.01F);
		} else if (inWater) {
			int l = Math.round((float) Math.sqrt(xDiff * xDiff + zDiff * zDiff) * 100.0F);
			if (l > 0) addExhaustion(player, MODERN_SWIM_METER_EXHAUSTION * l * 0.01F);
		} else if (onGround && player.isSprinting()) {
			int l = Math.round((float) Math.sqrt(xDiff * xDiff + zDiff * zDiff) * 100.0F);
			if (l > 0) addExhaustion(player, MODERN_SPRINT_METER_EXHAUSTION * l * 0.01F);
		}
	}
	
	private static boolean isWater(Block block) {
		return block.compare(Block.WATER) || "true".equals(block.getProperty("waterlogged"));
	}
	
	@Override
	public void addExhaustion(Player player, float exhaustion) {
		if (player.getGameMode().invulnerable()) return;
		PlayerExhaustEvent playerExhaustEvent = new PlayerExhaustEvent(player, exhaustion);
		EventDispatcher.callCancellable(playerExhaustEvent, () -> player.setTag(EXHAUSTION,
				Math.min(getExhaustion(player) + playerExhaustEvent.getAmount(), MAX_EXHAUSTION)));
	}
	
	@Override
	public void addAttackExhaustion(Player player) {
		addExhaustion(player, MODERN_ATTACK_EXHAUSTION);
	}
	
	@Override
	public void addDamageExhaustion(Player player, DamageType type) {
		addExhaustion(player, type.exhaustion());
	}
	
	@Override
	public void applyHungerEffect(Player player, int amplifier) {
		addExhaustion(player, MODERN_HUNGER_EFFECT_EXHAUSTION_PER_TICK
				* (float) (amplifier + 1));
	}
}
