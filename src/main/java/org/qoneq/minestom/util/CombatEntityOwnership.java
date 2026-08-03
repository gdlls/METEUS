package org.qoneq.minestom.util;

import io.github.togar2.pvp.entity.projectile.CustomEntityProjectile;
import java.util.Set;
import java.util.UUID;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.tag.Tag;

/** Ownership metadata used for match cleanup and indirect-combat isolation. */
public final class CombatEntityOwnership {
    public static final Tag<String> OWNER_UUID = Tag.String("combat_owner_uuid");

    private CombatEntityOwnership() {
    }

    public static void mark(Entity entity, Entity owner) {
        if (entity == null) return;
        if (owner instanceof Player player) {
            entity.setTag(OWNER_UUID, player.getUuid().toString());
            entity.updateViewableRule(viewer -> {
                if (!(viewer instanceof Player vPlayer)) return true;
                if (vPlayer == player) return true;
                
                // If viewer is in a game, check if they are waiting (spectator) or fighting the owner
                org.qoneq.minestom.game.AbstractGameMode mode = org.qoneq.minestom.Main.getGameManager().getPlayerGame(vPlayer);
                if (mode instanceof org.qoneq.minestom.game.FFAMode ffa) {
                    if (!ffa.isInCombat(vPlayer)) return true; // Spectators see everything
                    return ffa.isFighting(player, vPlayer); // Combatants only see their opponent's entities
                }
                
                // Fallback for other modes (e.g. duel, party)
                return player.getViewers().contains(viewer);
            });
        } else {
            entity.removeTag(OWNER_UUID);
        }
    }

    public static boolean canCollect(Entity entity, Player collector) {
        UUID ownerUuid = ownerOf(entity);
        if (ownerUuid == null || ownerUuid.equals(collector.getUuid())) return true;
        Player owner = net.minestom.server.MinecraftServer.getConnectionManager()
                .getOnlinePlayerByUuid(ownerUuid);
        return owner != null && io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(owner, collector);
    }

    public static void removeOwnedEntities(Instance instance, UUID first, UUID second) {
        if (instance == null) return;
        Set<UUID> owners = first == null ? (second == null ? Set.of() : Set.of(second))
                : (second == null || first.equals(second) ? Set.of(first) : Set.of(first, second));
        if (owners.isEmpty()) return;

        for (Entity entity : instance.getEntities()) {
            if (entity instanceof Player) continue;
            UUID owner = ownerOf(entity);
            if (owner != null && owners.contains(owner)) entity.remove();
        }
    }

    public static UUID ownerOf(Entity entity) {
        if (entity == null) return null;
        if (entity instanceof CustomEntityProjectile projectile
                && projectile.getShooter() instanceof Player shooter) {
            return shooter.getUuid();
        }
        String encoded = entity.getTag(OWNER_UUID);
        if (encoded == null) return null;
        try {
            return UUID.fromString(encoded);
        } catch (IllegalArgumentException ignored) {
            return null;
        }
    }
}
