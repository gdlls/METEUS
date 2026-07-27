package io.github.togar2.pvp.feature.food;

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
		
		double xDiff = event.getNewPosition().x() - player.getPosition().x();
		double yDiff = event.getNewPosition().y() - player.getPosition().y();
		double zDiff = event.getNewPosition().z() - player.getPosition().z();
		
		// Check if movement was a jump
		if (yDiff > 0.0D && player.isOnGround()) {
			if (player.isSprinting()) {
				addExhaustion(player, MODERN_SPRINT_JUMP_EXHAUSTION);
			} else {
				addExhaustion(player, MODERN_JUMP_EXHAUSTION);
			}
		}
		
		if (player.isOnGround()) {
			int l = (int) Math.round(Math.sqrt(xDiff * xDiff + zDiff * zDiff) * 100.0f);
			if (l > 0) addExhaustion(player, (player.isSprinting() ? 0.1f : 0.0f) * (float) l * 0.01f);
		} else {
			if (Objects.requireNonNull(player.getInstance()).getBlock(player.getPosition()).compare(Block.WATER)) {
				int l = (int) Math.round(Math.sqrt(xDiff * xDiff + yDiff * yDiff + zDiff * zDiff) * 100.0f);
				if (l > 0) addExhaustion(player, 0.01f * (float) l * 0.01f);
			}
		}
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
