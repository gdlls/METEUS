package org.qoneq.minestom.util;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.Entity;
import net.minestom.server.instance.Instance;
import net.minestom.server.item.ItemStack;
import net.minestom.server.coordinate.Pos;
import java.util.concurrent.CompletableFuture;

public final class PlayerUtils {
    private PlayerUtils() {}

    public static Player getOnlinePlayerByUsername(String username) {
        if (username == null || username.isBlank()) return null;
        return MinecraftServer.getConnectionManager().getOnlinePlayers().stream()
                .filter(p -> p.getUsername().equalsIgnoreCase(username))
                .findFirst()
                .orElse(null);
    }

    public static CompletableFuture<Void> teleportOrSetInstance(Entity entity, Instance instance, Pos pos) {
        if (entity.getInstance() != instance) {
            return entity.setInstance(instance, pos);
        } else {
            return entity.teleport(pos);
        }
    }

    public static void clearEquipment(Player player) {
        player.setEquipment(EquipmentSlot.HELMET, ItemStack.AIR);
        player.setEquipment(EquipmentSlot.CHESTPLATE, ItemStack.AIR);
        player.setEquipment(EquipmentSlot.LEGGINGS, ItemStack.AIR);
        player.setEquipment(EquipmentSlot.BOOTS, ItemStack.AIR);
        player.setEquipment(EquipmentSlot.MAIN_HAND, ItemStack.AIR);
        player.setEquipment(EquipmentSlot.OFF_HAND, ItemStack.AIR);
    }

    public static void suggestOnlinePlayers(net.minestom.server.command.CommandSender sender,
                                            net.minestom.server.command.builder.CommandContext context,
                                            net.minestom.server.command.builder.suggestion.Suggestion suggestion) {
        String input = suggestion.getInput();
        for (Player p : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            String name = p.getUsername();
            if (input == null || input.isBlank() || name.toLowerCase().startsWith(input.toLowerCase())) {
                suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry(name));
            }
        }
    }
}
