package kr.meteus.skywars;

import java.util.List;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;

/** Hotbar tools (vote, kit, leave, lobby) marked with their action, and giving a kit. */
final class Items {
    private static final NamespacedKey ACTION = new NamespacedKey("meteus", "sw_action");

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

    /** SkyWarsReloaded kit layout: armour boots..helmet, then the items by slot. */
    static void giveKit(Player player, Content.Kit kit) {
        List<Content.Item> armor = kit.armor();
        if (armor != null) {
            ItemStack[] contents = new ItemStack[4];
            for (int i = 0; i < 4 && i < armor.size(); i++) contents[i] = armor.get(i) == null ? null : armor.get(i).stack();
            player.getInventory().setArmorContents(contents);
        }
        List<Content.Item> items = kit.items();
        if (items == null) return;
        for (int slot = 0; slot < items.size() && slot < 36; slot++) {
            if (items.get(slot) == null) continue;
            ItemStack stack = items.get(slot).stack();
            if ((stack.getType() == Material.SHIELD || stack.getType() == Material.TOTEM_OF_UNDYING)
                    && player.getInventory().getItemInOffHand().getType() == Material.AIR) {
                player.getInventory().setItemInOffHand(stack);
            } else {
                player.getInventory().setItem(slot, stack);
            }
        }
    }
}
