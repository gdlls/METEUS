package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.component.DataComponents;
import org.qoneq.minestom.manager.KillMessageManager;
import org.qoneq.minestom.manager.KillMessageManager.KillMessageStyle;

import java.util.ArrayList;
import java.util.List;

public class KillMessageGUI {
    private final KillMessageManager manager;
    private final org.qoneq.minestom.manager.PlayerDataManager playerDataManager;
    private static final String GUI_TITLE = "킬 메시지 선택";
    private SettingsGUI settingsGUI;

    public KillMessageGUI(KillMessageManager manager,
            org.qoneq.minestom.manager.PlayerDataManager playerDataManager) {
        this.manager = manager;
        this.playerDataManager = playerDataManager;
    }

    /** 설정 메뉴에서 열었을 때, 선택 후 다시 돌아갈 화면. */
    public void setSettingsGUI(SettingsGUI settingsGUI) {
        this.settingsGUI = settingsGUI;
    }

    // 슬롯 (3행) — 스타일 개수에 따라 가운데 대칭 배치, 하단 중앙 뒤로가기
    private static final int SLOT_BACK = 22;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                GuiLayoutUtils.title(GUI_TITLE));
        GuiLayoutUtils.applyChrome(inventory);

        List<KillMessageStyle> styles = manager.getAvailableStyles();
        int[] slots = GuiLayoutUtils.getCenteredSlots(styles.size(), 3);
        KillMessageStyle current = manager.getPlayerStyle(player.getUuid());

        for (int i = 0; i < styles.size() && i < slots.length; i++) {
            inventory.setItemStack(slots[i], createGuiItem(styles.get(i), current, player));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack createGuiItem(KillMessageStyle style, KillMessageStyle current, Player player) {
        boolean selected = style == current;
        // 닉네임 사용 중에는 선택 랭크 기준으로 게이트 (ELITE+ 전용 스타일 잠금)
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        org.qoneq.minestom.rank.Rank effectiveRank = stats != null
                ? org.qoneq.minestom.manager.NickManager.getEffectiveRank(player.getUuid(), stats.getRank())
                : org.qoneq.minestom.rank.Rank.DEFAULT;
        boolean locked = !effectiveRank.isAtLeast(style.getRequiredRank());

        List<Component> lore = new ArrayList<>();
        String preview = style.getFormat()
                .replace("%killer%", player.getUsername())
                .replace("%victim%", "(희생자)");
        lore.add(org.qoneq.minestom.util.MessageUtils.legacy(preview));
        lore.add(GuiLayoutUtils.blank());
        if (locked) {
            lore.add(GuiLayoutUtils.line("🔒 ", NamedTextColor.RED)
                    .append(style.getRequiredRank().getPrefixComponent())
                    .append(Component.text(" 랭크 이상 전용", NamedTextColor.RED)));
        } else {
            lore.add(GuiLayoutUtils.line(selected ? "● 현재 선택 중" : "클릭하여 이 스타일을 선택합니다.",
                    selected ? NamedTextColor.GREEN : NamedTextColor.YELLOW));
        }

        ItemStack item = ItemStack.builder(locked ? Material.BARRIER : Material.DIAMOND_SWORD)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(style.getDisplayName(),
                                locked ? NamedTextColor.DARK_GRAY
                                        : (selected ? NamedTextColor.GREEN : NamedTextColor.WHITE),
                                TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, selected && !locked ? true : null)
                .build();
        return item;
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (settingsGUI != null) {
                settingsGUI.open(player);
            } else {
                player.closeInventory();
            }
            return;
        }

        List<KillMessageStyle> styles = manager.getAvailableStyles();
        int[] slots = GuiLayoutUtils.getCenteredSlots(styles.size(), 3);

        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        org.qoneq.minestom.rank.Rank effectiveRank = stats != null
                ? org.qoneq.minestom.manager.NickManager.getEffectiveRank(player.getUuid(), stats.getRank())
                : org.qoneq.minestom.rank.Rank.DEFAULT;

        for (int i = 0; i < styles.size() && i < slots.length; i++) {
            if (slots[i] == slot) {
                KillMessageStyle selectedStyle = styles.get(i);
                if (!effectiveRank.isAtLeast(selectedStyle.getRequiredRank())) {
                    GuiLayoutUtils.playDeny(player);
                    player.sendMessage(Component.text("§c" + selectedStyle.getRequiredRank().name()
                            + " 랭크 이상만 사용할 수 있는 킬 메시지입니다."));
                    return;
                }
                manager.setPlayerStyle(player.getUuid(), selectedStyle);
                GuiLayoutUtils.playSuccess(player);
                player.sendMessage(Component.text("§a킬 메시지 스타일이 '" + selectedStyle.getDisplayName()
                        + "'(으)로 설정되었습니다."));
                if (settingsGUI != null) {
                    settingsGUI.open(player);
                } else {
                    player.closeInventory();
                }
                return;
            }
        }
    }
}
