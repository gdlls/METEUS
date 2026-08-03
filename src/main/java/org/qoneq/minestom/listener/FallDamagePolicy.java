package org.qoneq.minestom.listener;

import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.registry.RegistryKey;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import net.minestom.server.entity.damage.DamageType;

/**
 * Fall-damage policy: by default, players are protected from vanilla fall
 * damage. Protection is lifted only while the player is in an actual fight —
 * a duel, a party battle, or a FFA round where they are actively tagged
 * (GameManager.isInCombat). Standing in the FFA waiting pool or merely
 * having joined the lobby does not count, so the typical "I dropped from
 * spawn and died" loop is impossible. VanillaFallFeature still updates the
 * fall-distance tag in the background, so critical hits and mace smash
 * bookkeeping keep working unchanged.
 */
public final class FallDamagePolicy {
    private final DuelManager duelManager;
    private final GameManager gameManager;
    private final PartyBattleManager partyBattleManager;

    public FallDamagePolicy(DuelManager duelManager,
                            GameManager gameManager,
                            PartyBattleManager partyBattleManager) {
        this.duelManager = duelManager;
        this.gameManager = gameManager;
        this.partyBattleManager = partyBattleManager;
    }

    public void register(EventNode<Event> node) {
        node.addListener(EntityDamageEvent.class, event -> {
            if (event.isCancelled()) return;
            if (!(event.getEntity() instanceof Player player)) return;

            // Only intercept vanilla fall damage. Ender pearl teleports also
            // use a "fall" source upstream (DamageTypeInfo.fall(true)) but
            // they fire as DamageType.ENDER_PEARL, so this stays untouched.
            RegistryKey<DamageType> type = event.getDamage().getType();
            if (type != DamageType.FALL) return;

            // Default = protected. Only unprotect inside an active fight.
            if (!isInActiveCombat(player)) {
                event.setCancelled(true);
            }
        });
    }

    private boolean isInActiveCombat(Player player) {
        // Duels are always live combat.
        if (duelManager != null && duelManager.isInDuel(player)) return true;
        // Party battles run while the team is in the match.
        if (partyBattleManager != null && partyBattleManager.isInBattle(player)) return true;
        // FFA: the player must actually be tagged, not just sitting in the
        // waiting pool. isInGame() also covers the warmup / queueing state
        // and is too permissive on its own.
        if (gameManager != null && gameManager.isInCombat(player)) return true;
        return false;
    }
}
