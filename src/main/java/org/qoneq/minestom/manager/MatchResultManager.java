package org.qoneq.minestom.manager;

import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.Player;
import net.minestom.server.item.ItemStack;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.model.MatchResult;

import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Captures end-of-match inventories and records the last {@link MatchResult} per player so they can
 * review what each side had and how the match went.
 *
 * <p>The loser's inventory must be snapshotted at the moment of death — the death handler clears it
 * immediately — so {@link #snapshotOnDeath(Player)} is called from {@code CombatListener} right
 * before the clear. The winner is still alive when the match resolves, so their inventory is read
 * live in {@link #recordDuel}.
 */
public final class MatchResultManager {
    // Inventories captured at the instant of death (before the death handler clears them).
    private final java.util.Map<UUID, ItemStack[]> deathSnapshots = new ConcurrentHashMap<>();
    // The most recent finished match each player can view.
    private final java.util.Map<UUID, MatchResult> lastResults = new ConcurrentHashMap<>();
    private final java.util.Map<DamagePair, java.util.concurrent.atomic.DoubleAdder> damageTotals =
            new ConcurrentHashMap<>();

    public void recordDamage(UUID attacker, UUID victim, double amount) {
        if (attacker == null || victim == null || attacker.equals(victim)
                || !Double.isFinite(amount) || amount <= 0.0D) {
            return;
        }
        damageTotals.computeIfAbsent(new DamagePair(attacker, victim),
                ignored -> new java.util.concurrent.atomic.DoubleAdder()).add(amount);
    }

    public double getDamageDealt(UUID attacker, UUID victim) {
        java.util.concurrent.atomic.DoubleAdder total =
                damageTotals.get(new DamagePair(attacker, victim));
        return total == null ? 0.0D : total.sum();
    }

    /** Snapshots a player's full inventory: main(0-35) + armour(36-39) + offhand(40). */
    public static ItemStack[] snapshot(Player player) {
        ItemStack[] inv = new ItemStack[MatchResult.SNAPSHOT_SIZE];
        var inventory = player.getInventory();
        for (int i = 0; i < 36; i++) {
            inv[i] = inventory.getItemStack(i);
        }
        inv[36] = player.getEquipment(EquipmentSlot.HELMET);
        inv[37] = player.getEquipment(EquipmentSlot.CHESTPLATE);
        inv[38] = player.getEquipment(EquipmentSlot.LEGGINGS);
        inv[39] = player.getEquipment(EquipmentSlot.BOOTS);
        inv[40] = player.getEquipment(EquipmentSlot.OFF_HAND);
        return inv;
    }

    /** Called from the death handler BEFORE the inventory is cleared, to preserve the dying state. */
    public void snapshotOnDeath(Player player) {
        deathSnapshots.put(player.getUuid(), snapshot(player));
    }

    /**
     * Records a finished match (duel or FFA combat). The winner is alive (live snapshot); the loser's
     * inventory comes from the death snapshot captured before it was cleared. Stored for both players.
     */
    public void recordMatch(String mode, Player winner, Player loser, PVPKit kit, boolean ranked,
            int winnerScore, int loserScore, int eloGain, int eloLoss,
            double winnerDamage, double loserDamage) {
        if (winner == null || loser == null) {
            return;
        }
        ItemStack[] winnerInv = snapshot(winner); // winner survived — read live
        ItemStack[] loserInv = deathSnapshots.getOrDefault(loser.getUuid(), snapshot(loser));
        // Winner is alive when the match resolves — read their remaining health live; the loser just
        // died, so they ended the match on 0.
        float winnerHealth = winner.getHealth();
        float loserHealth = 0f;

        MatchResult result = new MatchResult(mode, kit != null ? kit.getDisplayName() : "?", ranked,
                MatchResult.SIDE_P1,
                winner.getUuid(), winner.getUsername(), winner.getSkin(), winnerInv,
                winnerScore, eloGain, winnerDamage, winnerHealth,
                loser.getUuid(), loser.getUsername(), loser.getSkin(), loserInv,
                loserScore, eloLoss, loserDamage, loserHealth);

        lastResults.put(winner.getUuid(), result);
        lastResults.put(loser.getUuid(), result);
        deathSnapshots.remove(winner.getUuid());
        deathSnapshots.remove(loser.getUuid());
        damageTotals.remove(new DamagePair(winner.getUuid(), loser.getUuid()));
        damageTotals.remove(new DamagePair(loser.getUuid(), winner.getUuid()));
    }

    public MatchResult getLastResult(UUID uuid) {
        return lastResults.get(uuid);
    }

    public boolean hasResult(UUID uuid) {
        return lastResults.containsKey(uuid);
    }

    public void onDisconnect(UUID uuid) {
        deathSnapshots.remove(uuid);
        damageTotals.keySet().removeIf(pair ->
                pair.attacker.equals(uuid) || pair.victim.equals(uuid));
        // lastResults is kept so a returning player can still review their last match.
    }

    private record DamagePair(UUID attacker, UUID victim) {
    }
}
