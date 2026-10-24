package kr.meteus.pvp;

import io.papermc.paper.registry.data.dialog.input.DialogInput;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.KitRepository.CustomKit;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.ui.ChestMenu;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;

/**
 * The vanilla kit editor (as in the MCPVP video): a palette of items with strong default
 * enchantments on top, equipment slots at the bottom, the player's own inventory as the kit.
 * Shift-click an item in the inventory to edit it (enchantments, material, amount, name).
 * Saved kits are rebuilt and checked by the server ({@link CustomKits#sanitize}).
 */
final class VanillaEditor {
    private static final int[] PALETTE_SLOTS = {0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 20, 21, 22, 23, 24, 25,
        27, 28, 29, 30, 31, 32, 33, 34};
    private static final int[] TAB_SLOTS = {8, 17, 26, 35};
    private static final int EQUIP_FIRST = 45; // helmet, chest, legs, boots, off hand = 45..49
    private static final Material[] TAB_ICONS = {Material.NETHERITE_SWORD, Material.OBSIDIAN, Material.GOLDEN_APPLE, Material.SPLASH_POTION};

    private static final class Session {
        final int slot;
        String name;
        CustomKits.Category category = CustomKits.Category.COMBAT;
        final ItemStack[] equipment = new ItemStack[5];
        boolean switching;

        Session(int slot, String name) {
            this.slot = slot;
            this.name = name;
        }
    }

    private final MeteusPvp pvp;
    private final Map<UUID, Session> sessions = new ConcurrentHashMap<>();

