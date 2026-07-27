package io.github.togar2.pvp.potion.effect;

import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.kyori.adventure.key.Key;
import net.minestom.server.potion.PotionEffect;

public class AbsorptionPotionEffect extends CombatPotionEffect {
	public AbsorptionPotionEffect() {
		super(PotionEffect.ABSORPTION);
		addAttributeModifier(Attribute.MAX_ABSORPTION,
				Key.key("minecraft:effect.absorption"), 4.0,
				AttributeOperation.ADD_VALUE);
	}
	
	@Override
	public void onStarted(LivingEntity entity, int amplifier) {
		if (entity instanceof Player player) {
			player.setAdditionalHearts(Math.max(
					player.getAdditionalHearts(),
					(float) entity.getAttributeValue(Attribute.MAX_ABSORPTION)));
		}
	}
	
	@Override
	public void onRemoved(LivingEntity entity, int amplifier) {
		super.onRemoved(entity, amplifier);
	}

	@Override
	public void onAttributesChanged(LivingEntity entity) {
		if (entity instanceof Player player) {
			player.setAdditionalHearts(Math.min(
					player.getAdditionalHearts(),
					(float) entity.getAttributeValue(Attribute.MAX_ABSORPTION)));
		}
	}
}
