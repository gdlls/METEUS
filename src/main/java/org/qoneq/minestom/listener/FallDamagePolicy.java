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
 * Fall-damage policy: players only take vanilla fall damage while they are
 * actively in a duel / FFA game / party battle. Outside of those managed
 * matches the fall damage event is cancelled outright so jumping around in
 * the lobby, an empty FFA waiting state, or a free instance cannot kill
 * anyone. VanillaFallFeature still updates the fall-distance tag in the
 * background so the rest of the combat pipeline (critical hits, mace smash)
 * keeps working unchanged.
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

            if (isInManagedMatch(player)) return;

            event.setCancelled(true);
        });
    }

    private boolean isInManagedMatch(Player player) {
        if (duelManager != null && duelManager.isInDuel(player)) return true;
        if (gameManager != null && gameManager.isInGame(player)) return true;
        if (partyBattleManager != null && partyBattleManager.isInBattle(player)) return true;
        return false;
    }
}
