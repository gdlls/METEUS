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
import org.qoneq.minestom.manager.RankingManager;

import java.util.ArrayList;
import java.util.List;

public class RankingGUI {
    private final RankingManager rankingManager;
    private MainMenuGUI mainMenuGUI;
    private String currentCategory = "ELO";

    public RankingGUI(RankingManager rankingManager) {
        this.rankingManager = rankingManager;
    }

    public RankingGUI(RankingManager rankingManager, org.qoneq.minestom.manager.SkinManager skinManager) {
        this.rankingManager = rankingManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    // 슬롯 (6행)
    // 카테고리 (row 1, cols 2~6 균등)
    private static final int SLOT_CAT_KILLS = 2;
    private static final int SLOT_CAT_DEATHS = 3;
    private static final int SLOT_CAT_KD = 4;
    private static final int SLOT_CAT_PLAYTIME = 5;
    private static final int SLOT_CAT_GUILD = 6;
    private static final int SLOT_CAT_ELO = 7;
    // 1·2·3 위 (row 2, 가운데 + 좌우)
    private static final int TOP1 = 13; // col 4 (중앙)
    private static final int TOP2 = 12; // col 3 (좌)
    private static final int TOP3 = 14; // col 5 (우)
    // 그 외 순위
    private static final int[] OTHER_SLOTS = {21, 22, 23, 30, 31, 32, 39, 40, 41};
    private static final int SLOT_BACK = 49;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("순위표"));
        setupMenu(inventory);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private void setupMenu(Inventory inventory) {
        inventory.clear();
        GuiLayoutUtils.applyChrome(inventory);

        addCategoryButton(inventory, SLOT_CAT_KILLS, "KILLS", "킬", Material.NETHERITE_SWORD, NamedTextColor.WHITE);
        addCategoryButton(inventory, SLOT_CAT_DEATHS, "DEATHS", "데스", Material.WITHER_SKELETON_SKULL, NamedTextColor.WHITE);
        addCategoryButton(inventory, SLOT_CAT_KD, "KD", "킬뎃", Material.GOLDEN_AXE, NamedTextColor.WHITE);
        addCategoryButton(inventory, SLOT_CAT_PLAYTIME, "PLAYTIME", "플레이 시간", Material.CLOCK, NamedTextColor.WHITE);
        addCategoryButton(inventory, SLOT_CAT_GUILD, "GUILD", "길드 경험치", Material.EXPERIENCE_BOTTLE, NamedTextColor.WHITE);
        addCategoryButton(inventory, SLOT_CAT_ELO, "ELO", "ELO 티어", Material.DIAMOND, NamedTextColor.WHITE);

        List<RankingManager.RankingEntry> entries = rankingManager.getRanking(currentCategory);

        for (int i = 0; i < Math.min(entries.size(), 12); i++) {
            RankingManager.RankingEntry entry = entries.get(i);
            int slot;
            NamedTextColor rankColor;
            String medal = "";

            if (i == 0) { slot = TOP1; rankColor = NamedTextColor.GOLD; medal = "§6[🥇] "; }
            else if (i == 1) { slot = TOP2; rankColor = NamedTextColor.WHITE; medal = "§f[🥈] "; }
            else if (i == 2) { slot = TOP3; rankColor = NamedTextColor.GOLD; medal = "§e[🥉] "; }
            else { slot = OTHER_SLOTS[i - 3]; rankColor = NamedTextColor.GRAY; medal = "§7#" + (i + 1) + " "; }

            List<Component> lore = new ArrayList<>();
            lore.add(GuiLayoutUtils.blank());
            lore.add(Component.text("§f현재 기록: §e" + entry.getFormattedValue()).decoration(TextDecoration.ITALIC, false));
            lore.add(GuiLayoutUtils.blank());
            lore.add(GuiLayoutUtils.line("클릭하여 프로필 보기", NamedTextColor.YELLOW));

            ItemStack head = ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.PROFILE, new net.minestom.server.network.player.ResolvableProfile(
                            new net.minestom.server.network.player.GameProfile(
                                    java.util.UUID.nameUUIDFromBytes(
                                            ("OfflinePlayer:" + entry.getName()).getBytes(java.nio.charset.StandardCharsets.UTF_8)),
                                    entry.getName())))
                    .set(DataComponents.CUSTOM_NAME, Component.text(medal + entry.getName(), rankColor, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, lore)
                    .build();

            inventory.setItemStack(slot, head);
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
    }

    private void addCategoryButton(Inventory inventory, int slot, String category, String name, Material material,
            NamedTextColor color) {
        boolean selected = currentCategory.equals(category);
        NamedTextColor displayColor = selected ? NamedTextColor.GREEN : color;
        ItemStack item = ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, Component.text(name, displayColor, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 이 부문의", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("순위표를 확인합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        selected
                                ? GuiLayoutUtils.line("● 선택됨", NamedTextColor.GREEN)
                                : GuiLayoutUtils.line("○ 클릭하여 선택", NamedTextColor.YELLOW)))
                .build();

        if (selected) {
            item = item.with(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, true);
        }

        inventory.setItemStack(slot, item);
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        String newCategory = null;
        switch (slot) {
            case SLOT_CAT_KILLS -> newCategory = "KILLS";
            case SLOT_CAT_DEATHS -> newCategory = "DEATHS";
            case SLOT_CAT_KD -> newCategory = "KD";
            case SLOT_CAT_PLAYTIME -> newCategory = "PLAYTIME";
            case SLOT_CAT_GUILD -> newCategory = "GUILD";
            case SLOT_CAT_ELO -> newCategory = "ELO";
            default -> { /* no-op */ }
        }

        if (newCategory != null) {
            currentCategory = newCategory;
            setupMenu(inventory);
            GuiLayoutUtils.playClick(player);
        }
    }
}
