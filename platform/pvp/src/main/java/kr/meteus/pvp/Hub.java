package kr.meteus.pvp;

import java.util.List;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;

/** The PvP hub (MeteusFolia lobby map) and its hotbar: kit selector, duel, menu, cosmetics. */
final class Hub {
    private final MeteusPvp pvp;
    private final Location spawn;
    private final NamespacedKey itemKey;

    Hub(MeteusPvp pvp, Location spawn) {
        this.pvp = pvp;
        this.spawn = spawn;
        this.itemKey = new NamespacedKey(pvp, "hub_item");
    }

    Location spawn() {
        return spawn;
    }

    /** Back to the hub: out of any game state, healed, hub items. */
    void send(Player player) {
        pvp.players().find(player.getUniqueId()).ifPresent(d -> {
            d.state = PvpPlayers.State.HUB;
            d.ffaKit = null;
        });
        player.teleport(spawn);
        reset(player);
        giveItems(player);
    }

    static void reset(Player player) {
        player.getInventory().clear();
        player.getEquipment().clear();
        player.setGameMode(GameMode.SURVIVAL);
        player.setHealth(20.0);
        player.setFireTicks(0);
        player.setFallDistance(0);
        player.clearActivePotionEffects();
        player.setLevel(0);
        player.setExp(0);
        player.setInvulnerable(false);
        Food.lock(player);
        Combo.reset(player);
    }

    void giveItems(Player player) {
        var inv = player.getInventory();
        inv.setItem(0, item(Material.IRON_SWORD, "kits", "hub.item.kits", "hub.item.kits.lore"));
        inv.setItem(1, item(Material.DIAMOND_SWORD, "duel", "hub.item.duel", "hub.item.duel.lore"));
        inv.setItem(2, item(Material.CRAFTING_TABLE, "vanilla", "hub.item.vanilla", "hub.item.vanilla.lore"));
        inv.setItem(4, item(Material.NETHER_STAR, "menu", "hub.item.menu", "hub.item.menu.lore"));
        inv.setItem(8, item(Material.CHEST, "cosmetics", "hub.item.cosmetics", "hub.item.cosmetics.lore"));
    }

    private ItemStack item(Material material, String id, String name, String lore) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(meta -> {
            meta.itemName(pvp.msg(name));
            meta.lore(List.of(pvp.msg(lore)));
            meta.addItemFlags(ItemFlag.HIDE_ATTRIBUTES);
            meta.getPersistentDataContainer().set(itemKey, PersistentDataType.STRING, id);
        });
        return stack;
    }

    /** The hub item id of a stack, or null. */
    String itemId(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return null;
        return stack.getPersistentDataContainer().get(itemKey, PersistentDataType.STRING);
    }
}
