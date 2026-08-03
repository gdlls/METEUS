package io.github.togar2.pvp.feature.cooldown;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.event.EventListener;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerChangeHeldSlotEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.tag.Tag;
import net.minestom.server.utils.MathUtils;

/**
 * Vanilla implementation of {@link AttackCooldownFeature}
 */
public class VanillaAttackCooldownFeature implements AttackCooldownFeature, RegistrableFeature {
	public static final int ATTACK_INDICATOR_TOLERANCE_TICKS = 5;
	public static final Tag<Long> LAST_ATTACKED_TICKS = Tag.Long("lastAttackedTicks");

	public static boolean cannotAttackWithMinimumCharge(float minimumCharge, long ticksSinceLastAttack,
	                                                    double attackSpeed, int toleranceTicks) {
		if (minimumCharge <= 0.0f || attackSpeed <= 0.0) return false;
		double fullCooldownTicks = 20.0 / attackSpeed;
		double charge = (ticksSinceLastAttack + toleranceTicks) / fullCooldownTicks;
		return charge < minimumCharge;
	}
	public static final DefinedFeature<VanillaAttackCooldownFeature> DEFINED = new DefinedFeature<>(
			FeatureType.ATTACK_COOLDOWN, VanillaAttackCooldownFeature::new,
			(player, firstInit) -> player.setTag(LAST_ATTACKED_TICKS, player.getAliveTicks())
	);
	
	public VanillaAttackCooldownFeature(FeatureConfiguration configuration) {
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(EventListener.builder(PlayerChangeHeldSlotEvent.class).handler(event -> {
			// Player.tick resets both attack/item-swap strength only when the
			// item type changes. Durability, enchantments and other components
			// on the same item type do not reset the vanilla attack ticker.
			if (event.getPlayer().getItemInMainHand().material()
					!= event.getPlayer().getInventory().getItemStack(event.getNewSlot()).material()) {
				// resetCooldownProgress(event.getPlayer()); // Removed for '격파 스왑' (Attribute Swapping)
			}
		}).build());
	}
	
	@Override
	public void resetCooldownProgress(Player player) {
		player.setTag(LAST_ATTACKED_TICKS, player.getAliveTicks());
	}
	
	@Override
	public double getAttackCooldownProgress(Player player) {
		Long lastAttacked = player.getTag(LAST_ATTACKED_TICKS);
		if (lastAttacked == null) return 1.0;
		
		long timeSinceLastAttacked = player.getAliveTicks() - lastAttacked;
		return calculateAttackCooldownProgress(timeSinceLastAttacked, player.getAttributeValue(Attribute.ATTACK_SPEED));
	}
	
	protected double getAttackCooldownProgressPerTick(Player player) {
		return (1 / player.getAttributeValue(Attribute.ATTACK_SPEED)) * 20;
	}
	
	static double calculateAttackCooldownProgress(long timeSinceLastAttacked, double attackSpeed) {
		double fullCooldownTicks = (1 / attackSpeed) * 20;
		return MathUtils.clamp((timeSinceLastAttacked + 0.5) / fullCooldownTicks, 0, 1);
	}
}
