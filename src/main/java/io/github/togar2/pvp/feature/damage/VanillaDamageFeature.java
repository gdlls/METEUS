package io.github.togar2.pvp.feature.damage;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.events.EntityPreDeathEvent;
import io.github.togar2.pvp.events.FinalDamageEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.armor.ArmorFeature;
import io.github.togar2.pvp.feature.armor.VanillaArmorFeature;
import io.github.togar2.pvp.feature.block.BlockFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.food.ExhaustionFeature;
import io.github.togar2.pvp.feature.item.ItemDamageFeature;
import io.github.togar2.pvp.feature.knockback.KnockbackFeature;
import io.github.togar2.pvp.player.CombatPlayer;
import io.github.togar2.pvp.feature.provider.DifficultyProvider;
import io.github.togar2.pvp.feature.totem.TotemFeature;
import io.github.togar2.pvp.feature.tracking.TrackingFeature;
import io.github.togar2.pvp.utils.EntityUtil;
import net.kyori.adventure.key.Key;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.network.packet.server.play.DamageEventPacket;
import net.minestom.server.network.packet.server.play.SoundEffectPacket;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.tag.Tag;

import java.util.Objects;

/**
 * Vanilla implementation of {@link DamageFeature}.
 * Supports blocking, knockback, totems, armor, etc.
 */
public class VanillaDamageFeature implements DamageFeature, RegistrableFeature {
	public static final int DEFAULT_INVULNERABILITY_TICKS = 20;
	public static final int DAMAGE_COOLDOWN_THRESHOLD_TICKS = 10;
	public static final int DEFAULT_HURT_ANIMATION_TICKS = 10;
	public static long getDamageCooldownEndTick(long currentTick, int invulnerabilityTicks) {
		if (invulnerabilityTicks < 0) invulnerabilityTicks = 0;
		return currentTick + (invulnerabilityTicks > 10 ? invulnerabilityTicks - 10 : 0);
	}
	public static boolean shouldUseDamageCooldown(io.github.togar2.pvp.damage.DamageTypeInfo info, long aliveTicks, long nextDamageTick) {
		return !info.bypassesCooldown() && aliveTicks < nextDamageTick;
	}
	public static float scaleDamageWithDifficulty(net.minestom.server.world.Difficulty difficulty, float damage) {
		if (difficulty == net.minestom.server.world.Difficulty.PEACEFUL) return 0.0f;
		if (difficulty == net.minestom.server.world.Difficulty.EASY) return Math.min(damage / 2.0f + 1.0f, damage);
		if (difficulty == net.minestom.server.world.Difficulty.HARD) return damage * 1.5f;
		return damage;
	}
	public static boolean shouldApplyDamageExhaustion(float finalDamage, float absorption, boolean blocked) {
		return !blocked && finalDamage > absorption && finalDamage > 0.0f;
	}
	public static boolean shouldDamageArmorForAbsorb(io.github.togar2.pvp.damage.DamageTypeInfo info, float damage) {
		return damage > 0.0f && !info.bypassesArmor();
	}
	public static final DefinedFeature<VanillaDamageFeature> DEFINED = new DefinedFeature<>(
			FeatureType.DAMAGE, VanillaDamageFeature::new,
			FeatureType.DIFFICULTY, FeatureType.BLOCK, FeatureType.ARMOR, FeatureType.TOTEM,
			FeatureType.EXHAUSTION, FeatureType.KNOCKBACK, FeatureType.TRACKING,
			FeatureType.ITEM_DAMAGE
	);
	
	public static final Tag<Long> NEW_DAMAGE_TIME = Tag.Long("newDamageTime");
	public static final Tag<Float> LAST_DAMAGE_AMOUNT = Tag.Float("lastDamageAmount");
	
	private final FeatureConfiguration configuration;
	
	private DifficultyProvider difficultyProvider;
	
