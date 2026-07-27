package io.github.togar2.pvp.feature.cooldown;

import io.github.togar2.pvp.feature.FeatureType;
import io.github.togar2.pvp.feature.RegistrableFeature;
import io.github.togar2.pvp.feature.config.DefinedFeature;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.component.UseCooldown;
import net.minestom.server.network.packet.server.play.SetCooldownPacket;
import net.minestom.server.tag.Tag;

import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;

/**
 * Vanilla implementation of {@link ItemCooldownFeature}
 */
public class VanillaItemCooldownFeature implements ItemCooldownFeature, RegistrableFeature {
	public static final DefinedFeature<VanillaItemCooldownFeature> DEFINED = new DefinedFeature<>(
			FeatureType.ITEM_COOLDOWN, configuration -> new VanillaItemCooldownFeature(),
			VanillaItemCooldownFeature::initPlayer
	);
	
	public static final Tag<Map<String, Long>> COOLDOWN_END = Tag.Transient("cooldownEnd");

	private static Map<String, Long> cooldowns(Player player) {
		Map<String, Long> cooldowns = player.getTag(COOLDOWN_END);
		if (cooldowns == null) {
			cooldowns = new HashMap<>();
			player.setTag(COOLDOWN_END, cooldowns);
		}
		return cooldowns;
	}
	
	private static void initPlayer(Player player, boolean firstInit) {
		player.setTag(COOLDOWN_END, new HashMap<>());
	}
	
	@Override
	public int getPriority() {
		// Needs to stop every item usage event
		return -5;
	}
	
	@Override
	public void init(EventNode<EntityInstanceEvent> node) {
		node.addListener(PlayerTickEvent.class, event -> {
			Player player = event.getPlayer();
			Map<String, Long> cooldown = cooldowns(player);
			if (cooldown.isEmpty()) return;
			long tick = player.getAliveTicks();
			
			Iterator<Map.Entry<String, Long>> iterator = cooldown.entrySet().iterator();
			
			while (iterator.hasNext()) {
				Map.Entry<String, Long> entry = iterator.next();
				if (entry.getValue() <= tick) {
					iterator.remove();
					sendCooldownPacket(player, entry.getKey(), 0);
				}
			}
		});
		
		node.addListener(PlayerUseItemEvent.class, event -> {
			if (hasCooldown(event.getPlayer(), event.getItemStack()))
				event.setCancelled(true);
		});
	}
	
	@Override
	public boolean hasCooldown(Player player, String cooldownGroup) {
		Map<String, Long> cooldown = cooldowns(player);
		return cooldown.containsKey(cooldownGroup) && cooldown.get(cooldownGroup) > player.getAliveTicks();
	}
	
	@Override
	public boolean hasCooldown(Player player, ItemStack itemStack) {
		return hasCooldown(player, getCooldownGroup(itemStack));
	}
	
	@Override
	public void setCooldown(Player player, String cooldownGroup, int ticks) {
		Map<String, Long> cooldown = cooldowns(player);
		if (ticks <= 0) {
			cooldown.remove(cooldownGroup);
		} else {
			cooldown.put(cooldownGroup, player.getAliveTicks() + ticks);
		}
		sendCooldownPacket(player, cooldownGroup, ticks);
	}
	
	@Override
	public void setCooldown(Player player, ItemStack itemStack, int ticks) {
		setCooldown(player, getCooldownGroup(itemStack), ticks);
	}
	
	@Override
	public void setCooldown(Player player, ItemStack itemStack) {
		UseCooldown useCooldown = itemStack.get(DataComponents.USE_COOLDOWN);
		int ticks = useCooldown != null ? (int) (useCooldown.seconds() * 20) : 0;
		setCooldown(player, itemStack, ticks);
	}
	
	protected String getCooldownGroup(ItemStack itemStack) {
		UseCooldown useCooldown = itemStack.get(DataComponents.USE_COOLDOWN);
		if (useCooldown != null && useCooldown.cooldownGroup() != null) {
			return useCooldown.cooldownGroup();
		}
		return itemStack.material().key().asString();
	}
	
	protected void sendCooldownPacket(Player player, String cooldownGroup, int ticks) {
		player.getPlayerConnection().sendPacket(new SetCooldownPacket(cooldownGroup, ticks));
	}
}
