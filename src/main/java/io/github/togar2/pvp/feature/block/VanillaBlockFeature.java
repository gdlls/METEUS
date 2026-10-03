package io.github.togar2.pvp.feature.block;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.events.DamageBlockEvent;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.cooldown.ItemCooldownFeature;
import io.github.togar2.pvp.feature.item.ItemDamageFeature;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Point;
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
import io.github.togar2.pvp.feature.RegistrableFeature;

/**
 * Vanilla implementation of {@link BlockFeature}
 */
public class VanillaBlockFeature implements BlockFeature, RegistrableFeature {
	public static int getBlockDelayTicks(float seconds) {
		return Math.round(seconds * 20.0F);
	}
	public static float getBlocksAttacksSoundPitch(java.util.Random r) {
		return 0.8f + r.nextFloat() * 0.4f;
	}
	public static net.minestom.server.sound.SoundEvent getBlockingItemBreakSound(net.minestom.server.item.ItemStack i) {
		net.minestom.server.sound.SoundEvent breakSound = i.get(net.minestom.server.component.DataComponents.BREAK_SOUND);
		return breakSound != null ? breakSound : net.minestom.server.sound.SoundEvent.ENTITY_ITEM_BREAK;
	}
	public static float getDamageReductionContribution(float amount, float add, float mult) {
		return Math.max(0.0f, amount * mult + add);
	}
	public static final float AXE_SHIELD_DISABLE_SECONDS = 5.0f;
	public static int getDisableBlockingTicks(float disableBlockingSeconds, float modifier) {
		return Math.round(disableBlockingSeconds * 20.0F * modifier);
	}
	public static float getDisableBlockingSeconds(net.minestom.server.item.ItemStack stack) {
		return Tool.isAxe(stack.material()) ? AXE_SHIELD_DISABLE_SECONDS : 0.0f;
	}
	public static float getResultingDamageAfterBlock(float amount, float... reductions) {
		float totalReduction = 0;
		for (float red : reductions) totalReduction += red;
		return Math.max(0.0f, Math.min(amount, amount - totalReduction));
	}
	public static boolean isReductionWithinBlockingAngle(double angle, float maxAngle) {
		return Math.toDegrees(angle) <= maxAngle;
	}
	public static int getBlockingItemDamage(float amount, float threshold, float mult, float add) {
		if (amount < threshold) return 0;
		return (int) (amount * mult + add);
	}
	public static net.minestom.server.coordinate.Pos getBlockingSourcePosition(net.minestom.server.entity.damage.Damage damage) {
		return damage.getSourcePosition() != null ? net.minestom.server.coordinate.Pos.fromPoint(damage.getSourcePosition()) : (damage.getSource() != null ? damage.getSource().getPosition() : null);
	}
	public static boolean shouldDamageBlockingItem(net.minestom.server.entity.LivingEntity entity, net.minestom.server.item.component.BlocksAttacks attacks, float damage) {
		if (!(entity instanceof Player)) return false;
		return damage >= attacks.itemDamage().threshold();
	}
	public static boolean isWithinBlockingAngle(net.minestom.server.entity.LivingEntity entity, net.minestom.server.coordinate.Pos pos, net.minestom.server.item.component.BlocksAttacks attacks) {
		net.minestom.server.coordinate.Vec viewVector = entity.getPosition().direction().withY(0);
		if (viewVector.lengthSquared() < 1e-5) return false;
		viewVector = viewVector.normalize();

		net.minestom.server.coordinate.Vec damageVector = pos.sub(entity.getPosition()).asVec().withY(0);
		if (damageVector.lengthSquared() < 1e-5) return false;
		damageVector = damageVector.normalize();

		double angle = Math.toDegrees(Math.acos(Math.max(-1.0, Math.min(1.0, viewVector.dot(damageVector)))));
		for (net.minestom.server.item.component.BlocksAttacks.DamageReduction reduction : attacks.damageReductions()) {
			if (angle <= reduction.horizontalBlockingAngle()) return true;
		}
		return false;
	}
	public void init(net.minestom.server.event.EventNode<net.minestom.server.event.trait.EntityInstanceEvent> node) {}
	public static final DefinedFeature<VanillaBlockFeature> DEFINED = new DefinedFeature<>(
			FeatureType.BLOCK, VanillaBlockFeature::new,
			FeatureType.ITEM_DAMAGE, FeatureType.ITEM_COOLDOWN
	);
	
	private final FeatureConfiguration configuration;
	
	private ItemDamageFeature itemDamageFeature;
	private ItemCooldownFeature itemCooldownFeature;
	
	public VanillaBlockFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.itemDamageFeature = configuration.get(FeatureType.ITEM_DAMAGE);
		this.itemCooldownFeature = configuration.get(FeatureType.ITEM_COOLDOWN);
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
		BlockingItem blockingItem = getBlockingItem(entity);
		if (blockingItem == null) return false;
		BlocksAttacks blocksAttacks = blockingItem.stack().get(DataComponents.BLOCKS_ATTACKS);
		if (blocksAttacks == null) return false;
		var bypassedBy = blocksAttacks.bypassedBy() == null ? null : MinecraftServer.process().damageType().getTag(blocksAttacks.bypassedBy());
		
