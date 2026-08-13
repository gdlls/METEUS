package io.github.togar2.pvp.feature.effect;

import io.github.togar2.pvp.entity.projectile.Arrow;
import io.github.togar2.pvp.events.PotionVisibilityEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.food.ExhaustionFeature;
import io.github.togar2.pvp.feature.food.FoodFeature;
import io.github.togar2.pvp.potion.effect.CombatPotionEffect;
import io.github.togar2.pvp.potion.effect.CombatPotionEffects;
import io.github.togar2.pvp.potion.item.CombatPotionType;
import io.github.togar2.pvp.potion.item.CombatPotionTypes;
import net.kyori.adventure.util.RGBLike;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.metadata.LivingEntityMeta;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityDeathEvent;
import net.minestom.server.event.entity.EntityPotionAddEvent;
import net.minestom.server.event.entity.EntityPotionRemoveEvent;
import net.minestom.server.event.entity.EntityTickEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.component.PotionContents;
import net.minestom.server.particle.Particle;
import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.potion.PotionType;
import net.minestom.server.potion.TimedPotion;
import net.minestom.server.tag.Tag;
import org.jetbrains.annotations.Nullable;

import java.util.*;

/**
 * Vanilla implementation of {@link EffectFeature}
 */
public class VanillaEffectFeature implements EffectFeature, RegistrableFeature {
	public static int getSplashDuration(int duration, double proximity, float durationScale) {
		return (int) (duration * proximity * durationScale + 0.5D);
	}
	public static boolean shouldApplySplashDuration(int duration) {
		return duration > 20;
	}
	public static final DefinedFeature<VanillaEffectFeature> DEFINED = new DefinedFeature<>(
			FeatureType.EFFECT, VanillaEffectFeature::new,
			FeatureType.EXHAUSTION, FeatureType.FOOD
	);
	
	private static final Tag<Map<PotionEffect, EffectChain>> EFFECT_CHAINS =
			Tag.Transient("vanillaEffectChains");
	private static final Tag<Boolean> INTERNAL_REPLACEMENT =
			Tag.Boolean("internalEffectReplacement");
	public static final int DEFAULT_POTION_COLOR = 0xff385dc6;
	
	private final FeatureConfiguration configuration;
	
	private ExhaustionFeature exhaustionFeature;
	private FoodFeature foodFeature;
	
