package org.qoneq.minestom.listener;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.item.ItemStack;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.manager.KillMessageManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Map;

public class DeathMessageListener {
    private final PlayerDataManager playerDataManager;
    private final org.qoneq.minestom.manager.QuestManager questManager;
    private final PartyBattleManager partyBattleManager;
    private final KillMessageManager killMessageManager;
    private final org.qoneq.minestom.manager.RankingManager rankingManager;
    private final org.qoneq.minestom.manager.DuelManager duelManager;
    private final org.qoneq.minestom.game.GameManager gameManager;
    private static final Map<Integer, Integer> KILLSTREAK_REWARDS = Map.of(
            3, 50,
            5, 100,
            10, 250,
            20, 500,
            50, 1500,
            100, 5000,
            1000, 50000);

    public DeathMessageListener(PlayerDataManager playerDataManager,
            org.qoneq.minestom.manager.QuestManager questManager,
            PartyBattleManager partyBattleManager,
            KillMessageManager killMessageManager,
            org.qoneq.minestom.manager.RankingManager rankingManager,
            org.qoneq.minestom.manager.DuelManager duelManager,
            org.qoneq.minestom.game.GameManager gameManager) {
        this.playerDataManager = playerDataManager;
        this.questManager = questManager;
        this.partyBattleManager = partyBattleManager;
        this.killMessageManager = killMessageManager;
        this.rankingManager = rankingManager;
        this.duelManager = duelManager;
        this.gameManager = gameManager;
    }

    public void handleDeath(PlayerDeathEvent event) {
        event.setChatMessage(null);
        event.setDeathText(null);

        Player victim = event.getPlayer();
        System.out.println("[DEATH] " + victim.getUsername() + " (" + victim.getUuid() + ") died");

        partyBattleManager.onPlayerDeath(victim);

        java.util.UUID killerUuid = CombatListener.getGlobalLastAttacker(victim.getUuid());
        CombatListener.clearGlobalLastAttacker(victim.getUuid());
        Player killer = killerUuid != null
                ? MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(killerUuid)
                : null;
        boolean managedMatch = (duelManager != null && duelManager.isInDuel(victim))
                || (gameManager != null && gameManager.isInGame(victim))
                || (partyBattleManager != null && partyBattleManager.isInBattle(victim));

        if (killer != null) {
            System.out.println("[DEATH] " + victim.getUsername() + " was killed by " + killer.getUsername());
            if (!managedMatch) {
                AutoGGListener.handleAutoGG(victim, playerDataManager, rankingManager);
            }
            handlePlayerKill(killer, victim, !managedMatch);
        } else {
            handleNonPlayerDeath(victim, !managedMatch);
        }
    }

    private void handlePlayerKill(Player killer, Player victim, boolean applyStats) {
        PlayerStats killerStats = playerDataManager.getStats(killer.getUuid());
        PlayerStats victimStats = playerDataManager.getStats(victim.getUuid());

        if (applyStats) {
            int previousKillstreak = victimStats.getCurrentKillstreak();
            victimStats.addDeath();
            killerStats.addKill();

            checkKillstreakMilestone(killer, killerStats.getCurrentKillstreak());
            checkKillstreakLoss(victim, previousKillstreak);
            questManager.checkKillQuests(killer);
        }

        Cosmetic killEffect = killerStats.getCosmetics().getEquipped(CosmeticType.KILL_EFFECT);
        if (killEffect == null) {
            killEffect = killerStats.getCosmetics().getEquipped(CosmeticType.TRAIL);
        }
        if (killEffect != null) {
            CosmeticListener.spawnParticle(killer, victim.getPosition().add(0, 1, 0), killEffect, 50);
        }

        Cosmetic deathEffect = victimStats.getCosmetics().getEquipped(CosmeticType.DEATH_EFFECT);
        if (deathEffect == null) {
            deathEffect = victimStats.getCosmetics().getEquipped(CosmeticType.TRAIL);
        }
        if (deathEffect != null) {
            CosmeticListener.spawnParticle(victim, victim.getPosition().add(0, 1, 0), deathEffect, 50);
        }

        ItemStack weapon = killer.getItemInMainHand();
        killMessageManager.broadcastKillMessage(killer, victim, weapon);
    }

    private void handleNonPlayerDeath(Player victim, boolean applyStats) {
        PlayerStats victimStats = playerDataManager.getStats(victim.getUuid());
        if (applyStats) {
            victimStats.addDeath();
            victimStats.setCurrentKillstreak(0);
        }

        Cosmetic deathEffect = victimStats.getCosmetics().getEquipped(CosmeticType.DEATH_EFFECT);
        if (deathEffect != null) {
            CosmeticListener.spawnParticle(victim, victim.getPosition().add(0, 1, 0), deathEffect);
        }

        Component deathMessage = Component.empty()
                .append(Component.text("☠ ", NamedTextColor.RED))
                .append(Component.text(victim.getUsername(), NamedTextColor.RED))
                .append(Component.text("님이 사망했습니다", NamedTextColor.WHITE));
        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(deathMessage));
    }

    public static void checkKillstreakMilestone(Player player, int killstreak) {
        if (KILLSTREAK_REWARDS.containsKey(killstreak)) {
            org.qoneq.minestom.Main.getKillMessageManager().broadcastKillstreakMessage(player, killstreak);
        }
    }

    public static void checkKillstreakLoss(Player player, int lostStreak) {
        // Killstreak loss messages are intentionally disabled.
    }
}
