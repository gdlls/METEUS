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
import org.qoneq.minestom.util.MessageUtils;

import java.util.ArrayList;
import java.util.List;

public class KillMessageGUI {
    private final KillMessageManager manager;
    private static final String GUI_TITLE = "§x§0§0§b§9§f§f킬 메시지 선택";

    public KillMessageGUI(KillMessageManager manager) {
        this.manager = manager;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text(GUI_TITLE));

        for (KillMessageStyle style : manager.getAvailableStyles()) {
            ItemStack item = createGuiItem(style, player);
            inventory.addItemStack(item);
        }

        player.openInventory(inventory);
    }

    private ItemStack createGuiItem(KillMessageStyle style, Player player) {
        Material material = Material.DIAMOND_SWORD;

        List<Component> lore = new ArrayList<>();
        String preview = style.getFormat()
                .replace("%killer%", player.getUsername())
                .replace("%victim%", "(희생자)");
        lore.add(Component.text(preview, NamedTextColor.WHITE));
        lore.add(Component.empty());
        lore.add(Component.text("§a클릭하여 이 스타일을 선택합니다."));

        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("§e" + style.name(), NamedTextColor.YELLOW, TextDecoration.BOLD))
                .set(DataComponents.LORE, lore)
                .build();
    }

    public void handleClick(Player player, int slot) {
        if (slot < 0 || slot >= manager.getAvailableStyles().size()) {
            return;
        }

        KillMessageStyle selectedStyle = manager.getAvailableStyles().get(slot);
        manager.setPlayerStyle(player.getUuid(), selectedStyle);
        player.sendMessage(Component.text("§a킬 메시지 스타일이 '" + selectedStyle.name() + "'(으)로 설정되었습니다."));
        player.closeInventory();
    }
}
