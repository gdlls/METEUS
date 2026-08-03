package io.github.togar2.pvp.entity.projectile;

import io.github.togar2.pvp.feature.effect.EffectFeature;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.metadata.projectile.ArrowMeta;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.PotionContents;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.util.Objects;

public class Arrow extends AbstractArrow {
	public static final ItemStack DEFAULT_ARROW = ItemStack.of(Material.ARROW);
	
	private final EffectFeature effectFeature;
	
	private ItemStack itemStack = DEFAULT_ARROW;
	
	public Arrow(@Nullable Entity shooter, EffectFeature effectFeature) {
		this(shooter, EntityType.ARROW, effectFeature);
	}
	
	protected Arrow(@Nullable Entity shooter, EntityType entityType, EffectFeature effectFeature) {
		super(shooter, entityType);
		this.effectFeature = effectFeature;
	}
	
	@Override
	public void update(long time) {
		super.update(time);
		if (isStuck() && stuckTime >= 600
				&& !Objects.equals(itemStack.get(DataComponents.POTION_CONTENTS, PotionContents.EMPTY), PotionContents.EMPTY)) {
			triggerStatus((byte) 0);
			itemStack = DEFAULT_ARROW;
		}
	}
	
	@Override
	protected ItemStack getPickupItem() {
		return itemStack;
	}
	
	public void setItemStack(ItemStack itemStack) {
		this.itemStack = itemStack;
		updateColor();
	}
	
	@Override
	protected void onHurt(LivingEntity entity) {
		effectFeature.addArrowEffects(entity, this);
	}
	
	private void updateColor() {
		PotionContents potionContents = itemStack.get(DataComponents.POTION_CONTENTS);
		if (potionContents == null || potionContents.equals(PotionContents.EMPTY)) {
			setColor(-1);
			return;
		}
		
		setColor(effectFeature.getPotionColor(potionContents));
	}
	
	private void setColor(int color) {
		((ArrowMeta) getEntityMeta()).setColor(color);
	}
	
	public @NotNull PotionContents getPotion() {
		return itemStack.get(DataComponents.POTION_CONTENTS, PotionContents.EMPTY);
	}

	public float getPotionDurationScale() {
		return itemStack.get(DataComponents.POTION_DURATION_SCALE, 1.0F);
	}
}
