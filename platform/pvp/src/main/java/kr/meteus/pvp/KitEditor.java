package kr.meteus.pvp;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.ui.ChestMenu;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;

/**
 * Kit layout editor. The player's own inventory is the editing surface (the kit's items, each
 * tagged with its original slot); the screen above shows the armour, an off-hand slot and the
 * buttons. Nothing can leave: the screen denies everything but plain clicks in the player's
 * inventory and the off-hand slot, and closing it always puts the hub items back.
 */
final class KitEditor {
    private static final int OFF_HAND_SLOT = 22;

    private final MeteusPvp pvp;
    private final NamespacedKey origKey;

    KitEditor(MeteusPvp pvp) {
        this.pvp = pvp;
        this.origKey = new NamespacedKey(pvp, "orig_slot");
    }

    void choose(Player player) {
        var d = pvp.core().menus().dialog(pvp.msg("editor.choose.title")).text(pvp.msg("editor.choose.body")).columns(3);
        for (Kit kit : Kit.values()) {
            boolean custom = !pvp.players().get(player).layout(kit).isEmpty();
            d.button(pvp.msg(custom ? "editor.choose.custom" : "menu.kit", Messages.arg("kit", kit.display())), null, 100, (p, r) -> open(p, kit));
        }
        d.exit(pvp.msg("menu.close")).open(player);
    }

    void open(Player player, Kit kit) {
        if (pvp.players().get(player).state != PvpPlayers.State.HUB) {
            player.sendMessage(pvp.msg("editor.not-in-hub"));
            return;
        }
        ChestMenu menu = new ChestMenu(6, pvp.msg("editor.title", Messages.arg("kit", kit.display())));
        ItemStack[] armor = kit.armor();
        for (int i = 0; i < 4; i++) if (armor[i] != null) menu.icon(10 + i, armor[i]);
        ItemStack pane = pane(Material.GRAY_STAINED_GLASS_PANE, "editor.offhand.label");
        menu.icon(OFF_HAND_SLOT - 1, pane).icon(OFF_HAND_SLOT + 1, pane).editable(OFF_HAND_SLOT);
        menu.icon(16, pane(Material.BOOK, "editor.help"));
        ItemStack border = pane(Material.BLACK_STAINED_GLASS_PANE, "editor.border");
        for (int i = 36; i < 45; i++) menu.icon(i, border);
        menu.button(45, pane(Material.ARROW, "editor.back"), (p, c) -> choose(p));
        menu.button(48, pane(Material.REDSTONE_BLOCK, "editor.reset"), (p, c) -> reset(p, kit));
        menu.button(50, pane(Material.EMERALD_BLOCK, "editor.save"), (p, c) -> save(p, kit, menu));
        menu.button(53, pane(Material.BARRIER, "menu.close.item"), (p, c) -> p.closeInventory());
        menu.editPlayerInventory(true);
        menu.onClose(() -> Bukkit.getScheduler().runTask(pvp, () -> restore(player)));

        // The kit as the player currently has it arranged.
        player.getInventory().clear();
        Map<Integer, Integer> layout = pvp.players().get(player).layout(kit);
        ItemStack[] items = kit.items();
        ItemStack off = kit.offHand();
        Map<Integer, Integer> placed = new HashMap<>(layout);
        boolean[] used = new boolean[36];
        boolean offUsed = false;
        for (var e : placed.entrySet()) {
            ItemStack item = e.getKey() == Kit.OFF_HAND ? off : e.getKey() < items.length ? items[e.getKey()] : null;
            if (item == null) continue;
            if (e.getValue() == Kit.OFF_HAND && !offUsed) {
                menu.getInventory().setItem(OFF_HAND_SLOT, tag(item, e.getKey()));
                offUsed = true;
            } else if (e.getValue() >= 0 && e.getValue() < 36 && !used[e.getValue()]) {
                player.getInventory().setItem(e.getValue(), tag(item, e.getKey()));
                used[e.getValue()] = true;
            }
        }
        int next = 0;
        for (int from = 0; from < items.length; from++) {
            if (items[from] == null || layout.containsKey(from)) continue;
            while (next < 36 && used[next]) next++;
            if (next < 36) {
                player.getInventory().setItem(next, tag(items[from], from));
                used[next] = true;
            }
        }
        if (off != null && !layout.containsKey(Kit.OFF_HAND) && !offUsed) menu.getInventory().setItem(OFF_HAND_SLOT, tag(off, Kit.OFF_HAND));
        menu.open(player);
    }

    private ItemStack tag(ItemStack item, int orig) {
        ItemStack copy = item.clone();
        copy.editPersistentDataContainer(pdc -> pdc.set(origKey, PersistentDataType.INTEGER, orig));
        return copy;
    }

    private Integer orig(ItemStack item) {
        if (item == null || item.isEmpty()) return null;
        return item.getPersistentDataContainer().get(origKey, PersistentDataType.INTEGER);
    }

    private void save(Player player, Kit kit, ChestMenu menu) {
        Map<Integer, Integer> layout = new HashMap<>();
        for (int slot = 0; slot < 36; slot++) {
            Integer orig = orig(player.getInventory().getItem(slot));
            if (orig != null) layout.put(orig, slot);
        }
        Integer offOrig = orig(menu.getInventory().getItem(OFF_HAND_SLOT));
        if (offOrig != null) layout.put(offOrig, Kit.OFF_HAND);
        pvp.players().get(player).layouts.put(kit.id(), layout);
        pvp.kits().saveLayout(player.getUniqueId(), kit.id(), layout).exceptionally(error -> {
            player.sendMessage(pvp.core().text().get("common.storage-unavailable"));
            return null;
        });
        player.sendMessage(pvp.msg("editor.saved", Messages.arg("kit", kit.display())));
        Sounds.success(player);
        player.closeInventory();
    }

    private void reset(Player player, Kit kit) {
        pvp.players().get(player).layouts.remove(kit.id());
        pvp.kits().saveLayout(player.getUniqueId(), kit.id(), Map.of());
        player.sendMessage(pvp.msg("editor.reset-done", Messages.arg("kit", kit.display())));
        Sounds.deny(player);
        open(player, kit);
    }

    /** Whatever happened in the editor, the player leaves it with exactly the hub items. */
    private void restore(Player player) {
        if (!player.isOnline()) return;
        if (player.getOpenInventory().getTopInventory().getHolder(false) instanceof ChestMenu) return; // reopened (reset)
        player.setItemOnCursor(null);
        var data = pvp.players().get(player);
        if (data != null && data.state == PvpPlayers.State.HUB) {
            player.getInventory().clear();
            pvp.hub().giveItems(player);
        }
    }

    private ItemStack pane(Material material, String nameKey) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(meta -> {
            meta.itemName(pvp.msg(nameKey));
            if (pvp.text().has(nameKey + ".lore")) meta.lore(List.of(pvp.msg(nameKey + ".lore")));
        });
        return stack;
    }
}
