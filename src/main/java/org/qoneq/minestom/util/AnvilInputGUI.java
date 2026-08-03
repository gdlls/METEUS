package org.qoneq.minestom.util;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.component.DataComponents;
import net.minestom.server.event.inventory.InventoryPreClickEvent;

import java.util.List;
import java.util.function.Consumer;

/**
 * Robust and Unified Anvil Input GUI for Minestom.
 */
public class AnvilInputGUI {

    public static void open(Player player, String title, String initialText, Consumer<String> callback) {
        Inventory inventory = new Inventory(InventoryType.ANVIL, Component.text(title));

        // Temporarily set level to bypass client-side "Not enough XP" block
        int originalLevel = player.getLevel();
        player.setLevel(99);

        ItemStack inputItem = ItemStack.builder(Material.PAPER)
                .set(DataComponents.CUSTOM_NAME, Component.text(initialText, NamedTextColor.YELLOW)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.REPAIR_COST, 0)
                .build();

        inventory.setItemStack(0, inputItem);

        // Initialize slot 2 (result) with a green glass pane named "확인"
        ItemStack initialResult = ItemStack.builder(Material.GREEN_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.text("확인", NamedTextColor.GREEN, TextDecoration.BOLD)
                        .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("현재 입력: " + initialText, NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false)))
                .set(DataComponents.REPAIR_COST, 0)
                .build();
        inventory.setItemStack(2, initialResult);

        // Track the input name
        final String[] lastInput = {initialText};
        final boolean[] closed = {false};

        // Use player eventNode with filter to avoid conflicts with other players
        final net.minestom.server.event.EventListener<net.minestom.server.event.player.PlayerPacketEvent> packetListener = net.minestom.server.event.EventListener.builder(net.minestom.server.event.player.PlayerPacketEvent.class)
                .filter(packetEvent -> packetEvent.getPlayer().equals(player))
                .handler(packetEvent -> {
                    if (closed[0]) return;
                    if (player.getOpenInventory() != inventory) return;
                    if (packetEvent.getPacket() instanceof net.minestom.server.network.packet.client.play.ClientNameItemPacket renamePacket) {
                        String newName = renamePacket.itemName();
                        if (newName == null) return;
                        String sanitized = org.qoneq.minestom.security.SecurityManager.sanitizeInput(newName);
                        lastInput[0] = sanitized;

                        // Update slot 2 (result) with "확인" name and lore showing current input
                        ItemStack result = ItemStack.builder(Material.GREEN_STAINED_GLASS_PANE)
                                .set(DataComponents.CUSTOM_NAME, Component.text("확인", NamedTextColor.GREEN, TextDecoration.BOLD)
                                        .decoration(TextDecoration.ITALIC, false))
                                .set(DataComponents.LORE, List.of(
                                        Component.text("현재 입력: " + sanitized, NamedTextColor.GRAY)
                                                .decoration(TextDecoration.ITALIC, false)))
                                .set(DataComponents.REPAIR_COST, 0)
                                .build();
                        inventory.setItemStack(2, result);
                        // Send WindowProperty to force client to see 0 level cost
                        player.sendPacket(new net.minestom.server.network.packet.server.play.WindowPropertyPacket(inventory.getWindowId(), (short) 0, (short) 0));
                    }
                }).build();

        // Register globally. Player event nodes can miss raw inventory rename packets in some game instances.
        MinecraftServer.getGlobalEventHandler().addListener(packetListener);

        inventory.eventNode().addListener(InventoryPreClickEvent.class, event -> {
            if (closed[0]) return;
            event.setCancelled(true);
            int clickedSlot = event.getSlot();

            // Slot 2 is the result slot
            if (clickedSlot == 2) {
                String finalText = lastInput[0].trim();
                if (finalText.isEmpty()) finalText = initialText;

                final String resultText = finalText;
                closed[0] = true;

                System.out.println("[DEBUG] AnvilInputGUI Confirmed: " + resultText);
                MinecraftServer.getGlobalEventHandler().removeListener(packetListener);

                // Restore level before closing
                player.setLevel(originalLevel);
                
                // Close inventory and callback
                player.closeInventory();
                callback.accept(resultText);
            }
        });

        // Remove listener on inventory close
        inventory.eventNode().addListener(net.minestom.server.event.inventory.InventoryCloseEvent.class, event -> {
            if (!closed[0]) {
                closed[0] = true;
                MinecraftServer.getGlobalEventHandler().removeListener(packetListener);
            }
            // Always ensure level is restored when closed
            player.setLevel(originalLevel);
        });

        player.openInventory(inventory);
        player.sendPacket(new net.minestom.server.network.packet.server.play.WindowPropertyPacket(inventory.getWindowId(), (short) 0, (short) 0));
    }

    /**
     * Open an Anvil GUI with a command template.
     * The %input% placeholder in the command will be replaced with the player's input.
     * Example: "guild create %input%" becomes "guild create MyGuildName"
     *
     * @param player The player to open the GUI for
     * @param title The title of the Anvil GUI
     * @param initialText The initial text shown in the input slot
     * @param commandTemplate The command template with %input% placeholder
     */
    public static void openWithCommandTemplate(Player player, String title, String initialText, String commandTemplate) {
        open(player, title, initialText, (input) -> {
            String sanitizedInput = org.qoneq.minestom.security.SecurityManager.sanitizeInput(input).trim();
            if (sanitizedInput.isEmpty() || sanitizedInput.equals(initialText)) {
                player.sendMessage(Component.text("입력한 이름이 없습니다.", NamedTextColor.RED));
                return;
            }

            String command = commandTemplate.replace("%input%", sanitizedInput);
            System.out.println("[DEBUG] Executing command: " + command);
            net.minestom.server.MinecraftServer.getCommandManager().execute(player, command);
        });
    }
}
