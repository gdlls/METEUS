package io.github.togar2.pvp.feature.projectile;

import io.github.togar2.pvp.entity.projectile.AbstractArrow;
import io.github.togar2.pvp.entity.projectile.Arrow;
import io.github.togar2.pvp.entity.projectile.SpectralArrow;
import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.effect.EffectFeature;
import io.github.togar2.pvp.feature.item.ItemDamageFeature;
import io.github.togar2.pvp.utils.ViewUtil;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.*;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.PlayerBeginItemUseEvent;
import net.minestom.server.event.item.PlayerCancelItemUseEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemAnimation;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.EnchantmentList;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.sound.SoundEvent;
import org.jetbrains.annotations.Nullable;

import java.util.Objects;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link BowFeature}
 */
public class VanillaBowFeature implements BowFeature, RegistrableFeature {
	public static final DefinedFeature<VanillaBowFeature> DEFINED = new DefinedFeature<>(
			FeatureType.BOW, VanillaBowFeature::new,
			FeatureType.ITEM_DAMAGE, FeatureType.EFFECT, FeatureType.PROJECTILE_ITEM
	);
	
	private final FeatureConfiguration configuration;
	
	private ItemDamageFeature itemDamageFeature;
	private EffectFeature effectFeature;
	private ProjectileItemFeature projectileItemFeature;
	
	public VanillaBowFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.itemDamageFeature = configuration.get(FeatureType.ITEM_DAMAGE);
		this.effectFeature = configuration.get(FeatureType.EFFECT);
		this.projectileItemFeature = configuration.get(FeatureType.PROJECTILE_ITEM);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerBeginItemUseEvent.class, event -> {
			if (event.getAnimation() == ItemAnimation.BOW) {
				if (event.getPlayer().getGameMode() != GameMode.CREATIVE
						&& projectileItemFeature.getBowProjectile(event.getPlayer()) == null) {
					event.setCancelled(true);
				}
			}
		});
		
		node.addListener(PlayerCancelItemUseEvent.class, event -> {
			Player player = event.getPlayer();
			ItemStack stack = event.getItemStack();
			if (stack.material() != Material.BOW) return;
			
			EnchantmentList enchantmentList = stack.get(DataComponents.ENCHANTMENTS);
			assert enchantmentList != null;
			
			boolean creative = player.getGameMode() == GameMode.CREATIVE;
			
			// 31-2 fix: vanilla 1.21.11 INFINITY — bow with Infinity doesn't consume
			// regular arrows (spectral/ tipped arrows still consumed).
			int infinityLevel = enchantmentList.level(Enchantment.INFINITY);
			
			ItemStack projectileItem;
			int projectileSlot;
			
			ProjectileItemFeature.ProjectileItem projectile = projectileItemFeature.getBowProjectile(player);
			if (!creative && projectile == null) return;
			if (projectile == null) {
				projectileItem = Arrow.DEFAULT_ARROW;
				projectileSlot = -1;
			} else {
				projectileItem = projectile.stack();
				projectileSlot = projectile.slot();
			}
			
			long useTicks = event.getUseDuration();
			double power = getBowPower(useTicks);
			if (power < 0.1) return;
			
			// Arrow creation
			AbstractArrow arrow = createArrow(projectileItem.withAmount(1), player);
			
			if (power >= 1) arrow.setCritical(true);
			
			int powerEnchantment = enchantmentList.level(Enchantment.POWER);
			if (powerEnchantment > 0)
				arrow.setBaseDamage(arrow.getBaseDamage() + (double) powerEnchantment * 0.5 + 0.5);
			
			int punchEnchantment = enchantmentList.level(Enchantment.PUNCH);
			if (punchEnchantment > 0) arrow.setKnockback(punchEnchantment);

			// 31-2 fix: vanilla 1.21.11 FLAME — bow with Flame ignites the arrow.
			// Arrow takes 100 ticks of fire (5 sec) which is then applied to the hit
			// target via the AbstractArrow.onHurt fire application path.
			if (enchantmentList.level(Enchantment.FLAME) > 0) {
				arrow.setFireTicksLeft(100);
			}
			
			itemDamageFeature.damageEquipment(player, event.getHand() == PlayerHand.MAIN ?
					EquipmentSlot.MAIN_HAND : EquipmentSlot.OFF_HAND, 1);
			
			if (creative) {
				arrow.setPickupMode(AbstractArrow.PickupMode.CREATIVE_ONLY);
			}
			
			// Arrow shooting
			Pos position = player.getPosition().add(0D, player.getEyeHeight() - 0.1, 0D);
			arrow.shootFromRotation(position.pitch(), position.yaw(), 0 , power * 3, 1.0);
			arrow.setInstance(Objects.requireNonNull(player.getInstance()), position.withView(arrow.getPosition()));
			
			ThreadLocalRandom random = ThreadLocalRandom.current();
			ViewUtil.viewersAndSelf(player).playSound(Sound.sound(
					SoundEvent.ENTITY_ARROW_SHOOT, Sound.Source.PLAYER,
					1.0f, 1.0f / (random.nextFloat() * 0.4f + 1.2f) + (float) power * 0.5f
			), player);
			
			if (!creative && projectileSlot >= 0) {
				// 31-2 fix: vanilla 1.21.11 INFINITY — only regular arrows (Material.ARROW)
				// are preserved. Spectral / tipped arrows still consume even with
				// Infinity. We approximate "regular arrow" by checking the projectile
				// material against the ARROW material; the projectile item is the
				// default arrow for inventory slot -1, and any non-arrow item the
				// player explicitly slots (spectral, tipped) keeps its vanilla
				// consume-on-fire behavior.
				boolean infinitySkipConsume = infinityLevel > 0
						&& projectileItem.material() == Material.ARROW;
				if (infinitySkipConsume) {
					// Vanilla ProjectileWeaponItem.useAmmo with ammoToUse == 0 gives the
					// arrow the INTANGIBLE_PROJECTILE component, which makes
					// AbstractArrow.setOwner leave the pickup mode at CREATIVE_ONLY —
					// survival players cannot pick up Infinity arrows.
					arrow.setPickupMode(AbstractArrow.PickupMode.CREATIVE_ONLY);
				} else {
					player.getInventory().setItemStack(projectileSlot,
							projectileItem.withAmount(projectileItem.amount() - 1));
				}
			}
		});
	}
	
	protected double getBowPower(long ticks) {
		return io.github.togar2.pvp.utils.VanillaProjectileMath.bowPower(ticks);
	}
	
	protected AbstractArrow createArrow(ItemStack stack, @Nullable Entity shooter) {
		if (stack.material() == Material.SPECTRAL_ARROW) {
			SpectralArrow arrow = new SpectralArrow(shooter, effectFeature);
			arrow.setItemStack(stack);
			return arrow;
		}
		Arrow arrow = new Arrow(shooter, effectFeature);
		arrow.setItemStack(stack);
		return arrow;
	}
}
