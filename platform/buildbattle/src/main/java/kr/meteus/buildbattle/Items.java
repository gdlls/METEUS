package kr.meteus.buildbattle;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;

/** Hotbar tools (options, theme vote, votes, leave, lobby) marked with their action. */
final class Items {
    private static final NamespacedKey ACTION = new NamespacedKey("meteus", "bb_action");

    private Items() {
    }

    static ItemStack named(Material material, Component name, String action) {
        ItemStack item = new ItemStack(material);
        item.editMeta(m -> {
            m.itemName(name.decoration(TextDecoration.ITALIC, false));
            m.addItemFlags(ItemFlag.values());
            m.getPersistentDataContainer().set(ACTION, PersistentDataType.STRING, action);
        });
        return item;
    }

    /** The tool's action, or null for an ordinary item. */
    static String action(ItemStack item) {
        if (item == null || !item.hasItemMeta()) return null;
        return item.getItemMeta().getPersistentDataContainer().get(ACTION, PersistentDataType.STRING);
    }
}
