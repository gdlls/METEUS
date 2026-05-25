package io.github.togar2.pvp.feature.block;

import java.util.concurrent.ThreadLocalRandom;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.events.DamageBlockEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.cooldown.ItemCooldownFeature;
import io.github.togar2.pvp.feature.item.ItemDamageFeature;
import io.github.togar2.pvp.utils.CombatVersion;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerHand;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.metadata.LivingEntityMeta;
import net.minestom.server.entity.metadata.projectile.AbstractArrowMeta;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.BlocksAttacks;
import net.minestom.server.sound.SoundEvent;

/**
 * Vanilla implementation of {@link BlockFeature}
 */
public class VanillaBlockFeature implements BlockFeature {
	public static final DefinedFeature<VanillaBlockFeature> DEFINED = new DefinedFeature<>(
			FeatureType.BLOCK, VanillaBlockFeature::new,
			FeatureType.ITEM_DAMAGE, FeatureType.ITEM_COOLDOWN, FeatureType.VERSION
	);
	
	private final FeatureConfiguration configuration;
	
	private ItemDamageFeature itemDamageFeature;
	private ItemCooldownFeature itemCooldownFeature;
	private CombatVersion version;
	
	public VanillaBlockFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.itemDamageFeature = configuration.get(FeatureType.ITEM_DAMAGE);
		this.itemCooldownFeature = configuration.get(FeatureType.ITEM_COOLDOWN);
		this.version = configuration.get(FeatureType.VERSION);
	}
	
	protected boolean isPiercing(Damage damage) {
		Entity source = damage.getSource();
		if (source != null && source.getEntityMeta() instanceof AbstractArrowMeta) {
			return ((AbstractArrowMeta) source.getEntityMeta()).getPiercingLevel() > 0;
		}
		
		return false;
	}
	
	@Override
	public boolean isDamageBlocked(LivingEntity entity, Damage damage) {
		if (damage.getAmount() <= 0) return false;
		DamageTypeInfo info = DamageTypeInfo.of(damage.getType());
		BlockingItem blockingItem = getBlockingItem(entity);
		if (blockingItem == null) return false;
		BlocksAttacks blocksAttacks = blockingItem.stack().get(DataComponents.BLOCKS_ATTACKS);
		if (blocksAttacks == null) return false;
		var bypassedBy = blocksAttacks.bypassedBy() == null ? null : MinecraftServer.process().damageType().getTag(blocksAttacks.bypassedBy());
		
		// If damage doesn't bypass the blocking item, no piercing, and the blocking delay has elapsed.
		if (!info.unblockable() && (bypassedBy == null || !bypassedBy.contains(damage.getType())) && !isPiercing(damage)) {
			if (version.legacy()) return true;

			if (entity instanceof Player player) {
				long requiredTicks = (long) Math.ceil(blocksAttacks.blockDelaySeconds() * 20.0f);
				if (player.getCurrentItemUseTime() < requiredTicks) {
					return false;
				}
			}
			
			return damage.getSource() == null || isWithinBlockingAngle(entity, damage.getSource(), blocksAttacks);
		}
		
		return false;
	}
	
	@Override
	public boolean applyBlock(LivingEntity entity, Damage damage) {
		float amount = damage.getAmount();
		BlockingItem blockingItem = getBlockingItem(entity);
		BlocksAttacks blocksAttacks = blockingItem == null ? null : blockingItem.stack().get(DataComponents.BLOCKS_ATTACKS);
		float resultingDamage = version.legacy() ? Math.max(0, (amount + 1) * 0.5f) : getBlockedDamage(amount, damage, blocksAttacks);
		
		DamageBlockEvent damageBlockEvent = new DamageBlockEvent(entity, amount, resultingDamage, false);
		EventDispatcher.call(damageBlockEvent);
		if (damageBlockEvent.isCancelled()) return false;
		damage.setAmount(damageBlockEvent.getResultingDamage());
		
		float blockedDamage = Math.max(0.0f, amount - damageBlockEvent.getResultingDamage());
		if (blockingItem != null && blocksAttacks != null && blockedDamage >= blocksAttacks.itemDamage().threshold()) {
			int shieldDamage = Math.max(0, (int) Math.floor(blocksAttacks.itemDamage().base() + blockedDamage * blocksAttacks.itemDamage().factor()));
			PlayerHand hand = blockingItem.hand();
			itemDamageFeature.damageEquipment(
					entity,
					hand == PlayerHand.MAIN ?
							EquipmentSlot.MAIN_HAND : EquipmentSlot.OFF_HAND,
					shieldDamage
			);
			
			if (entity.getItemInHand(hand).isAir()) {
				((LivingEntityMeta) entity.getEntityMeta()).setHandActive(false);
				entity.getViewersAsAudience().playSound(Sound.sound(
						SoundEvent.ITEM_SHIELD_BREAK, Sound.Source.PLAYER,
						0.8f, 0.8f + ThreadLocalRandom.current().nextFloat(0.4f)
				));
			}
		}
		
		// Take shield hit (knockback and disabling)
		DamageTypeInfo info = DamageTypeInfo.of(damage.getType());
		if (!info.projectile() && damage.getAttacker() instanceof LivingEntity attacker)
			takeShieldHit(entity, attacker, damageBlockEvent.knockbackAttacker(), blocksAttacks,
					blockingItem == null ? Material.SHIELD : blockingItem.stack().material());
		
		return damageBlockEvent.getResultingDamage() == 0;
	}
	
	protected void takeShieldHit(LivingEntity entity, LivingEntity attacker, boolean applyKnockback,
	                             BlocksAttacks blocksAttacks, Material blockingMaterial) {
		if (applyKnockback) {
			Pos entityPos = entity.getPosition();
			Pos attackerPos = attacker.getPosition();
			attacker.takeKnockback(0.5F,
					attackerPos.x() - entityPos.x(),
					attackerPos.z() - entityPos.z()
			);
		}
		
		if (!(entity instanceof Player)) return;
		float disableSeconds = getDisableBlockingSeconds(attacker);
		if (disableSeconds > 0.0f) {
			float cooldownScale = blocksAttacks == null ? 1.0f : blocksAttacks.disableCooldownScale();
			disableShield((Player) entity, blockingMaterial, Math.max(1, Math.round(disableSeconds * cooldownScale * 20.0f)));
		}
	}
	
	protected void disableShield(Player player, Material material, int cooldownTicks) {
		itemCooldownFeature.setCooldown(player, material.key().asString(), cooldownTicks);
		
		// Shield disable status
		player.triggerStatus((byte) 30);
		player.triggerStatus((byte) 9);
		
		PlayerHand hand = player.getPlayerMeta().getActiveHand();
		player.refreshActiveHand(false, hand == PlayerHand.OFF, false);
	}

	private static BlockingItem getBlockingItem(LivingEntity entity) {
		if (!(entity.getEntityMeta() instanceof LivingEntityMeta meta) || !meta.isHandActive()) return null;
		PlayerHand hand = meta.getActiveHand();
		ItemStack stack = entity.getItemInHand(hand);
		return stack.get(DataComponents.BLOCKS_ATTACKS) == null ? null : new BlockingItem(hand, stack);
	}

	private static boolean isWithinBlockingAngle(LivingEntity entity, Entity source, BlocksAttacks blocksAttacks) {
		Pos sourcePos = source.getPosition();
		Pos entityPos = entity.getPosition();
		Vec incomingDirection = entityPos.asVec().sub(sourcePos.asVec()).withY(0);
		if (incomingDirection.lengthSquared() <= 1.0E-7) return true;

		Vec lookDirection = entityPos.direction().withY(0);
		if (lookDirection.lengthSquared() <= 1.0E-7) return false;

		double dot = incomingDirection.normalize().dot(lookDirection.normalize());
		double threshold = -Math.cos(Math.toRadians(blocksAttacks.damageReductions().stream()
				.map(BlocksAttacks.DamageReduction::horizontalBlockingAngle)
				.max(Float::compare)
				.orElse(90.0f) * 0.5f));
		return dot <= threshold;
	}

	private static float getBlockedDamage(float amount, Damage damage, BlocksAttacks blocksAttacks) {
		if (blocksAttacks == null) return amount;

		float blocked = 0.0f;
		for (BlocksAttacks.DamageReduction reduction : blocksAttacks.damageReductions()) {
			if (reduction.type() != null && !reduction.type().contains(damage.getType())) continue;
			blocked = Math.max(blocked, reduction.base() + amount * reduction.factor());
		}
		return Math.max(0.0f, amount - blocked);
	}

	private static float getDisableBlockingSeconds(LivingEntity attacker) {
		var weapon = attacker.getItemInMainHand().get(DataComponents.WEAPON);
		if (weapon != null) return weapon.disableBlockingForSeconds();

		Tool tool = Tool.fromMaterial(attacker.getItemInMainHand().material());
		return tool != null && tool.isAxe() ? 5.0f : 0.0f;
	}

	private record BlockingItem(PlayerHand hand, ItemStack stack) {}
}
