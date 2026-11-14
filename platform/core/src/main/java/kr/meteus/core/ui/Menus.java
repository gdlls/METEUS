package kr.meteus.core.ui;

import io.papermc.paper.dialog.Dialog;
import io.papermc.paper.registry.data.dialog.ActionButton;
import io.papermc.paper.registry.data.dialog.DialogBase;
import io.papermc.paper.registry.data.dialog.action.DialogAction;
import io.papermc.paper.registry.data.dialog.body.DialogBody;
import io.papermc.paper.registry.data.dialog.input.DialogInput;
import io.papermc.paper.registry.data.dialog.type.DialogType;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.function.BiConsumer;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickCallback;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.inventory.ClickType;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryCloseEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;

/**
 * Menu frameworks: Dialog screens (lists, inputs, confirmations; shown as chest screens on clients
 * before 1.21.6 by ViaBackwards) and {@link ChestMenu} for screens that handle items. Menu items carry
 * a tag; one found outside a menu is deleted, so a menu item can never be kept or dropped.
 */
public final class Menus implements Listener {
    private static NamespacedKey menuKey;
    private final MeteusCore core;

    public Menus(MeteusCore core) {
        this.core = core;
        menuKey = new NamespacedKey(core, "menu");
    }

    static ItemStack tag(ItemStack icon) {
        ItemStack copy = icon.clone();
        copy.editPersistentDataContainer(pdc -> pdc.set(menuKey, PersistentDataType.BOOLEAN, true));
        return copy;
    }

    private static boolean isMenuItem(ItemStack item) {
        return item != null && !item.isEmpty() && item.getPersistentDataContainer().has(menuKey);
    }

    // ---- Dialog builder -------------------------------------------------------------------------

    /** Starts a dialog with buttons in {@code columns} columns. */
    public DialogBuilder dialog(Component title) {
        return new DialogBuilder(title);
    }

    /**
     * The actions of each player's open dialog. Paper keeps a dialog button's callback until it is used
     * or expires (15 min here), and a game's buttons reach the game and its world: a match world that
     * was released stayed in memory that long. The callback Paper keeps only reaches a relay, emptied
     * when the player opens another dialog, changes worlds (the game is over or left) or quits.
     */
    private final java.util.Map<java.util.UUID, List<java.util.concurrent.atomic.AtomicReference<BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView>>>> live =
        new java.util.concurrent.ConcurrentHashMap<>();

    private void forget(java.util.UUID player) {
        var relays = live.remove(player);
        if (relays != null) relays.forEach(r -> r.set(null));
    }

    @EventHandler
    public void onWorldChange(org.bukkit.event.player.PlayerChangedWorldEvent event) {
        forget(event.getPlayer().getUniqueId());
    }

    @EventHandler
    public void onQuit(org.bukkit.event.player.PlayerQuitEvent event) {
        forget(event.getPlayer().getUniqueId());
    }

    public final class DialogBuilder {
        private final List<java.util.concurrent.atomic.AtomicReference<BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView>>> relays = new ArrayList<>();
        private final Component title;
        private final List<DialogBody> body = new ArrayList<>();
        private final List<DialogInput> inputs = new ArrayList<>();
        private final List<ActionButton> buttons = new ArrayList<>();
        private int columns = 1;
        private ActionButton exit;

        private DialogBuilder(Component title) {
            this.title = title;
        }

        public DialogBuilder text(Component text) {
            body.add(DialogBody.plainMessage(text));
            return this;
        }

        public DialogBuilder input(DialogInput input) {
            inputs.add(input);
            return this;
        }

        public DialogBuilder columns(int columns) {
            this.columns = columns;
            return this;
        }

        /** A button; {@code action} runs on the main thread with the clicking player and the inputs. */
        public DialogBuilder button(Component label, Component tooltip, int width, BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView> action) {
            buttons.add(ActionButton.create(label, tooltip, width, callback(action, relays)));
            return this;
        }

        public DialogBuilder exit(Component label) {
            this.exit = ActionButton.create(label, null, 150, null);
            return this;
        }

