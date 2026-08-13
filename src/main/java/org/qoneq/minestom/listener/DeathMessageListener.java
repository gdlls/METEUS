package org.qoneq.minestom.listener;

import org.qoneq.minestom.Main;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.item.ItemStack;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.manager.KillMessageManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Map;

public class DeathMessageListener {
    // System.out → SLF4J. 통합 로깅, prod 환경에서 log level 동적 변경 가능.
    private static final Logger LOG = LoggerFactory.getLogger(DeathMessageListener.class);
    private final PlayerDataManager playerDataManager;
    private final org.qoneq.minestom.manager.QuestManager questManager;
    private final PartyBattleManager partyBattleManager;
    private final KillMessageManager killMessageManager;
    private final org.qoneq.minestom.manager.RankingManager rankingManager;
    private final org.qoneq.minestom.manager.DuelManager duelManager;
    private final org.qoneq.minestom.game.GameManager gameManager;
    private final org.qoneq.minestom.manager.MuteManager muteManager;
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
            org.qoneq.minestom.game.GameManager gameManager,
            org.qoneq.minestom.manager.MuteManager muteManager) {
        this.playerDataManager = playerDataManager;
        this.questManager = questManager;
        this.partyBattleManager = partyBattleManager;
        this.killMessageManager = killMessageManager;
        this.rankingManager = rankingManager;
        this.duelManager = duelManager;
        this.gameManager = gameManager;
        this.muteManager = muteManager;
    }

    public void handleDeath(PlayerDeathEvent event) {
        event.setChatMessage(null);
        event.setDeathText(null);

        Player victim = event.getPlayer();
        LOG.info("[DEATH] {} ({}) died", victim.getUsername(), victim.getUuid());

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
            LOG.info("[DEATH] {} was killed by {}", victim.getUsername(), killer.getUsername());
            if (!managedMatch) {
                AutoGGListener.handleAutoGG(victim, playerDataManager, rankingManager, muteManager);
            }
            handlePlayerKill(killer, victim, !managedMatch);
        } else if (killerUuid != null) {
            // Killer logged out before death processed
            PlayerStats offlineKillerStats = playerDataManager.getStats(killerUuid);
            PlayerStats victimStats = playerDataManager.getStats(victim.getUuid());
            if (!managedMatch && victimStats != null) {
                int previousKillstreak = victimStats.getCurrentKillstreak();
                victimStats.addDeath();
                if (offlineKillerStats != null) {
                    offlineKillerStats.addKill();
                    playerDataManager.saveImmediate(offlineKillerStats.getUuid());
                }
                playerDataManager.saveImmediate(victimStats.getUuid());
            }
            String killerName = offlineKillerStats != null ? offlineKillerStats.getName() : "Unknown";
            LOG.info("[DEATH] {} was killed by (offline) {}", victim.getUsername(), killerName);
            Component deathMessage = Component.empty()
                    .append(Component.text("☠ ", NamedTextColor.RED))
                    .append(Component.text(victim.getUsername(), NamedTextColor.RED))
                    .append(Component.text("님이 ", NamedTextColor.WHITE))
                    .append(Component.text(killerName, NamedTextColor.YELLOW))
                    .append(Component.text("님에게 처치당했습니다", NamedTextColor.WHITE));
            MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(deathMessage));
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
            // 킬 보상 1코인. 파티/신청 듀얼은 managedMatch 로 제외됨.
            int killReward = 1;
            killerStats.addCoins(killReward);
            killer.sendMessage(Component.text("킬 보상으로 " + killReward + " 코인을 획득했습니다!", NamedTextColor.GREEN));

            checkKillstreakMilestone(killer, killerStats.getCurrentKillstreak());
            checkKillstreakLoss(victim, previousKillstreak);
            questManager.checkKillQuests(killer);
        }

        // 킬/데스 즉시 scoreboard refresh — 이전엔 다음 dynamic tick(<=1s)까지
        // 점수판이 stale 상태로 남아 있어서, 킬 직후에도 KD가 옛날 값으로 보였음.
        if (Main.getNameTagManager() != null) {
            Main.getNameTagManager().updateNameTag(killer);
        }
        var sb = org.qoneq.minestom.Main.getScoreboardManager();
        if (sb != null) {
            sb.markDirty(killer.getUuid());
            sb.markDirty(victim.getUuid());
        }

        Cosmetic killEffect = killerStats.getCosmetics().getEquipped(CosmeticType.KILL_EFFECT);
        if (killEffect != null) {
            CosmeticListener.spawnParticle(killer, victim.getPosition().add(0, 1, 0), killEffect, 50);
        }

        Cosmetic deathEffect = victimStats.getCosmetics().getEquipped(CosmeticType.DEATH_EFFECT);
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

        // 비-PvP 사망(낙사, 화염, 익사 등)도 즉시 scoreboard refresh
        var sb = org.qoneq.minestom.Main.getScoreboardManager();
        if (sb != null) {
            sb.markDirty(victim.getUuid());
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