		// If damage doesn't bypass the blocking item, no piercing, and the blocking delay has elapsed.
		if ((bypassedBy == null || !bypassedBy.contains(damage.getType())) && !isPiercing(damage)) {
			if (entity instanceof Player player) {
				long requiredTicks = Math.round(blocksAttacks.blockDelaySeconds() * 20.0f);
				if (player.getCurrentItemUseTime() < requiredTicks) {
					return false;
				}
			}
			
			Pos sourcePosition = getBlockingSourcePosition(damage);
			double angle = sourcePosition == null ? Math.PI
					: getBlockingAngleRadians(entity, sourcePosition);
			return getBlockedDamage(damage.getAmount(), damage, blocksAttacks, angle) < damage.getAmount();
		}
		
		return false;
	}
	
	@Override
	public boolean applyBlock(LivingEntity entity, Damage damage) {
		float amount = damage.getAmount();
		BlockingItem blockingItem = getBlockingItem(entity);
		BlocksAttacks blocksAttacks = blockingItem == null ? null : blockingItem.stack().get(DataComponents.BLOCKS_ATTACKS);
		Pos sourcePosition = getBlockingSourcePosition(damage);
		double angle = sourcePosition == null ? Math.PI
				: getBlockingAngleRadians(entity, sourcePosition);
		float resultingDamage = getBlockedDamage(amount, damage, blocksAttacks, angle);
		
		DamageBlockEvent damageBlockEvent = new DamageBlockEvent(entity, amount, resultingDamage, true);
		EventDispatcher.call(damageBlockEvent);
		if (damageBlockEvent.isCancelled()) return false;
		damage.setAmount(damageBlockEvent.getResultingDamage());
		
		float blockedDamage = Math.max(0.0f, amount - damageBlockEvent.getResultingDamage());
		if (blockingItem != null && blocksAttacks != null && blockedDamage >= blocksAttacks.itemDamage().threshold()) {
			int shieldDamage = Math.max(0, (int) Math.floor(
					blocksAttacks.itemDamage().base() + blockedDamage * blocksAttacks.itemDamage().factor()));
			PlayerHand hand = blockingItem.hand();
			itemDamageFeature.damageEquipment(
					entity,
					hand == PlayerHand.MAIN ?
							EquipmentSlot.MAIN_HAND : EquipmentSlot.OFF_HAND,
					shieldDamage
			);
			if (entity.getItemInHand(hand).isAir())
				((LivingEntityMeta) entity.getEntityMeta()).setHandActive(false);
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
		
		PlayerHand hand = player.getPlayerMeta().getActiveHand();
		player.refreshActiveHand(false, hand == PlayerHand.OFF, false);
	}

	private static BlockingItem getBlockingItem(LivingEntity entity) {
		if (!(entity.getEntityMeta() instanceof LivingEntityMeta meta) || !meta.isHandActive()) return null;
		PlayerHand hand = meta.getActiveHand();
		ItemStack stack = entity.getItemInHand(hand);
		return stack.get(DataComponents.BLOCKS_ATTACKS) == null ? null : new BlockingItem(hand, stack);
	}

	/** LivingEntity.applyItemBlocking: view vector uses head yaw only (pitch 0). */
	public static double getBlockingAngleRadians(LivingEntity entity, Point sourcePos) {
		Pos entityPos = entity.getPosition();
		Vec sourceDirection = Vec.fromPoint(sourcePos).sub(entityPos.asVec()).withY(0);
		if (sourceDirection.lengthSquared() <= 1.0E-7) return Math.PI / 2;
		Vec lookDirection = entityPos.withPitch(0).direction();
		double dot = Math.clamp(sourceDirection.normalize().dot(lookDirection), -1.0, 1.0);
		return Math.acos(dot);
	}

	public static float getBlockedDamage(float amount, Damage damage, BlocksAttacks blocksAttacks, double angle) {
		if (blocksAttacks == null) return amount;

		float blocked = 0.0f;
		for (BlocksAttacks.DamageReduction reduction : blocksAttacks.damageReductions()) {
			if (angle > Math.toRadians(reduction.horizontalBlockingAngle())) continue;
			if (reduction.type() != null && !reduction.type().contains(damage.getType())) continue;
			blocked += Math.clamp(reduction.base() + amount * reduction.factor(), 0.0f, amount);
		}
		return Math.max(0.0f, amount - Math.min(blocked, amount));
	}

	private static volatile boolean axeShieldDisableEnabled = true;

	public static boolean isAxeShieldDisableEnabled() {
		return axeShieldDisableEnabled;
	}

	public static void setAxeShieldDisableEnabled(boolean enabled) {
		axeShieldDisableEnabled = enabled;
	}

	private static float getDisableBlockingSeconds(LivingEntity attacker) {
		if (!axeShieldDisableEnabled) return 0.0f;
		var weapon = attacker.getItemInMainHand().get(DataComponents.WEAPON);
		if (weapon != null) return weapon.disableBlockingForSeconds();

		return Tool.isAxe(attacker.getItemInMainHand().material()) ? 5.0f : 0.0f;
	}

	private record BlockingItem(PlayerHand hand, ItemStack stack) {}
}
