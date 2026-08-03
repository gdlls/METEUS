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
        // Removed redundant PlayerTickEvent - Food locking is handled entirely by PlayerExhaustEvent and PlayerRegenerateEvent

        node.addListener(PlayerExhaustEvent.class, event -> {
            if (shouldLockFood(event.getPlayer(), gameManager, duelManager, partyBattleManager)) {
                event.setCancelled(true);
                FoodPolicy.clearExhaustion(event.getPlayer());
            }
        });

        node.addListener(io.github.togar2.pvp.events.PlayerRegenerateEvent.class, event -> {
            if (shouldLockFood(event.getPlayer(), gameManager, duelManager, partyBattleManager)) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerUseItemEvent.class, event -> {
            Player player = event.getPlayer();
            PVPKit kit = currentKit(player, gameManager, duelManager, partyBattleManager);
            if (kit == null) return;  // 로비/메뉴 등에서는 라이브러리가 자체 차단

            // 29-1: no-food kit에서 음식 차단
            if (shouldLockFood(player, gameManager, duelManager, partyBattleManager)
                    && event.getItemStack().has(DataComponents.FOOD)) {
                event.setCancelled(true);
                return;
            }
            // 29-1: no-potion kit에서 splash potion 차단. SWORD/AXE는 순수 검/도끼 kit.
            if (!kit.hasPotion()
                    && (event.getItemStack().material() == net.minestom.server.item.Material.SPLASH_POTION
                    || event.getItemStack().material() == net.minestom.server.item.Material.LINGERING_POTION)) {
                event.setCancelled(true);
            }
        });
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