	public VanillaEffectFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.exhaustionFeature = configuration.get(FeatureType.EXHAUSTION);
		this.foodFeature = configuration.get(FeatureType.FOOD);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EntityDeathEvent.class, event ->
				event.getEntity().clearEffects());
		
		node.addListener(EntityTickEvent.class, event -> {
			if (!(event.getEntity() instanceof LivingEntity entity)) return;
			Map<PotionEffect, EffectChain> chains = getEffectChains(entity);
			
			for (TimedPotion timedPotion : entity.getActiveEffects()) {
				Potion potion = timedPotion.potion();
				EffectChain chain = chains.computeIfAbsent(potion.effect(), ignored ->
						EffectChain.fromTimedPotion(entity, timedPotion));
				CombatPotionEffect combatEffect = CombatPotionEffects.get(potion.effect());
				if (combatEffect == null) {
					entity.removeEffect(potion.effect());
					continue;
				}

				int tickDuration = chain.duration == Potion.INFINITE_DURATION
						? (int) Math.min(Integer.MAX_VALUE, entity.getAliveTicks())
						: chain.duration;
				if (tickDuration > 0
						&& combatEffect.canApplyUpdateEffect(tickDuration, chain.amplifier)) {
					combatEffect.applyUpdateEffect(
							entity, chain.amplifier, exhaustionFeature, foodFeature);
				}

				chain.tickDown();
				if (chain.duration == 0 && chain.hidden != null) {
					EffectChain promoted = chain.hidden;
					chains.put(potion.effect(), promoted);
					replaceVisibleEffect(entity, promoted.toPotion());
				}
			}
			
			if (entity instanceof Player player && player.hasEffect(PotionEffect.ABSORPTION) && player.getAdditionalHearts() <= 0) {
				player.removeEffect(PotionEffect.ABSORPTION);
			}
		});
		
		node.addListener(EntityPotionAddEvent.class, event -> {
			if (!(event.getEntity() instanceof LivingEntity entity)) return;
			Potion incoming = event.getPotion();
			CombatPotionEffect combatEffect = CombatPotionEffects.get(incoming.effect());
			if (combatEffect == null) {
				event.setCancelled(true);
				return;
			}
			
			// vanilla 1.21.11: 인스턴트 효과(instant_health/instant_damage/saturation)는
			// 저장하지 않고 적용 즉시 한 번만 처리 (PotionContents.applyToLivingEntity:
			// isInstantenous() → applyInstantenousEffect(scale 1.0)).
			// 이전에는 addEffect로 들어온 duration 0 인스턴트 효과가 체인에 쌓여
			// applyUpdateEffect의 canApplyUpdateEffect(duration>=1)에서 걸러져
			// 마시는 즉시 효과(치유 등)가 전혀 발동하지 않았음.
			if (combatEffect.isInstant()) {
				combatEffect.applyInstantEffect(
						null, null, entity, incoming.amplifier(), 1.0,
						exhaustionFeature, foodFeature);
				event.setCancelled(true);
				return;
			}

			if (Boolean.TRUE.equals(entity.getTag(INTERNAL_REPLACEMENT))) {
				combatEffect.onApplied(entity, incoming.amplifier());
				combatEffect.onAttributesChanged(entity);
				return;
			}

			Map<PotionEffect, EffectChain> chains = getEffectChains(entity);
			TimedPotion current = entity.getEffect(incoming.effect());
			if (current == null) {
				chains.put(incoming.effect(), new EffectChain(incoming));
				combatEffect.onApplied(entity, incoming.amplifier());
				combatEffect.onAttributesChanged(entity);
				combatEffect.onStarted(entity, incoming.amplifier());
				updatePotionVisibility(entity, incoming);
				return;
			}

			EffectChain chain = chains.computeIfAbsent(incoming.effect(), ignored ->
					EffectChain.fromTimedPotion(entity, current));
			boolean visibleChanged = chain.update(incoming);
			event.setCancelled(true);

			if (visibleChanged) {
				replaceVisibleEffect(entity, chain.toPotion());
			}
			combatEffect.onStarted(entity, incoming.amplifier());
			updatePotionVisibility(entity);
		});
		
		node.addListener(EntityPotionRemoveEvent.class, event -> {
			if (!(event.getEntity() instanceof LivingEntity entity)) return;
			
			CombatPotionEffect combatPotionEffect = CombatPotionEffects.get(event.getPotion().effect());
			if (combatPotionEffect != null) {
				combatPotionEffect.onRemoved(entity, event.getPotion().amplifier());
				if (!Boolean.TRUE.equals(entity.getTag(INTERNAL_REPLACEMENT))) {
					combatPotionEffect.onAttributesChanged(entity);
				}
			}

			if (!Boolean.TRUE.equals(entity.getTag(INTERNAL_REPLACEMENT))) {
				Map<PotionEffect, EffectChain> chains = entity.getTag(EFFECT_CHAINS);
				if (chains != null) {
					chains.remove(event.getPotion().effect());
					if (chains.isEmpty()) entity.removeTag(EFFECT_CHAINS);
				}
			}
			
			// Minestom emits the removal event before mutating its effect list.
			MinecraftServer.getSchedulerManager()
					.buildTask(() -> updatePotionVisibility(entity))
					.delay(net.minestom.server.timer.TaskSchedule.nextTick())
					.schedule();
		});
	}
	
	private Map<PotionEffect, EffectChain> getEffectChains(Entity entity) {
		Map<PotionEffect, EffectChain> chains = entity.getTag(EFFECT_CHAINS);
		if (chains == null) {
			chains = new HashMap<>();
			entity.setTag(EFFECT_CHAINS, chains);
		}
		return chains;
	}

	private void replaceVisibleEffect(LivingEntity entity, Potion replacement) {
		entity.setTag(INTERNAL_REPLACEMENT, true);
		try {
			entity.removeEffect(replacement.effect());
			entity.addEffect(replacement);
		} finally {
			entity.removeTag(INTERNAL_REPLACEMENT);
		}
	}
	
	@Override
	public int getPotionColor(PotionContents contents) {
		if (contents.customColor() != null) {
			RGBLike rgbLike = contents.customColor();
			return PotionColorUtils.rgba(255, rgbLike.red(), rgbLike.green(), rgbLike.blue());
		} else if (contents.equals(PotionContents.EMPTY)) {
			return DEFAULT_POTION_COLOR;
		} else {
			Collection<Potion> effects = getAllPotions(contents);
			int color = PotionColorUtils.getPotionColor(effects);
			return color == -1 ? DEFAULT_POTION_COLOR : color;
		}
	}
	
	@Override
	public List<Potion> getAllPotions(PotionType potionType,
	                                  Collection<net.minestom.server.potion.CustomPotionEffect> customEffects) {
		CombatPotionType combatPotionType = CombatPotionTypes.get(potionType);
		return combatPotionType == null ? List.of() : combatPotionType.getEffects();
	}
	
	@Override
	public void updatePotionVisibility(LivingEntity entity) {
		updatePotionVisibility(entity, null);
	}

	private void updatePotionVisibility(LivingEntity entity, @Nullable Potion pending) {
		boolean ambient;
		List<Particle> particles;
		boolean invisible;
		
		if (entity instanceof Player player && player.getGameMode() == GameMode.SPECTATOR) {
			ambient = false;
			particles = List.of();
			invisible = true;
		} else {
			List<Potion> effects = new ArrayList<>();
			for (TimedPotion timedPotion : entity.getActiveEffects()) {
				Potion potion = timedPotion.potion();
				if (pending == null || potion.effect() != pending.effect()) {
					effects.add(potion);
				}
			}
			if (pending != null) effects.add(pending);
			if (effects.isEmpty()) {
				ambient = false;
				particles = List.of();
				invisible = false;
			} else {
				ambient = true;
				particles = new ArrayList<>();
				
				for (Potion potion : effects) {
					if (!potion.isAmbient()) {
						ambient = false;
					}
					
					if (potion.hasParticles()) {
						CombatPotionEffect effect = CombatPotionEffects.get(potion.effect());
						if (effect != null) particles.add(effect.getParticle(potion));
					}
				}
				
				invisible = entity.hasEffect(PotionEffect.INVISIBILITY);
			}
		}
		
		PotionVisibilityEvent potionVisibilityEvent = new PotionVisibilityEvent(entity, ambient, particles, invisible);
		EventDispatcher.callCancellable(potionVisibilityEvent, () -> {
			LivingEntityMeta meta = (LivingEntityMeta) entity.getEntityMeta();
			
			meta.setPotionEffectAmbient(potionVisibilityEvent.isAmbient());
			meta.setEffectParticles(potionVisibilityEvent.getParticles());
			meta.setInvisible(potionVisibilityEvent.isInvisible());
		});
	}
	
	@Override
	public void addArrowEffects(LivingEntity entity, Arrow arrow) {
		PotionContents potionContents = arrow.getPotion();
		
		CombatPotionType combatPotionType = CombatPotionTypes.get(potionContents.potion());
		if (combatPotionType != null) {
			for (Potion potion : combatPotionType.getEffects()) {
				CombatPotionEffect combatPotionEffect = CombatPotionEffects.get(potion.effect());
				if (combatPotionEffect.isInstant()) {
					// vanilla AbstractArrow.onHitEntity: applyInstantenousEffect(level, this, this.getOwner(), ...)
					combatPotionEffect.applyInstantEffect(arrow, arrow.getShooter(),
							entity, potion.amplifier(), 1.0, exhaustionFeature, foodFeature);
				} else {
					int duration = Math.max(
							(int) (potion.duration() * arrow.getPotionDurationScale()), 1);
					entity.addEffect(new Potion(potion.effect(), potion.amplifier(), duration, potion.flags()));
				}
			}
		}
	}
	
	@Override
	public void addSplashPotionEffects(LivingEntity entity, PotionContents potionContents, double proximity,
	                                   float durationScale,
	                                   @Nullable Entity source, @Nullable Entity attacker) {
		for (Potion potion : getAllPotions(potionContents)) {
			CombatPotionEffect combatPotionEffect = CombatPotionEffects.get(potion.effect());
			if (combatPotionEffect.isInstant()) {
				combatPotionEffect.applyInstantEffect(source, attacker,
						entity, potion.amplifier(), proximity, exhaustionFeature, foodFeature);
			} else {
				int duration = getSplashDuration(
						potion.duration(), proximity, durationScale);
				
				if (duration > 20) {
					entity.addEffect(new Potion(potion.effect(), potion.amplifier(), duration, potion.flags()));
				}
			}
		}
	}
	
	private static final class EffectChain {
		private final PotionEffect effect;
		private int amplifier;
		private int duration;
		private byte flags;
		private EffectChain hidden;

		private EffectChain(Potion potion) {
			this(potion.effect(), potion.amplifier(), potion.duration(), potion.flags(), null);
		}

		private EffectChain(PotionEffect effect, int amplifier, int duration,
		                    byte flags, @Nullable EffectChain hidden) {
			this.effect = effect;
			this.amplifier = Math.clamp(amplifier, 0, 255);
			this.duration = duration;
			this.flags = flags;
			this.hidden = hidden;
		}

		private static EffectChain fromTimedPotion(Entity entity, TimedPotion timedPotion) {
			Potion potion = timedPotion.potion();
			int remaining = potion.duration();
			if (remaining != Potion.INFINITE_DURATION) {
				long elapsed = Math.max(0, entity.getAliveTicks() - timedPotion.startingTicks());
				remaining = (int) Math.max(0, remaining - elapsed);
			}
			return new EffectChain(
					potion.effect(), potion.amplifier(), remaining, potion.flags(), null);
		}

		private boolean update(Potion incoming) {
			boolean changed = false;
			if (incoming.amplifier() > amplifier) {
				if (isShorter(incoming.duration(), duration)) {
					hidden = new EffectChain(effect, amplifier, duration, flags, hidden);
				}
				amplifier = incoming.amplifier();
				duration = incoming.duration();
				changed = true;
			} else if (isShorter(duration, incoming.duration())) {
				if (incoming.amplifier() == amplifier) {
					duration = incoming.duration();
					changed = true;
				} else if (hidden == null) {
					hidden = new EffectChain(incoming);
				} else {
					hidden.update(incoming);
				}
			}

			boolean currentAmbient = hasFlag(Potion.AMBIENT_FLAG);
			boolean incomingAmbient = (incoming.flags() & Potion.AMBIENT_FLAG) != 0;
			if ((!incomingAmbient && currentAmbient) || changed) {
				changed |= setFlag(Potion.AMBIENT_FLAG, incomingAmbient);
			}
			changed |= setFlag(Potion.PARTICLES_FLAG, incoming.hasParticles());
			changed |= setFlag(Potion.ICON_FLAG, incoming.hasIcon());
			return changed;
		}

		private boolean setFlag(byte mask, boolean value) {
			byte next = value ? (byte) (flags | mask) : (byte) (flags & ~mask);
			if (next == flags) return false;
			flags = next;
			return true;
		}

		private boolean hasFlag(byte mask) {
			return (flags & mask) == mask;
		}

		private void tickDown() {
			if (hidden != null) hidden.tickDown();
			if (duration > 0) duration--;
		}

		private Potion toPotion() {
			return new Potion(effect, amplifier, duration, flags);
		}

		private static boolean isShorter(int duration, int otherDuration) {
			return duration != Potion.INFINITE_DURATION
					&& (otherDuration == Potion.INFINITE_DURATION || duration < otherDuration);
		}
	}
}