        /** An exit button with an action; it also runs when the dialog is closed with Escape. */
        public DialogBuilder exit(Component label, BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView> action) {
            this.exit = ActionButton.create(label, null, 150, callback(action, relays));
            return this;
        }

        public Dialog build() {
            DialogBase base = DialogBase.builder(title).body(body).inputs(inputs).build();
            if (buttons.isEmpty()) {
                // Nothing to choose: a notice with one button (the exit label, or "확인").
                ActionButton ok = exit != null ? exit : ActionButton.create(Component.text("확인"), null, 150, null);
                return Dialog.create(b -> b.empty().base(base).type(DialogType.notice(ok)));
            }
            var type = DialogType.multiAction(buttons).columns(columns);
            if (exit != null) type.exitAction(exit);
            return Dialog.create(b -> b.empty().base(base).type(type.build()));
        }

        public void open(Player player) {
            Dialog dialog = build();
            forget(player.getUniqueId()); // the previous dialog is gone from the screen
            if (!relays.isEmpty()) live.put(player.getUniqueId(), List.copyOf(relays));
            player.showDialog(dialog);
        }
    }

    private static DialogAction callback(BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView> action,
                                         List<java.util.concurrent.atomic.AtomicReference<BiConsumer<Player, io.papermc.paper.dialog.DialogResponseView>>> relays) {
        var relay = new java.util.concurrent.atomic.AtomicReference<>(action);
        relays.add(relay);
        return DialogAction.customClick((response, audience) -> {
            var current = relay.get();
            if (current != null && audience instanceof Player player) current.accept(player, response);
        }, ClickCallback.Options.builder().uses(1).lifetime(Duration.ofMinutes(15)).build());
    }

    // ---- deny-by-default chest menus --------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOWEST)
    public void onClick(InventoryClickEvent event) {
        Inventory top = event.getView().getTopInventory();
        if (!(top.getHolder(false) instanceof ChestMenu menu)) {
            // A menu item outside its menu (should never happen) is destroyed on touch.
            if (isMenuItem(event.getCurrentItem())) {
                event.setCancelled(true);
                event.setCurrentItem(null);
            }
            return;
        }
        event.setCancelled(true);
        if (!(event.getWhoClicked() instanceof Player player)) return;
        ClickType click = event.getClick();
        if (event.getClickedInventory() == top) {
            ChestMenu.Button button = menu.button(event.getSlot());
            boolean plain = click == ClickType.LEFT || click == ClickType.RIGHT;
            if (plain && menu.isEditable(event.getSlot())) {
                event.setCancelled(false);
                return;
            }
            boolean shift = click == ClickType.SHIFT_LEFT || click == ClickType.SHIFT_RIGHT;
            if (button != null && (plain || (shift && button.shift()))) button.action().accept(player, click);
            return;
        }
        // The player's own inventory: only plain clicks, and only on screens that edit it.
        boolean shiftClick = click == ClickType.SHIFT_LEFT || click == ClickType.SHIFT_RIGHT;
        if (shiftClick && menu.inventoryShift() != null && event.getClickedInventory() != null) {
            menu.inventoryShift().accept(player, event.getSlot());
            return;
        }
        boolean plainPickOrPlace = click == ClickType.LEFT || click == ClickType.RIGHT;
        if (menu.editsPlayerInventory() && plainPickOrPlace && event.getClickedInventory() != null) {
            event.setCancelled(false);
        }
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onDrag(InventoryDragEvent event) {
        Inventory top = event.getView().getTopInventory();
        if (!(top.getHolder(false) instanceof ChestMenu menu)) return;
        int topSize = top.getSize();
        boolean touchesTop = event.getRawSlots().stream().anyMatch(slot -> slot < topSize && !menu.isEditable(slot));
        if (touchesTop || !menu.editsPlayerInventory()) event.setCancelled(true);
    }

    @EventHandler
    public void onClose(InventoryCloseEvent event) {
        if (event.getInventory().getHolder(false) instanceof ChestMenu menu) menu.closed();
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onDrop(PlayerDropItemEvent event) {
        if (isMenuItem(event.getItemDrop().getItemStack())) event.getItemDrop().remove();
    }
}
