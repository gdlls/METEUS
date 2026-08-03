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

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("길드 색상 변경", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        // Background
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        for (int i = 0; i < 27; i++)
            inventory.setItemStack(i, filler);

        // Colors
        addColorItem(inventory, 10, Material.RED_DYE, NamedTextColor.RED, "빨강색");
        addColorItem(inventory, 11, Material.ORANGE_DYE, NamedTextColor.GOLD, "주황색");
        addColorItem(inventory, 12, Material.YELLOW_DYE, NamedTextColor.YELLOW, "노랑색");
        addColorItem(inventory, 13, Material.LIME_DYE, NamedTextColor.GREEN, "초록색");
        addColorItem(inventory, 14, Material.LIGHT_BLUE_DYE, NamedTextColor.AQUA, "하늘색");
        addColorItem(inventory, 15, Material.BLUE_DYE, NamedTextColor.BLUE, "파랑색");
        addColorItem(inventory, 16, Material.MAGENTA_DYE, NamedTextColor.LIGHT_PURPLE, "분홍색");

        addColorItem(inventory, 19, Material.PURPLE_DYE, NamedTextColor.DARK_PURPLE, "보라색");
        addColorItem(inventory, 20, Material.WHITE_DYE, NamedTextColor.WHITE, "흰색");
        addColorItem(inventory, 21, Material.LIGHT_GRAY_DYE, NamedTextColor.GRAY, "회색");
        addColorItem(inventory, 22, Material.GRAY_DYE, NamedTextColor.DARK_GRAY, "진회색");
        addColorItem(inventory, 23, Material.BLACK_DYE, NamedTextColor.BLACK, "검은색");

        // Back
        inventory.setItemStack(26, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    private void addColorItem(Inventory inv, int slot, Material mat, TextColor color, String name) {
        inv.setItemStack(slot, ItemStack.builder(mat)
                .set(DataComponents.CUSTOM_NAME, Component.text(name, color, TextDecoration.BOLD))
                .build());
    }

    public void handleClick(Player player, int slot) {
        if (slot == 26) {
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
        }

        if (selected != null) {
            guild.setColor(selected);
            player.sendMessage(Component.text("길드 색상이 변경되었습니다.", NamedTextColor.GREEN));
            player.closeInventory();
        }
    }
}