	private BlockFeature blockFeature;
	private ArmorFeature armorFeature;
	private TotemFeature totemFeature;
	private ExhaustionFeature exhaustionFeature;
	private KnockbackFeature knockbackFeature;
	private TrackingFeature trackingFeature;
	private ItemDamageFeature itemDamageFeature;
	
	
	public VanillaDamageFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.difficultyProvider = configuration.get(FeatureType.DIFFICULTY);
		this.blockFeature = configuration.get(FeatureType.BLOCK);
		this.armorFeature = configuration.get(FeatureType.ARMOR);
		this.totemFeature = configuration.get(FeatureType.TOTEM);
		this.exhaustionFeature = configuration.get(FeatureType.EXHAUSTION);
		this.knockbackFeature = configuration.get(FeatureType.KNOCKBACK);
		this.trackingFeature = configuration.get(FeatureType.TRACKING);
		this.itemDamageFeature = configuration.get(FeatureType.ITEM_DAMAGE);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EntityDamageEvent.class, this::handleDamage);
	}
	
	protected void handleDamage(EntityDamageEvent event) {
		if (Boolean.TRUE.equals(event.getEntity().getTag(net.minestom.server.tag.Tag.Boolean("vanilla_combat_melee_processed")))) {
			return; // 1-4: Prevent double damage from VanillaCombatEngine
		}
		boolean shouldAnimate = event.shouldAnimate();
		
		// We will handle sound and animation ourselves
		event.setAnimation(false);
		SoundEvent sound = event.getSound();
		event.setSound(null);
		
		LivingEntity entity = event.getEntity();
		Damage damage = event.getDamage();
		Entity attacker = damage.getAttacker();
		if (entity instanceof io.github.togar2.pvp.player.CombatPlayer && entity instanceof Player player) {
			entity.setVelocity(io.github.togar2.pvp.utils.KnownMovement.realVelocity(player));
		}
		
		DamageType damageType = MinecraftServer.getDamageTypeRegistry().get(damage.getType());
		assert damageType != null;
		
		DamageTypeInfo typeInfo = DamageTypeInfo.of(damage.getType());
		if (event.getEntity() instanceof Player player && typeInfo.shouldScaleWithDifficulty(damage))
			damage.setAmount(scaleWithDifficulty(player, damage.getAmount()));
		
		if (typeInfo.fire() && entity.hasEffect(PotionEffect.FIRE_RESISTANCE)) {
			event.setCancelled(true);
			return;
		}
		
		// This will be used to determine whether knockback should be applied
		// We can't just check if the remaining damage is 0 because this would apply no knockback for snowballs & eggs
		boolean fullyBlocked = false;
		if (blockFeature.isDamageBlocked(entity, damage)) {
			fullyBlocked = blockFeature.applyBlock(entity, damage);
		}
		
		float amount = damage.getAmount();
		var key = entity.getEntityType().asKey();
		assert key != null;
		if (typeInfo.freeze() && Objects.requireNonNull(MinecraftServer.process().entityType().getTag(Key.key("minecraft:freeze_hurts_extra_types")))
				.contains(key)) {
			amount *= 5.0F;
		}
		
		if (typeInfo.damagesHelmet() && !entity.getEquipment(EquipmentSlot.HELMET).isAir()) {
			itemDamageFeature.damageArmor(entity, damageType, amount, EquipmentSlot.HELMET);
			amount *= 0.75F;
		}
		
		// Invulnerability ticks
		boolean hurtSoundAndAnimation = true;
		long newDamageTime = entity.hasTag(NEW_DAMAGE_TIME) ? entity.getTag(NEW_DAMAGE_TIME) : -10000;
		if (!typeInfo.bypassesCooldown() && entity.getAliveTicks() - newDamageTime < 0) {
			float lastDamage = entity.hasTag(LAST_DAMAGE_AMOUNT) ? entity.getTag(LAST_DAMAGE_AMOUNT) : 0;
			
			if (amount <= lastDamage) {
				event.setCancelled(true);
				return;
			}
			
			hurtSoundAndAnimation = false;
			amount = amount - lastDamage;
		}

		// vanilla 1.21.11 (LivingEntity.hurtServer:1172-1215): lastDamageTaken은
		// 방패 차단 후·freeze×5·헬멧×0.75 보정 후의 값이다 (갑옷 감소 전).
		// 이전에는 차단 전(amountBeforeProcessing) 값을 저장해, 방패로 완전 차단한
		// 직후의 동일 데미지 히트가 바닐라에선 통과하지만 여기선 취소됐다.
		float lastDamageTaken = amount;

		// Player.hurtArmor is invoked by getDamageAfterArmorAbsorb before
		// armor points, toughness, resistance and protection enchantments are
		// applied. Helmet-damaging sources have already damaged the helmet
		// once above and intentionally pass through this normal armor wear too.
		if (!typeInfo.bypassesArmor()) {
			itemDamageFeature.damageArmor(entity, damageType, amount,
					EquipmentSlot.BOOTS, EquipmentSlot.LEGGINGS,
					EquipmentSlot.CHESTPLATE, EquipmentSlot.HELMET);
		}
		
		// Process armor and effects
		int breachLevel = 0;
		if (attacker instanceof LivingEntity livingAttacker) {
			net.minestom.server.item.ItemStack weapon = livingAttacker.getItemInHand(net.minestom.server.entity.PlayerHand.MAIN);
			var enchantments = weapon.get(net.minestom.server.component.DataComponents.ENCHANTMENTS);
			if (enchantments != null) {
				breachLevel = Math.clamp(enchantments.level(net.minestom.server.item.enchant.Enchantment.BREACH), 0, 4);
			}
		}
		amount = armorFeature instanceof VanillaArmorFeature vanillaArmorFeature
				? vanillaArmorFeature.getDamageWithProtection(entity, damageType, amount, breachLevel)
				: armorFeature.getDamageWithProtection(entity, damageType, amount);
		
		damage.setAmount(amount);
		FinalDamageEvent finalDamageEvent = new FinalDamageEvent(entity, damage, 10, shouldAnimate);
		EventDispatcher.call(finalDamageEvent);
		// New amount has been set in the Damage class
		amount = damage.getAmount();
		
		if (finalDamageEvent.isCancelled()) {
			event.setCancelled(true);
			return;
		}

		boolean register = amount > 0;
		if (register && entity instanceof Player player)
			trackingFeature.recordDamage(player, attacker, damage);

		// Vanilla applies damage exhaustion only when damage remains after
		// blocking, armor/effects and absorption hearts.
		if (entity instanceof Player player
				&& shouldApplyDamageExhaustion(amount, player.getAdditionalHearts(), fullyBlocked))
			exhaustionFeature.addDamageExhaustion(player, damageType);
		
		// LivingEntity.lastHurt stores the post-block, pre-armor amount even when
		// the hit was fully absorbed or blocked (it equals the raw incoming amount
		// for non-blocked hits). Retaining the vanilla value here keeps the
		// ten-tick replacement window identical.
		entity.setTag(LAST_DAMAGE_AMOUNT, lastDamageTaken);
		
		if (hurtSoundAndAnimation) {
			// vanilla 1.21.11: timeUntilRegen = 20 is set even for fully-blocked
			// hits — blocking consumes the invulnerability window, so a follow-up
			// hit inside it only deals the excess over lastDamageTaken(0).
			if (!typeInfo.bypassesCooldown()) {
				entity.setTag(NEW_DAMAGE_TIME, entity.getAliveTicks() + finalDamageEvent.getInvulnerabilityTicks());
			}
			
			if (fullyBlocked) {
				// Shield status
				entity.triggerStatus((byte) 29);
			} else if (finalDamageEvent.shouldAnimate()) {
				entity.sendPacketToViewersAndSelf(new DamageEventPacket(
						entity.getEntityId(),
						MinecraftServer.getDamageTypeRegistry().getId(damage.getType()),
						damage.getAttacker() == null ? 0 : damage.getAttacker().getEntityId() + 1,
						damage.getSource() == null ? 0 : damage.getSource().getEntityId() + 1,
						null
				));
			}
			
			if (!DamageTypeInfo.hasNoKnockback(damage.getType())) {
				// Vanilla 1.21.11: LivingEntity.hurtServer applies knockback(0.4, xd, zd)
				// regardless of blocking or attacker presence — a fully-blocked hit still
				// pushes the defender. Direction comes from the projectile or source
				// position. Explosions are excluded via NO_KNOCKBACK tag.
				knockbackFeature.applyDamageKnockback(damage, entity);
				// Send immediate velocity update to prevent knockback delay
				if (entity instanceof CombatPlayer custom)
					custom.sendImmediateVelocityUpdate();
			}
		}
		
		if (fullyBlocked) {
			event.setCancelled(true);
			return;
		}
		
		boolean death = false;
		float totalHealth = entity.getHealth() +
				(entity instanceof Player player ? player.getAdditionalHearts() : 0);
		if (totalHealth - amount <= 0) {
			boolean totem = totemFeature.tryProtect(entity, damageType);
			
			if (totem) {
				event.setCancelled(true);
			} else {
				death = true;
				if (hurtSoundAndAnimation) {
					// Death sound
					sound = entity instanceof Player ? SoundEvent.ENTITY_PLAYER_DEATH : SoundEvent.ENTITY_GENERIC_DEATH;
				}
			}
		} else if (hurtSoundAndAnimation) {
			// Workaround to have different types make a different sound,
			// but only if the sound has not been changed by damage#getSound
			if (entity instanceof Player && sound == SoundEvent.ENTITY_PLAYER_HURT) {
				String effects = damageType.effects();
				if (effects != null) sound = switch (effects) {
					case "thorns" -> SoundEvent.ENCHANT_THORNS_HIT;
					case "drowning" -> SoundEvent.ENTITY_PLAYER_HURT_DROWN;
					case "burning" -> SoundEvent.ENTITY_PLAYER_HURT_ON_FIRE;
					case "poking" -> SoundEvent.ENTITY_PLAYER_HURT_SWEET_BERRY_BUSH;
					case "freezing" -> SoundEvent.ENTITY_PLAYER_HURT_FREEZE;
					default -> sound;
				};
			}
		}
		
		if (hurtSoundAndAnimation) {
			// Play sound (copied from Minestom, because of complications with cancelling)
			if (sound != null) entity.sendPacketToViewersAndSelf(new SoundEffectPacket(
					sound, entity instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE,
					entity.getPosition(),
					1.0f, (java.util.concurrent.ThreadLocalRandom.current().nextFloat() - java.util.concurrent.ThreadLocalRandom.current().nextFloat()) * 0.2f + 1.0f, 0
			));
		}
		
		damage.setAmount(amount);
		
		if (death && !event.isCancelled()) {
			EntityPreDeathEvent entityPreDeathEvent = new EntityPreDeathEvent(entity, damage);
			EventDispatcher.call(entityPreDeathEvent);
			if (entityPreDeathEvent.isCancelled()) event.setCancelled(true);
			if (entityPreDeathEvent.isCancelDeath()) amount = 0;
		}
		
		damage.setAmount(amount);
		
		// lastDamage field is set when event is not cancelled but should also when cancelled
		if (register) EntityUtil.setLastDamage(entity, damage);
		
		// The Minestom damage method should return false if there was no hurt animation,
		// because otherwise the attack feature will deal extra knockback
		if (!event.isCancelled() && !hurtSoundAndAnimation) {
			event.setCancelled(true);
			damageManually(entity, amount);
		}
	}
	
	protected float scaleWithDifficulty(Player player, float amount) {
		return switch (difficultyProvider.getValue(player)) {
			case PEACEFUL -> -1;
			case EASY -> Math.min(amount / 2.0f + 1.0f, amount);
			case HARD -> amount * 3.0f / 2.0f;
			default -> amount;
		};
	}
	
	private static void damageManually(LivingEntity entity, float damage) {
		// Additional hearts support
		if (entity instanceof Player player) {
			final float additionalHearts = player.getAdditionalHearts();
			if (additionalHearts > 0) {
				if (damage > additionalHearts) {
					damage -= additionalHearts;
					player.setAdditionalHearts(0);
				} else {
					player.setAdditionalHearts(additionalHearts - damage);
					damage = 0;
				}
			}
		}
		
		// Set the final entity health
		entity.setHealth(entity.getHealth() - damage);
	}
}
