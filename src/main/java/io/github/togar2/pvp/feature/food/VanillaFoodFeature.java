package io.github.togar2.pvp.feature.food;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.cooldown.ItemCooldownFeature;
import io.github.togar2.pvp.utils.PotionFlags;
import io.github.togar2.pvp.utils.ViewUtil;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerHand;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.PlayerFinishItemUseEvent;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.Consumable;
import net.minestom.server.item.component.ConsumeEffect;
import net.minestom.server.item.component.ConsumeEffect.*;
import net.minestom.server.item.component.Food;
import net.minestom.server.potion.CustomPotionEffect;
import net.minestom.server.potion.Potion;
import net.minestom.server.sound.SoundEvent;
import org.jetbrains.annotations.Nullable;

import java.util.List;
import java.util.Objects;
import java.util.Random;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla implementation of {@link FoodFeature}
 * <p>
 * This also includes eating of food items.
 */
public class VanillaFoodFeature implements FoodFeature, RegistrableFeature {
	public static boolean shouldHandleConsumableItem(net.minestom.server.item.ItemStack s) {
		if (s.material() == net.minestom.server.item.Material.POTION || s.material() == net.minestom.server.item.Material.SPLASH_POTION || s.material() == net.minestom.server.item.Material.LINGERING_POTION || s.material() == net.minestom.server.item.Material.OMINOUS_BOTTLE) return false;
		return s.has(net.minestom.server.component.DataComponents.CONSUMABLE) || s.material() == net.minestom.server.item.Material.MILK_BUCKET;
	}
	public static float getSaturationRestored(int nutrition, float modifier) {
		return (float) nutrition * modifier * 2.0f;
	}
	public static double clampRandomTeleportY(double d, net.minestom.server.instance.InstanceContainer i) {
		net.minestom.server.world.DimensionType dimensionType = net.minestom.server.MinecraftServer.getDimensionTypeRegistry().get(i.getDimensionType());
		return net.minestom.server.utils.MathUtils.clamp(d, dimensionType.minY(), dimensionType.minY() + dimensionType.logicalHeight() - 1);
	}
	public static net.minestom.server.coordinate.Pos descendToRandomTeleportGround(net.minestom.server.instance.InstanceContainer i, net.minestom.server.coordinate.Pos p) {
		int lowestY = p.blockY();
		net.minestom.server.world.DimensionType dimensionType = net.minestom.server.MinecraftServer.getDimensionTypeRegistry().get(i.getDimensionType());
		while (lowestY > dimensionType.minY()) {
			net.minestom.server.instance.block.Block block = i.getBlock(p.blockX(), lowestY - 1, p.blockZ());
			if (!block.isAir() && !block.isLiquid()) {
				net.minestom.server.instance.block.Block above = i.getBlock(p.blockX(), lowestY, p.blockZ());
				net.minestom.server.instance.block.Block above2 = i.getBlock(p.blockX(), lowestY + 1, p.blockZ());
				if (above.isAir() && above2.isAir()) {
					return p.withY(lowestY + (p.y() - Math.floor(p.y())));
				} else {
					lowestY--;
				}
			} else {
				lowestY--;
			}
		}
		return null;
	}
	public static boolean canTeleportRandomlyTo(net.minestom.server.entity.Player p, net.minestom.server.coordinate.Pos pos) {
		net.minestom.server.instance.Instance instance = p.getInstance();
		if (instance == null) return false;
		net.minestom.server.instance.block.Block block = instance.getBlock(pos.blockX(), pos.blockY() - 1, pos.blockZ());
		if (block.isAir() || block.isLiquid()) return false;
		net.minestom.server.instance.block.Block above = instance.getBlock(pos);
		net.minestom.server.instance.block.Block above2 = instance.getBlock(pos.add(0, 1, 0));
		return above.isAir() && above2.isAir();
	}
	public static float getEatingSoundVolume(java.util.Random r) {
		return r.nextBoolean() ? 0.5f : 1.0f;
	}
	public static float getEatingSoundPitch(java.util.Random r) {
		return (r.nextFloat() - r.nextFloat()) * 0.2f + 1.0f;
	}
	public static final DefinedFeature<VanillaFoodFeature> DEFINED = new DefinedFeature<>(
			FeatureType.FOOD, VanillaFoodFeature::new,
			FeatureType.ITEM_COOLDOWN
	);
	
	private final FeatureConfiguration configuration;
	
	private ItemCooldownFeature itemCooldownFeature;
	
	public VanillaFoodFeature(FeatureConfiguration configuration) {
		this.configuration = configuration;
	}
	
