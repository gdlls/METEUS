package kr.meteus.core.cosmetic;

import java.util.ArrayList;
import java.util.List;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.ui.ChestMenu;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Material;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.ItemStack;

/** The PvP cosmetics screens: categories, then each category's cosmetics (chest screens, icons matter here). */
final class CosmeticMenu {
    private static final int[] CATEGORY_SLOTS = {10, 11, 12, 13, 22, 14, 15, 16, 19, 20, 21, 23, 24, 25};
    private static final int[] INNER = inner();

    private final MeteusCore core;
    private final Cosmetics cosmetics;

    CosmeticMenu(MeteusCore core, Cosmetics cosmetics) {
        this.core = core;
        this.cosmetics = cosmetics;
    }

    private static int[] inner() {
        List<Integer> slots = new ArrayList<>();
        for (int row = 1; row <= 4; row++) for (int col = 1; col <= 7; col++) slots.add(row * 9 + col);
        return slots.stream().mapToInt(Integer::intValue).toArray();
    }

    void categories(Player player) {
        ChestMenu menu = new ChestMenu(4, core.text().get("cosmetic.menu.title"));
        frame(menu, 4);
        Cosmetics.Type[] types = Cosmetics.Type.values();
        for (int i = 0; i < types.length; i++) {
            Cosmetics.Type type = types[i];
            Cosmetics.Cosmetic on = cosmetics.equipped(player, type);
            ItemStack icon = item(type.icon, core.text().parse(type.color + "<bold>" + type.display),
                List.of(core.text().get("cosmetic.menu.category.lore", Messages.arg("count", cosmetics.of(type).size()),
                    Messages.arg("equipped", on == null ? "없음" : on.name()))));
            menu.button(CATEGORY_SLOTS[i], icon, (p, click) -> {
                Sounds.click(p);
                category(p, type);
            });
        }
        menu.button(31, item(Material.BARRIER, core.text().get("cosmetic.menu.close"), List.of()), (p, click) -> p.closeInventory());
        menu.open(player);
    }

    void category(Player player, Cosmetics.Type type) {
        ChestMenu menu = new ChestMenu(6, core.text().parse(type.color + type.display));
        frame(menu, 6);
        Rank rank = core.profiles().find(player.getUniqueId()).map(p -> p.rank()).orElse(Rank.DEFAULT);
        long coins = core.profiles().find(player.getUniqueId()).map(p -> p.coins()).orElse(0L);
        List<Cosmetics.Cosmetic> list = cosmetics.of(type);
        Cosmetics.Cosmetic equipped = cosmetics.equipped(player, type);
        for (int i = 0; i < list.size() && i < INNER.length; i++) {
            Cosmetics.Cosmetic c = list.get(i);
            boolean on = c == equipped;
            boolean owned = cosmetics.owns(player, c);
            boolean levelOk = cosmetics.levelMet(player, c);
            String state = on ? "equipped" : owned ? "owned" : rank.isAtLeast(c.rank()) && levelOk ? "buy" : "locked";
            List<Component> lore = new ArrayList<>();
            if (!c.free()) lore.add(core.text().get("cosmetic.menu.price", Messages.arg("price", c.price(rank)),
                Messages.arg("full", c.price()), Messages.arg("discount", rank.shopDiscount())));
            if (c.rank() != Rank.DEFAULT) lore.add(core.text().get("cosmetic.menu.rank", Messages.styled("rank", c.rank().prefix())));
            if (c.unlockGame() != null) lore.add(core.text().get("cosmetic.menu.level", Messages.arg("level", c.unlockLevel())));
            lore.add(Component.empty());
            lore.add(core.text().get("cosmetic.menu.state." + state));
            Material icon = state.equals("locked") ? Material.GRAY_DYE : c.icon();
            ItemStack item = item(icon, core.text().get("cosmetic.menu.name." + state, Messages.arg("name", c.name())), lore);
            if (on) item.editMeta(m -> m.setEnchantmentGlintOverride(true));
            menu.button(INNER[i], item, (p, click) -> cosmetics.choose(p, c, () -> category(p, type)));
        }
        menu.icon(49, item(Material.GOLD_NUGGET, core.text().get("cosmetic.menu.coins", Messages.arg("coins", String.format("%,d", coins))), List.of()));
        menu.button(45, item(Material.ARROW, core.text().get("cosmetic.menu.back"), List.of()), (p, click) -> {
            Sounds.click(p);
            categories(p);
        });
        menu.button(53, item(Material.BARRIER, core.text().get("cosmetic.menu.close"), List.of()), (p, click) -> p.closeInventory());
        menu.open(player);
    }

    private static void frame(ChestMenu menu, int rows) {
        ItemStack pane = item(Material.GRAY_STAINED_GLASS_PANE, Component.text(" "), List.of());
        for (int slot = 0; slot < rows * 9; slot++) {
            int row = slot / 9, col = slot % 9;
            if (row == 0 || row == rows - 1 || col == 0 || col == 8) menu.icon(slot, pane);
        }
    }

    private static ItemStack item(Material material, Component name, List<Component> lore) {
        ItemStack item = new ItemStack(material);
        item.editMeta(m -> {
            m.itemName(name.decoration(TextDecoration.ITALIC, false));
            if (!lore.isEmpty()) m.lore(lore.stream().map(l -> l.decoration(TextDecoration.ITALIC, false)).toList());
            m.addItemFlags(ItemFlag.values());
        });
        return item;
    }
}
