package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.guild.Guild;

import java.util.List;

public class GuildColorGUI {
    private final Guild guild;
    private final GuildGUI parent;

    public GuildColorGUI(Guild guild, GuildGUI parent) {
        this.guild = guild;
        this.parent = parent;
    }

    // 색상 슬롯 (3행) — 위 7개 (cols 1~7), 아래 5개 (cols 2~6)
    private static final int[] COLOR_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,  // row 1
            19, 20, 21, 22, 23            // row 2
    };
    private static final int SLOT_BACK = 26; // col 8 (row 2 우측)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title("길드 색상 변경"));
        GuiLayoutUtils.applyChrome(inventory);

        // 위 7색
        addColorItem(inventory, COLOR_SLOTS[0], Material.RED_DYE, NamedTextColor.RED, "빨강색", player);
        addColorItem(inventory, COLOR_SLOTS[1], Material.ORANGE_DYE, NamedTextColor.GOLD, "주황색", player);
        addColorItem(inventory, COLOR_SLOTS[2], Material.YELLOW_DYE, NamedTextColor.YELLOW, "노랑색", player);
        addColorItem(inventory, COLOR_SLOTS[3], Material.LIME_DYE, NamedTextColor.GREEN, "초록색", player);
        addColorItem(inventory, COLOR_SLOTS[4], Material.LIGHT_BLUE_DYE, NamedTextColor.AQUA, "하늘색", player);
        addColorItem(inventory, COLOR_SLOTS[5], Material.BLUE_DYE, NamedTextColor.BLUE, "파랑색", player);
        addColorItem(inventory, COLOR_SLOTS[6], Material.MAGENTA_DYE, NamedTextColor.LIGHT_PURPLE, "분홍색", player);
        // 아래 5색
        addColorItem(inventory, COLOR_SLOTS[7], Material.PURPLE_DYE, NamedTextColor.DARK_PURPLE, "보라색", player);
        addColorItem(inventory, COLOR_SLOTS[8], Material.WHITE_DYE, NamedTextColor.WHITE, "흰색", player);
        addColorItem(inventory, COLOR_SLOTS[9], Material.LIGHT_GRAY_DYE, NamedTextColor.GRAY, "회색", player);
        addColorItem(inventory, COLOR_SLOTS[10], Material.GRAY_DYE, NamedTextColor.DARK_GRAY, "진회색", player);
        addColorItem(inventory, COLOR_SLOTS[11], Material.BLACK_DYE, NamedTextColor.BLACK, "검은색", player);

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private void addColorItem(Inventory inv, int slot, Material mat, TextColor color, String name, Player player) {
        boolean selected = guild.getColor() != null && guild.getColor().equals(color);
        ItemStack item = ItemStack.builder(mat)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(name, color, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.blank(),
                        selected
                                ? GuiLayoutUtils.line("● 현재 길드 색상", NamedTextColor.GREEN)
                                : GuiLayoutUtils.line("클릭하여 색상 변경", NamedTextColor.YELLOW)))
                .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, selected ? true : null)
                .build();
        inv.setItemStack(slot, item);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            parent.open(player);
            return;
        }

        TextColor selected = null;
        switch (slot) {
            case 10 -> selected = NamedTextColor.RED;
            case 11 -> selected = NamedTextColor.GOLD;
            case 12 -> selected = NamedTextColor.YELLOW;
            case 13 -> selected = NamedTextColor.GREEN;
            case 14 -> selected = NamedTextColor.AQUA;
            case 15 -> selected = NamedTextColor.BLUE;
            case 16 -> selected = NamedTextColor.LIGHT_PURPLE;
            case 19 -> selected = NamedTextColor.DARK_PURPLE;
            case 20 -> selected = NamedTextColor.WHITE;
            case 21 -> selected = NamedTextColor.GRAY;
            case 22 -> selected = NamedTextColor.DARK_GRAY;
            case 23 -> selected = NamedTextColor.BLACK;
            default -> { /* no-op */ }
        }

        if (selected != null) {
            guild.setColor(selected);
            GuiLayoutUtils.playSuccess(player);
            player.sendMessage(Component.text("길드 색상이 변경되었습니다.", NamedTextColor.GREEN));
            parent.open(player);
        }
    }
}
