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

    // 6행 인벤토리에서 가운데 3행 x 7열 = 21 슬롯
    private static final int[] QUEST_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34
    };
    private static final int SLOT_BACK = 49;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("퀘스트 목록"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats == null) return;

        int idx = 0;
        for (Quest quest : Quest.values()) {
            if (idx >= QUEST_SLOTS.length) break;
            boolean isCompleted = quest.getType() == Quest.QuestType.OVERALL
                    ? stats.getCompletedQuests().contains(quest.name())
                    : stats.getCompletedPeriodicQuests().contains(quest.name());
            int currentKills = quest.getType() == Quest.QuestType.OVERALL
                    ? stats.getKills()
                    : stats.getPeriodicKills();
            Material material = isCompleted ? Material.ENCHANTED_BOOK : Material.BOOK;

            ItemStack item = ItemStack.builder(material)
                    .set(DataComponents.CUSTOM_NAME, Component
                            .text(quest.getDisplayName(), isCompleted ? NamedTextColor.WHITE : NamedTextColor.WHITE)
                            .append(isCompleted ? Component.text(" (완료)", NamedTextColor.GREEN) : Component.empty())
                            .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, getLoreForQuest(quest, isCompleted, currentKills))
                    .build();

            inventory.setItemStack(QUEST_SLOTS[idx++], item);
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (statsGUI != null) {
                statsGUI.open(player, player);
            } else if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            } else {
                player.closeInventory();
            }
        }
    }

    private List<Component> getLoreForQuest(Quest quest, boolean isCompleted, int currentKills) {
        List<Component> lore = new ArrayList<>();
        lore.add(GuiLayoutUtils.line("목표: " + quest.getKillRequirement() + "킬", NamedTextColor.GRAY));
        lore.add(GuiLayoutUtils.line("보상: " + quest.getReward() + " 코인", NamedTextColor.GRAY));
        lore.add(GuiLayoutUtils.line("유형: " + (quest.getType() == Quest.QuestType.OVERALL ? "전체" : "기간"), NamedTextColor.GRAY));
        lore.add(GuiLayoutUtils.blank());

        if (isCompleted) {
            lore.add(GuiLayoutUtils.line("이미 완료한 퀘스트입니다.", NamedTextColor.GREEN));
        } else {
            lore.add(GuiLayoutUtils.line("진행도: ", NamedTextColor.GRAY)
                    .append(Component.text(
                            Math.min(currentKills, quest.getKillRequirement()) + " / " + quest.getKillRequirement(),
                            NamedTextColor.WHITE)
                            .decoration(TextDecoration.ITALIC, false)));
        }
        return lore;
    }
}
