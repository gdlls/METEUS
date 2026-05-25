package org.qoneq.minestom.listener;

import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.event.player.PlayerUseItemEvent;
import io.github.togar2.pvp.events.PlayerExhaustEvent;
import org.qoneq.minestom.game.AbstractGameMode;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.util.FoodPolicy;

public final class FoodPolicyListener {
    private FoodPolicyListener() {
    }

    public static void register(EventNode<Event> node, GameManager gameManager,
                                DuelManager duelManager, PartyBattleManager partyBattleManager) {
        node.addListener(PlayerTickEvent.class, event -> apply(event.getPlayer(), gameManager, duelManager, partyBattleManager));

        node.addListener(PlayerExhaustEvent.class, event -> {
            if (shouldLockFood(event.getPlayer(), gameManager, duelManager, partyBattleManager)) {
                event.setCancelled(true);
                FoodPolicy.clearExhaustion(event.getPlayer());
            }
        });

        node.addListener(PlayerUseItemEvent.class, event -> {
            Player player = event.getPlayer();
            if (shouldLockFood(player, gameManager, duelManager, partyBattleManager)
                    && event.getItemStack().has(DataComponents.FOOD)) {
                event.setCancelled(true);
            }
        });
    }

    private static void apply(Player player, GameManager gameManager,
                              DuelManager duelManager, PartyBattleManager partyBattleManager) {
        if (!shouldLockFood(player, gameManager, duelManager, partyBattleManager)) {
            return;
        }

        FoodPolicy.lock(player);
    }

    private static boolean shouldLockFood(Player player, GameManager gameManager,
                                          DuelManager duelManager, PartyBattleManager partyBattleManager) {
        PVPKit kit = currentKit(player, gameManager, duelManager, partyBattleManager);
        return FoodPolicy.shouldLock(kit);
    }

    private static PVPKit currentKit(Player player, GameManager gameManager,
                                     DuelManager duelManager, PartyBattleManager partyBattleManager) {
        var arena = duelManager.getPlayerArena(player);
        if (arena != null) {
            return arena.getKit();
        }

        var battle = partyBattleManager.getPlayerBattle(player);
        if (battle != null) {
            return battle.getKit();
        }

        AbstractGameMode mode = gameManager.getPlayerGame(player);
        if (mode instanceof FFAMode ffa) {
            return ffa.getKit(player);
        }

        return null;
    }
}
