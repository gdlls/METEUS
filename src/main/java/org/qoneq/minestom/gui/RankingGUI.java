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

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text("랭킹", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        setupMenu(inventory);
        player.openInventory(inventory);
    }

    private void setupMenu(Inventory inventory) {
        inventory.clear();

        // 1. Background Design
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 54; i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 5 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        // 2. Category Selection (Slot 1-7)
        addCategoryButton(inventory, 2, "KILLS", "§c§l킬", Material.NETHERITE_SWORD, NamedTextColor.RED);
        addCategoryButton(inventory, 3, "DEATHS", "§7§l데스", Material.WITHER_SKELETON_SKULL, NamedTextColor.GRAY);
        addCategoryButton(inventory, 4, "KD", "§e§l킬뎃", Material.GOLDEN_AXE, NamedTextColor.YELLOW);
        addCategoryButton(inventory, 5, "PLAYTIME", "§b§l플레이 시간", Material.CLOCK, NamedTextColor.AQUA);
        addCategoryButton(inventory, 6, "GUILD", "§6§l길드 경험치", Material.EXPERIENCE_BOTTLE, NamedTextColor.GOLD);
        addCategoryButton(inventory, 7, "ELO", "§a§lELO 티어", Material.DIAMOND, NamedTextColor.GREEN);

        // 3. Ranking List (Main Area)
        List<RankingManager.RankingEntry> entries = rankingManager.getRanking(currentCategory);
        
        // Custom Display Slots for 1st, 2nd, 3rd (Row 1) and others (Row 2-4)
        int top1 = 13;
        int top2 = 12;
        int top3 = 14;
        int[] otherSlots = {
            21, 22, 23, 
            30, 31, 32,
            39, 40, 41
        };

        for (int i = 0; i < Math.min(entries.size(), 12); i++) {
            RankingManager.RankingEntry entry = entries.get(i);
            int slot;
            NamedTextColor rankColor;
            String medal = "";

            if (i == 0) { slot = top1; rankColor = NamedTextColor.GOLD; medal = "§6[🥇] "; }
            else if (i == 1) { slot = top2; rankColor = NamedTextColor.WHITE; medal = "§f[🥈] "; }
            else if (i == 2) { slot = top3; rankColor = NamedTextColor.GOLD; medal = "§e[🥉] "; }
            else { slot = otherSlots[i-3]; rankColor = NamedTextColor.GRAY; medal = "§7#" + (i+1) + " "; }

            List<Component> lore = new ArrayList<>();
            lore.add(Component.empty());
            lore.add(Component.text("§f현재 기록: §e" + entry.getFormattedValue()));
            lore.add(Component.empty());
            lore.add(Component.text("§e클릭하여 프로필 보기", NamedTextColor.YELLOW));

            ItemStack head = ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.PROFILE, new net.minestom.server.network.player.ResolvableProfile(new net.minestom.server.network.player.GameProfile(java.util.UUID.nameUUIDFromBytes(("OfflinePlayer:" + entry.getName()).getBytes(java.nio.charset.StandardCharsets.UTF_8)), entry.getName())))
                    .set(DataComponents.CUSTOM_NAME, Component.text(medal + entry.getName(), rankColor, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, lore)
                    .build();

            inventory.setItemStack(slot, head);
        }

        // 4. Back Button (Slot 49)
        inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());
    }

    private void addCategoryButton(Inventory inventory, int slot, String category, String name, Material material,
            NamedTextColor color) {
        boolean selected = currentCategory.equals(category);
        ItemStack item = ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, Component.text(name, color, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.empty(),
                        Component.text("§7클릭하여 이 부문의", NamedTextColor.GRAY),
                        Component.text("§7순위표를 확인합니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        selected ? Component.text("§a● 선택됨", NamedTextColor.GREEN) : Component.text("§e○ 클릭하여 선택", NamedTextColor.YELLOW)
                ))
                .build();
        
        // If selected, add enchantment glow
        if (selected) {
            item = item.with(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, true);
        }
        
        inventory.setItemStack(slot, item);
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == 49) {
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            else player.closeInventory();
            return;
        }

        String newCategory = null;
        if (slot == 2) newCategory = "KILLS";
        else if (slot == 3) newCategory = "DEATHS";
        else if (slot == 4) newCategory = "KD";
        else if (slot == 5) newCategory = "PLAYTIME";
        else if (slot == 6) newCategory = "GUILD";
        else if (slot == 7) newCategory = "ELO";

        if (newCategory != null) {
            currentCategory = newCategory;
            setupMenu(inventory);
            player.playSound(net.kyori.adventure.sound.Sound.sound(net.minestom.server.sound.SoundEvent.UI_BUTTON_CLICK, net.kyori.adventure.sound.Sound.Source.MASTER, 1f, 1f));
        }
    }
}