    VanillaEditor(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    /** The player's kits, with "새 키트" while under the limit. */
    void list(Player player) {
        PvpPlayers.Data data = pvp.players().get(player);
        int limit = CustomKits.limit(pvp.core().profiles().get(player).rank());
        var d = pvp.core().menus().dialog(pvp.msg("vanilla.list.title"))
            .text(pvp.msg("vanilla.list.body", Messages.arg("count", data.customKits.size()), Messages.arg("limit", limit))).columns(2);
        for (CustomKit kit : data.customKits.values()) {
            d.button(pvp.msg("vanilla.list.entry", Messages.arg("name", kit.name())),
                pvp.msg("vanilla.list.tip", Messages.arg("items", CustomKits.count(CustomKits.decode(kit.contents())))), 150,
                (p, r) -> open(p, kit.slot()));
        }
        if (data.customKits.size() < limit) {
            d.button(pvp.msg("vanilla.list.new"), null, 150, (p, r) -> open(p, freeSlot(data)));
        }
        d.exit(pvp.msg("menu.close")).open(player);
    }

    private static int freeSlot(PvpPlayers.Data data) {
        int slot = 0;
        while (data.customKits.containsKey(slot)) slot++;
        return slot;
    }

    void open(Player player, int slot) {
        PvpPlayers.Data data = pvp.players().get(player);
        if (data.state != PvpPlayers.State.HUB) {
            player.sendMessage(pvp.msg("editor.not-in-hub"));
            return;
        }
        CustomKit stored = data.customKits.get(slot);
        Session session = new Session(slot, stored != null ? stored.name() : pvp.text().has("vanilla.unnamed")
            ? net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer.plainText()
                .serialize(pvp.msg("vanilla.unnamed", Messages.arg("n", slot + 1))) : "키트 #" + (slot + 1));
        player.getInventory().clear();
        if (stored != null) {
            ItemStack[] contents = CustomKits.decode(stored.contents());
            for (int i = 0; i < 36; i++) player.getInventory().setItem(i, contents[i]);
            for (int i = 0; i < 5; i++) session.equipment[i] = contents[CustomKits.HELMET + i];
        }
        sessions.put(player.getUniqueId(), session);
        show(player, session);
    }

    private void show(Player player, Session session) {
        ChestMenu menu = new ChestMenu(6, pvp.msg("vanilla.title", Messages.arg("name", session.name)));
        List<ItemStack> items = CustomKits.PALETTE.get(session.category);
        for (int i = 0; i < PALETTE_SLOTS.length && i < items.size(); i++) {
            ItemStack item = items.get(i);
            menu.button(PALETTE_SLOTS[i], withLore(item, "vanilla.palette.lore"), (p, c) -> give(p, item), true);
        }
        CustomKits.Category[] cats = CustomKits.Category.values();
        for (int i = 0; i < cats.length; i++) {
            CustomKits.Category cat = cats[i];
            ItemStack tab = new ItemStack(TAB_ICONS[i]);
            tab.editMeta(m -> {
                m.itemName(pvp.msg("vanilla.tab." + cat.name().toLowerCase(java.util.Locale.ROOT)));
                m.setEnchantmentGlintOverride(cat == session.category);
            });
            menu.button(TAB_SLOTS[i], tab, (p, c) -> {
                capture(p, session, menu);
                session.category = cat;
                switchTo(p, session, () -> show(p, session));
            });
        }
        ItemStack info = new ItemStack(Material.BOOK);
        info.editMeta(m -> {
            m.itemName(pvp.msg("vanilla.info", Messages.arg("name", session.name)));
            m.lore(List.of(pvp.msg("vanilla.info.lore")));
        });
        for (int i = 36; i < 45; i++) menu.icon(i, pane(Material.BLACK_STAINED_GLASS_PANE));
        menu.icon(40, info);
        for (int i = 0; i < 5; i++) {
            menu.editable(EQUIP_FIRST + i);
            if (session.equipment[i] != null) menu.getInventory().setItem(EQUIP_FIRST + i, session.equipment[i]);
        }
        menu.button(50, named(Material.EMERALD_BLOCK, "vanilla.save"), (p, c) -> save(p, session, menu));
        menu.button(51, named(Material.NAME_TAG, "vanilla.rename"), (p, c) -> rename(p, session, menu));
        menu.button(52, named(Material.LAVA_BUCKET, "vanilla.clear"), (p, c) -> {
            p.getInventory().clear();
            for (int i = 0; i < 5; i++) menu.getInventory().setItem(EQUIP_FIRST + i, null);
            Sounds.deny(p);
        });
        menu.button(53, named(Material.ARROW, "editor.back"), (p, c) -> p.closeInventory());
        menu.editPlayerInventory(true);
        menu.onInventoryShift((p, slot) -> {
            ItemStack item = p.getInventory().getItem(slot);
            if (item == null || item.isEmpty() || slot >= 36) return;
            capture(p, session, menu);
            switchTo(p, session, () -> itemEditor(p, session, slot));
        });
        menu.onClose(() -> {
            capture(player, session, menu);
            if (!session.switching) Bukkit.getScheduler().runTask(pvp, () -> end(player));
        });
        menu.open(player);
    }

    /** Opens another screen without ending the session (the closing editor must not restore the hub). */
    private void switchTo(Player player, Session session, Runnable open) {
        session.switching = true;
        Bukkit.getScheduler().runTask(pvp, () -> {
            open.run();
            session.switching = false;
        });
    }

    private void capture(Player player, Session session, ChestMenu menu) {
        for (int i = 0; i < 5; i++) session.equipment[i] = menu.getInventory().getItem(EQUIP_FIRST + i);
    }

    private void give(Player player, ItemStack item) {
        if (player.getInventory().firstEmpty() < 0 || player.getInventory().firstEmpty() >= 36) {
            player.sendMessage(pvp.msg("vanilla.full"));
            return;
        }
        player.getInventory().addItem(item.clone());
        Sounds.click(player);
    }

    private void save(Player player, Session session, ChestMenu menu) {
        capture(player, session, menu);
        ItemStack[] contents = new ItemStack[CustomKits.SIZE];
        for (int i = 0; i < 36; i++) contents[i] = player.getInventory().getItem(i);
        for (int i = 0; i < 5; i++) contents[CustomKits.HELMET + i] = session.equipment[i];
        ItemStack[] clean = CustomKits.sanitize(contents);
        if (CustomKits.count(clean) == 0) {
            player.sendMessage(pvp.msg("vanilla.empty"));
            return;
        }
        CustomKit kit = new CustomKit(session.slot, session.name, CustomKits.encode(clean));
        pvp.players().get(player).customKits.put(session.slot, kit);
        pvp.kits().saveCustomKit(player.getUniqueId(), kit).exceptionally(error -> {
            player.sendMessage(pvp.core().text().get("common.storage-unavailable"));
            return null;
        });
        player.sendMessage(pvp.msg("vanilla.saved", Messages.arg("name", session.name), Messages.arg("items", CustomKits.count(clean))));
        Sounds.success(player);
    }

    private void rename(Player player, Session session, ChestMenu menu) {
        capture(player, session, menu);
        session.switching = true;
        pvp.core().menus().dialog(pvp.msg("vanilla.rename.title"))
            .input(DialogInput.text("name", pvp.msg("vanilla.rename.label")).initial(session.name).maxLength(24).build())
            .button(pvp.msg("vanilla.rename.ok"), null, 150, (p, r) -> {
                String name = r.getText("name");
                if (name != null && !name.isBlank()) session.name = name.strip();
                show(p, session);
                session.switching = false;
            })
            .exit(pvp.msg("editor.back"), (p, r) -> { // also Escape: back to the editor
                show(p, session);
                session.switching = false;
            })
            .open(player);
    }

    // ---- item editor ---------------------------------------------------------------------------------

    private void itemEditor(Player player, Session session, int slot) {
        ItemStack item = player.getInventory().getItem(slot);
        if (item == null || item.isEmpty()) {
            show(player, session);
            return;
        }
        ChestMenu menu = new ChestMenu(3, pvp.msg("vanilla.item.title"));
        for (int i = 0; i < 27; i++) menu.icon(i, pane(Material.GRAY_STAINED_GLASS_PANE));
        menu.icon(4, item);
        if (!CustomKits.applicable(item).isEmpty()) {
            menu.button(10, named(Material.ENCHANTED_BOOK, "vanilla.item.enchant"), (p, c) -> switchTo(p, session, () -> enchants(p, session, slot)));
        }
        List<Material> tier = CustomKits.TIERS.stream().filter(t -> t.contains(item.getType())).findFirst().orElse(null);
        if (tier != null) {
            menu.button(11, named(Material.ANVIL, "vanilla.item.material"), (p, c) -> {
                ItemStack current = p.getInventory().getItem(slot);
                if (current == null) return;
                Material next = tier.get((tier.indexOf(current.getType()) + 1) % tier.size());
                ItemStack changed = current.withType(next);
                p.getInventory().setItem(slot, CustomKits.sanitize(changed));
                switchTo(p, session, () -> itemEditor(p, session, slot));
            });
        }
        if (item.getMaxStackSize() > 1) {
            menu.button(12, named(Material.RED_STAINED_GLASS_PANE, "vanilla.item.less"), (p, c) -> amount(p, session, slot, c.isRightClick() ? -16 : -1));
            menu.button(14, named(Material.LIME_STAINED_GLASS_PANE, "vanilla.item.more"), (p, c) -> amount(p, session, slot, c.isRightClick() ? 16 : 1));
        }
        menu.button(15, named(Material.NAME_TAG, "vanilla.item.rename"), (p, c) -> {
            session.switching = true;
            pvp.core().menus().dialog(pvp.msg("vanilla.item.rename"))
                .input(DialogInput.text("name", pvp.msg("vanilla.rename.label")).maxLength(32).build())
                .button(pvp.msg("vanilla.rename.ok"), null, 150, (pl, r) -> {
                    ItemStack current = pl.getInventory().getItem(slot);
                    String name = r.getText("name");
                    if (current != null) {
                        current.editMeta(m -> m.customName(name == null || name.isBlank() ? null
                            : Component.text(name.strip()).decoration(TextDecoration.ITALIC, false)));
                        pl.getInventory().setItem(slot, CustomKits.sanitize(current));
                    }
                    itemEditor(pl, session, slot);
                    session.switching = false;
                })
                .exit(pvp.msg("editor.back"), (pl, r) -> {
                    itemEditor(pl, session, slot);
                    session.switching = false;
                }).open(p);
        });
        menu.button(16, named(Material.BARRIER, "vanilla.item.delete"), (p, c) -> {
            p.getInventory().setItem(slot, null);
            switchTo(p, session, () -> show(p, session));
        });
        menu.button(22, named(Material.ARROW, "editor.back"), (p, c) -> switchTo(p, session, () -> show(p, session)));
        menu.onClose(() -> { if (!session.switching) Bukkit.getScheduler().runTask(pvp, () -> end(player)); });
        menu.open(player);
    }

    private void amount(Player player, Session session, int slot, int delta) {
        ItemStack current = player.getInventory().getItem(slot);
        if (current == null) return;
        current.setAmount(Math.max(1, Math.min(current.getMaxStackSize(), current.getAmount() + delta)));
        switchTo(player, session, () -> itemEditor(player, session, slot));
    }

    /** Applicable enchantments; a click cycles the level 0..max, and adding one drops those it conflicts with. */
    private void enchants(Player player, Session session, int slot) {
        ItemStack item = player.getInventory().getItem(slot);
        if (item == null) {
            show(player, session);
            return;
        }
        ChestMenu menu = new ChestMenu(6, pvp.msg("vanilla.enchant.title"));
        List<Enchantment> list = CustomKits.applicable(item);
        for (int i = 0; i < list.size() && i < 45; i++) {
            Enchantment ench = list.get(i);
            int level = item.getEnchantmentLevel(ench);
            ItemStack book = new ItemStack(level > 0 ? Material.ENCHANTED_BOOK : Material.BOOK);
            book.editMeta(m -> {
                m.itemName(ench.displayName(Math.max(1, level)));
                m.lore(List.of(pvp.msg("vanilla.enchant.lore", Messages.arg("level", level), Messages.arg("max", ench.getMaxLevel()))));
            });
            menu.button(i, book, (p, c) -> {
                ItemStack current = p.getInventory().getItem(slot);
                if (current == null) return;
                int now = current.getEnchantmentLevel(ench);
                int next = (now + 1) % (ench.getMaxLevel() + 1);
                current.removeEnchantment(ench);
                if (next > 0) {
                    new ArrayList<>(current.getEnchantments().keySet()).stream().filter(other -> other.conflictsWith(ench))
                        .forEach(current::removeEnchantment);
                    current.addUnsafeEnchantment(ench, next);
                }
                p.getInventory().setItem(slot, CustomKits.sanitize(current));
                switchTo(p, session, () -> enchants(p, session, slot));
            });
        }
        menu.button(49, named(Material.ARROW, "editor.back"), (p, c) -> switchTo(p, session, () -> itemEditor(p, session, slot)));
        menu.onClose(() -> { if (!session.switching) Bukkit.getScheduler().runTask(pvp, () -> end(player)); });
        menu.open(player);
    }

    /** Leaves the editor: nothing built here stays with the player. */
    private void end(Player player) {
        Session session = sessions.get(player.getUniqueId());
        if (session == null || session.switching || !player.isOnline()) return;
        if (player.getOpenInventory().getTopInventory().getHolder(false) instanceof ChestMenu) return;
        sessions.remove(player.getUniqueId());
        player.setItemOnCursor(null);
        var data = pvp.players().get(player);
        if (data != null && data.state == PvpPlayers.State.HUB) {
            player.getInventory().clear();
            pvp.hub().giveItems(player);
        }
    }

    void quit(Player player) {
        sessions.remove(player.getUniqueId());
    }

    // ---- helpers --------------------------------------------------------------------------------------

    private ItemStack named(Material material, String key) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(m -> {
            m.itemName(pvp.msg(key));
            if (pvp.text().has(key + ".lore")) m.lore(List.of(pvp.msg(key + ".lore")));
        });
        return stack;
    }

    private ItemStack withLore(ItemStack item, String loreKey) {
        ItemStack copy = item.clone();
        copy.editMeta(m -> m.lore(List.of(pvp.msg(loreKey))));
        return copy;
    }

    private static ItemStack pane(Material material) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(m -> m.itemName(Component.text(" ")));
        return stack;
    }
}
