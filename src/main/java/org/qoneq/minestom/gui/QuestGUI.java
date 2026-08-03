package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.quest.Quest;

import java.util.ArrayList;
import java.util.List;

public class QuestGUI {
    private final PlayerDataManager playerDataManager;

    public QuestGUI(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
    }

    private MainMenuGUI mainMenuGUI;
    private StatsGUI statsGUI;

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) { this.mainMenuGUI = mainMenuGUI; }
    public void setStatsGUI(StatsGUI statsGUI) { this.statsGUI = statsGUI; }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text("퀘스트 목록", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        PlayerStats stats = playerDataManager.getStats(player.getUuid());

        int slot = 0;
        for (Quest quest : Quest.values()) {
            boolean isCompleted = quest.getType() == Quest.QuestType.OVERALL
                    ? stats.getCompletedQuests().contains(quest.name())
                    : stats.getCompletedPeriodicQuests().contains(quest.name());

            int currentKills = quest.getType() == Quest.QuestType.OVERALL ? stats.getKills() : stats.getPeriodicKills();

            Material material = isCompleted ? Material.ENCHANTED_BOOK : Material.BOOK;

            ItemStack item = ItemStack.builder(material)
                    .set(DataComponents.CUSTOM_NAME, Component
                            .text(quest.getDisplayName(), isCompleted ? NamedTextColor.GREEN : NamedTextColor.YELLOW)
                            .append(isCompleted ? Component.text(" (완료)", NamedTextColor.GREEN) : Component.empty())
                            .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, getLoreForQuest(quest, isCompleted, currentKills))
                    .build();

            inventory.setItemStack(slot++, item);
        }

        player.openInventory(inventory);
    }

    private List<Component> getLoreForQuest(Quest quest, boolean isCompleted, int currentKills) {
        List<Component> lore = new ArrayList<>();
        lore.add(Component.text("목표: " + quest.getKillRequirement() + "킬", NamedTextColor.GRAY)
                .decoration(TextDecoration.ITALIC, false));
        lore.add(Component.text("보상: " + quest.getReward() + " 코인", NamedTextColor.GRAY)
                .decoration(TextDecoration.ITALIC, false));
        lore.add(Component.text("유형: " + (quest.getType() == Quest.QuestType.OVERALL ? "전체" : "기간"),
                NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
        lore.add(Component.empty());

        if (isCompleted) {
            lore.add(Component.text("이미 완료한 퀘스트입니다.", NamedTextColor.GREEN).decoration(TextDecoration.ITALIC, false));
        } else {
            lore.add(Component.text("진행도: ", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false)
                    .append(Component.text(
                            Math.min(currentKills, quest.getKillRequirement()) + " / " + quest.getKillRequirement(),
                            NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false)));
        }
        return lore;
    }
}