	@Override
	public void initDependencies() {
		this.itemCooldownFeature = configuration.get(FeatureType.ITEM_COOLDOWN);
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerUseItemEvent.class, event -> {
			if (!shouldHandleConsumableItem(event.getItemStack())) return;
			@Nullable Food foodComponent = event.getItemStack().get(DataComponents.FOOD);
			@Nullable Consumable consumableComponent = event.getItemStack().get(DataComponents.CONSUMABLE);
			
			// If the players hunger is full and the food is not always edible, cancel
			// For some reason vanilla doesn't say honey is always edible but just overrides the method to always consume it
			boolean alwaysEat = foodComponent == null || foodComponent.canAlwaysEat() || event.getItemStack().material() == Material.HONEY_BOTTLE;
			if (event.getPlayer().getGameMode() != GameMode.CREATIVE
					&& !alwaysEat && event.getPlayer().getFood() == 20) {
				event.setCancelled(true);
				return;
			}
			
			if (consumableComponent != null) event.setItemUseTime(consumableComponent.consumeTicks());
		});
		
		node.addListener(PlayerFinishItemUseEvent.class, event -> {
			if (!shouldHandleConsumableItem(event.getItemStack())) return;
			
			onFinishEating(event.getPlayer(), event.getItemStack(), event.getHand());
		});
		
		node.addListener(PlayerTickEvent.class, event -> {
			Player player = event.getPlayer();
			if (player.isSilent() || !player.isEating()) return;
			
			tickEatingSounds(player);
		});
	}
	
	protected void onFinishEating(Player player, ItemStack stack, PlayerHand hand) {
		this.eat(player, stack);
		
		Food food = stack.get(DataComponents.FOOD);
		Consumable consumable = stack.get(DataComponents.CONSUMABLE);
		if (consumable == null) return;
		ThreadLocalRandom random = ThreadLocalRandom.current();
		
		triggerEatingSound(player, consumable);
		
		if (food != null) {
			ViewUtil.viewersAndSelf(player).playSound(Sound.sound(
					SoundEvent.ENTITY_PLAYER_BURP, Sound.Source.PLAYER,
					0.5f, random.nextFloat() * 0.1f + 0.9f
			), player);
		}
		
		List<ConsumeEffect> effectList = consumable.effects();
		
		for (ConsumeEffect effect : effectList) {
			applyConsumeEffect(player, effect, random);
		}
		
		if (player.getGameMode() != GameMode.CREATIVE) {
			ItemStack remainder = stack.get(DataComponents.USE_REMAINDER);
			
			if (remainder != null && !remainder.isAir()) {
				if (stack.amount() == 1) {
					player.setItemInHand(hand, remainder);
				} else {
					player.setItemInHand(hand, stack.withAmount(stack.amount() - 1));
					player.getInventory().addItemStack(remainder);
				}
			} else {
				player.setItemInHand(hand, stack.withAmount(stack.amount() - 1));
			}
		}
	}
	
	@Override
	public void addFood(Player player, int food, float saturation) {
		player.setFood(Math.min(food + player.getFood(), 20));
		player.setFoodSaturation(Math.min(player.getFoodSaturation() + saturation, player.getFood()));
	}
	
	@Override
	public void eat(Player player, int food, float saturationModifier) {
		addFood(player, food, (float) food * saturationModifier * 2.0f);
	}
	
	@Override
	public void eat(Player player, ItemStack stack) {
		Food foodComponent = stack.get(DataComponents.FOOD);
		if (foodComponent == null) return;
		addFood(player, foodComponent.nutrition(), foodComponent.saturationModifier());
	}
	
	@Override
	public void applySaturationEffect(Player player, int amplifier) {
		eat(player, amplifier + 1, 1.0f);
	}
	
	protected void tickEatingSounds(Player player) {
		ItemStack stack = player.getItemInHand(Objects.requireNonNull(player.getItemUseHand()));
		
		Consumable component = stack.get(DataComponents.CONSUMABLE);
		if (component == null) return;
		
		long useTime = component.consumeTicks();
		long usedTicks = player.getCurrentItemUseTime();
		long remainingUseTicks = useTime - usedTicks;
		
		boolean canTrigger = component.consumeTicks() < 32 || remainingUseTicks <= useTime - 7;
		boolean shouldTrigger = canTrigger && remainingUseTicks % 4 == 0;
		if (!shouldTrigger) return;
		
		triggerEatingSound(player, component);
	}
	
	protected void triggerEatingSound(Player player, Consumable consumable) {
		ThreadLocalRandom random = ThreadLocalRandom.current();
		player.getViewersAsAudience().playSound(Sound.sound(
				consumable.sound(), Sound.Source.PLAYER,
				getEatingSoundVolume(random),
				getEatingSoundPitch(random)
		), player);
	}
	
	public static void applyConsumeEffect(Entity entity, ConsumeEffect effect, Random random) {
		switch (effect) {
			case ApplyEffects(List<CustomPotionEffect> effects, float probability) -> {
				if (random.nextFloat() >= probability) return;
				for (CustomPotionEffect potionEffect : effects) {
					entity.addEffect(new Potion(
							potionEffect.id(), (byte)potionEffect.amplifier(),
							potionEffect.duration(),
							PotionFlags.create(
									potionEffect.isAmbient(),
									potionEffect.showParticles(),
									potionEffect.showIcon()
							)
					));
				}
			}
			case ClearAllEffects ignored -> entity.clearEffects();
			// This server's reachable consumables only use ApplyEffects and
			// ClearAllEffects (golden apples and totems).
			default -> {
			}
		}
	}
}
