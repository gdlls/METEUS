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

        for (Quest quest : Quest.values()) {
            if (quest.getType() == Quest.QuestType.OVERALL) {
                if (!stats.getCompletedQuests().contains(quest.name()) && totalKills >= quest.getKillRequirement()) {
                    stats.getCompletedQuests().add(quest.name());
                    giveQuestReward(player, quest);
                    changed = true;
                }
            } else if (quest.getType() == Quest.QuestType.PERIODIC) {
                if (!stats.getCompletedPeriodicQuests().contains(quest.name())
                        && periodicKills >= quest.getKillRequirement()) {
                    stats.getCompletedPeriodicQuests().add(quest.name());
                    giveQuestReward(player, quest);
                    changed = true;
                }
            }
        }

        if (changed) {
            playerDataManager.save(player.getUuid());
        }
    }

    private void giveQuestReward(Player player, Quest quest) {
        economyManager.addCoins(player, quest.getReward());
        player.sendMessage(Component.text()
                .append(Component.text("[퀘스트 완료] ", NamedTextColor.GREEN))
                .append(Component.text("'" + quest.getDisplayName() + "' 퀘스트를 완료하여 ", NamedTextColor.WHITE))
                .append(Component.text(quest.getReward() + "코인", NamedTextColor.YELLOW))
                .append(Component.text("을 획득했습니다!", NamedTextColor.WHITE))
                .build());
    }
}
