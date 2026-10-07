package kr.meteus.core.ui;

import java.util.HashMap;
import java.util.Map;
import java.util.function.BiConsumer;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.ClickType;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;

/**
 * A chest screen that denies everything by default: no click of any kind (shift, number keys, swap,
 * drop, double-click collect, drag) can move an item into or out of it. Only the buttons set here
 * react, and only to plain left/right clicks (shift too when the button says so). Screens that edit
 * the player's own inventory (kit editor) turn on {@link #editPlayerInventory(boolean)}, which allows
 * plain clicks inside the player's inventory only.
 */
public class ChestMenu implements InventoryHolder {
    /** What a button does; {@code shift} buttons also accept shift clicks. */
    public record Button(ItemStack icon, BiConsumer<Player, ClickType> action, boolean shift) {}

    private final Inventory inventory;
    private final Map<Integer, Button> buttons = new HashMap<>();
    private boolean editPlayerInventory;
    private final java.util.Set<Integer> editable = new java.util.HashSet<>();
    private Runnable onClose = () -> { };
    private BiConsumer<Player, Integer> onInventoryShift;

    public ChestMenu(int rows, Component title) {
        if (rows < 1 || rows > 6) throw new IllegalArgumentException("rows must be 1..6");
        this.inventory = Bukkit.createInventory(this, rows * 9, title);
    }

    @Override
    public Inventory getInventory() {
        return inventory;
    }

    public ChestMenu button(int slot, ItemStack icon, BiConsumer<Player, ClickType> action) {
        return button(slot, icon, action, false);
    }

    public ChestMenu button(int slot, ItemStack icon, BiConsumer<Player, ClickType> action, boolean shift) {
        ItemStack tagged = Menus.tag(icon);
        buttons.put(slot, new Button(tagged, action, shift));
        inventory.setItem(slot, tagged);
        return this;
    }

    /** A slot that only shows an item. */
    public ChestMenu icon(int slot, ItemStack icon) {
        buttons.remove(slot);
        inventory.setItem(slot, Menus.tag(icon));
        return this;
    }

    public ChestMenu clear(int slot) {
        buttons.remove(slot);
        inventory.setItem(slot, null);
        return this;
    }

    /** A slot of this screen the player may put an item into or take one from (plain clicks only). */
    public ChestMenu editable(int slot) {
        buttons.remove(slot);
        editable.add(slot);
        return this;
    }

    boolean isEditable(int slot) {
        return editable.contains(slot);
    }

    public ChestMenu editPlayerInventory(boolean allow) {
        this.editPlayerInventory = allow;
        return this;
    }

    /** Shift-click on a slot of the player's own inventory (e.g. "edit this item"); the click itself does nothing. */
    public ChestMenu onInventoryShift(BiConsumer<Player, Integer> action) {
        this.onInventoryShift = action;
        return this;
    }

    BiConsumer<Player, Integer> inventoryShift() {
        return onInventoryShift;
    }

    public ChestMenu onClose(Runnable onClose) {
        this.onClose = onClose;
        return this;
    }

    public void open(Player player) {
        player.openInventory(inventory);
    }

    Button button(int slot) {
        return buttons.get(slot);
    }

    boolean editsPlayerInventory() {
        return editPlayerInventory;
    }

    void closed() {
        onClose.run();
    }
}
