package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.quest.Quest;

public class QuestManager {
    private final PlayerDataManager playerDataManager;
    private final EconomyManager economyManager;

    public QuestManager(PlayerDataManager playerDataManager, EconomyManager economyManager) {
        this.playerDataManager = playerDataManager;
        this.economyManager = economyManager;
    }

    public void checkKillQuests(Player player) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        int totalKills = stats.getKills();
        int periodicKills = stats.getPeriodicKills();
        boolean changed = false;
        int totalReward = 0; // 5-6: 누적 보상. save 실패 시 rollback.

        for (Quest quest : Quest.values()) {
            if (quest.getType() == Quest.QuestType.OVERALL) {
                if (!stats.getCompletedQuests().contains(quest.name()) && totalKills >= quest.getKillRequirement()) {
                    // save → reward 순서. mark만 먼저, save 후 reward.
                    stats.getCompletedQuests().add(quest.name());
                    changed = true;
                    totalReward += quest.getReward();
                }
            } else if (quest.getType() == Quest.QuestType.PERIODIC) {
                if (!stats.getCompletedPeriodicQuests().contains(quest.name())
                        && periodicKills >= quest.getKillRequirement()) {
                    stats.getCompletedPeriodicQuests().add(quest.name());
                    changed = true;
                    totalReward += quest.getReward();
                }
            }
        }

        if (changed) {
            // mark → save → reward 순서. save 실패 시 mark rollback.
            // memory는 mark됐지만 DB는 안 됨 → 다음 킬에서 재시도 가능.
            // 이전엔 reward 먼저 → save 실패 시 reward 사라짐 (이중 지급 위험).
            boolean saved = playerDataManager.saveSync(player.getUuid());
            if (saved) {
                // save 성공 후에만 reward 지급.
                int boostedReward = totalReward;
                economyManager.addCoins(player, boostedReward);
                player.sendMessage(Component.text()
                        .append(Component.text("[퀘스트 완료] ", NamedTextColor.GREEN))
                        .append(Component.text("'" + boostedReward + "코인", NamedTextColor.YELLOW))
                        .append(Component.text("을 획득했습니다!", NamedTextColor.WHITE))
                        .build());
            } else {
                // save 실패 → mark rollback
                for (Quest quest : Quest.values()) {
                    if (quest.getType() == Quest.QuestType.OVERALL) {
                        stats.getCompletedQuests().remove(quest.name());
                    } else if (quest.getType() == Quest.QuestType.PERIODIC) {
                        stats.getCompletedPeriodicQuests().remove(quest.name());
                    }
                }
                org.qoneq.minestom.util.SafeLog.warn("Quest save failed for " + player.getUsername()
                        + ", marks rolled back.", new RuntimeException("saveSync returned false"));
            }
        }
    }

    private void giveQuestReward(Player player, Quest quest) {
        int boostedReward = quest.getReward();
        economyManager.addCoins(player, boostedReward);
        player.sendMessage(Component.text()
                .append(Component.text("[퀘스트 완료] ", NamedTextColor.GREEN))
                .append(Component.text("'" + quest.getDisplayName() + "' 퀘스트를 완료하여 ", NamedTextColor.WHITE))
                .append(Component.text(boostedReward + "코인", NamedTextColor.YELLOW))
                .append(Component.text("을 획득했습니다!", NamedTextColor.WHITE))
                .build());
    }
}
