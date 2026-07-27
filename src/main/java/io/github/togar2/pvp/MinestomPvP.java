package io.github.togar2.pvp;

import io.github.togar2.pvp.enchantment.CombatEnchantments;
import io.github.togar2.pvp.feature.CombatFeatures;
import io.github.togar2.pvp.feature.config.CombatFeatureRegistry;
import io.github.togar2.pvp.player.CombatPlayer;
import io.github.togar2.pvp.player.CombatPlayerImpl;
import io.github.togar2.pvp.potion.effect.CombatPotionEffects;
import io.github.togar2.pvp.potion.item.CombatPotionTypes;
import io.github.togar2.pvp.utils.AccurateLatencyListener;
import net.minestom.server.MinecraftServer;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerPacketOutEvent;
import net.minestom.server.event.trait.EntityInstanceEvent;
import net.minestom.server.network.packet.client.common.ClientKeepAlivePacket;

/**
 * The main class of MinestomPvP, which contains the {@link MinestomPvP#init()} method.
 */
public class MinestomPvP {
	/**
	 * Equivalent to creating a new event node from {@link CombatFeatures#modernVanilla()}
	 *
	 * @return the event node with all modern vanilla feature listeners attached
	 */
	public static EventNode<EntityInstanceEvent> events() {
		return CombatFeatures.modernVanilla().createNode();
	}
	
	/**
	 * Initializes the PvP library. This has a few side effects, for more details see {@link #init(boolean, boolean)}.
	 */
	public static void init() {
		init(true, true);
	}
	
	/**
	 * Initializes the PvP library.
	 * This method will always initialize the registries and register some global event handlers.
	 * Depending on the value of the parameters, it might also register:<br>
	 * - a custom player implementation<br>
	 * - a custom packet listener for {@link ClientKeepAlivePacket}<br>
	 *
	 * @param player When set to true, the custom player implementation will be registered
	 * @param keepAlive When set to true, the custom packet listener will be registered
	 */
	public static void init(boolean player, boolean keepAlive) {
		CombatEnchantments.registerAll();
		CombatPotionEffects.registerAll();
		CombatPotionTypes.registerAll();
		
		CombatFeatureRegistry.init();
		
		CombatPlayer.init(MinecraftServer.getGlobalEventHandler());
		
		if (player) {
			MinecraftServer.getConnectionManager().setPlayerProvider(CombatPlayerImpl::new);
		}
		
		if (keepAlive) {
			MinecraftServer.getPacketListenerManager().setPlayListener(ClientKeepAlivePacket.class, AccurateLatencyListener::listener);
			MinecraftServer.getGlobalEventHandler().addListener(PlayerPacketOutEvent.class, AccurateLatencyListener::onSend);
		}
	}
}
