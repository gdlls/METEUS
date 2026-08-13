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
        // O(N) → O(1). PlayerIndex는 join/quit 시 map 갱신.
        if (username == null || username.isBlank()) return null;
        Player indexed = PlayerIndex.byName(username);
        if (indexed != null && indexed.isOnline()) return indexed;
        return null;
    }

    public static CompletableFuture<Void> teleportOrSetInstance(Entity entity, Instance instance, Pos pos) {
        return instance.loadChunk(pos).thenCompose(chunk -> {
            final CompletableFuture<Void> movement;
            if (entity.getInstance() != instance) {
                movement = entity.setInstance(instance, pos);
            } else {
                movement = entity.teleport(pos);
            }
            if (movement == null) {
                return CompletableFuture.failedFuture(
                        new IllegalStateException("Entity instance change was cancelled"));
            }
            return completeOnServerThread(movement);
        });
    }

    /**
     * Mirrors a Minestom asynchronous entity operation, but completes the
     * returned future on the global tick scheduler. This keeps callers from
     * mutating players on a chunk-loader virtual thread.
     */
    public static CompletableFuture<Void> completeOnServerThread(
            CompletableFuture<Void> operation) {
        if (operation == null) {
            return CompletableFuture.failedFuture(
                    new IllegalStateException("Entity operation was cancelled"));
        }
        CompletableFuture<Void> synchronizedCompletion =
                new CompletableFuture<>();
        operation.whenComplete((ignored, failure) ->
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                    if (failure == null) {
                        synchronizedCompletion.complete(null);
                    } else {
                        synchronizedCompletion.completeExceptionally(failure);
                    }
                }));
        return synchronizedCompletion;
    }

    public static void clearEquipment(Player player) {
        EquipmentSlot[] playerSlots = {
                EquipmentSlot.MAIN_HAND,
                EquipmentSlot.OFF_HAND,
                EquipmentSlot.HELMET,
                EquipmentSlot.CHESTPLATE,
                EquipmentSlot.LEGGINGS,
                EquipmentSlot.BOOTS
        };
        for (EquipmentSlot slot : playerSlots) {
            ItemStack oldStack = player.getEquipment(slot);
            if (!oldStack.isAir()) {
                player.updateEquipmentAttributes(oldStack, ItemStack.AIR, slot);
            }
            player.setEquipment(slot, ItemStack.AIR);
        }
    }

    public static void suggestOnlinePlayers(net.minestom.server.command.CommandSender sender,
                                            net.minestom.server.command.builder.CommandContext context,
                                            net.minestom.server.command.builder.suggestion.Suggestion suggestion) {
        String input = suggestion.getInput();
        // 플레이어당 toLowerCase() 할당을 피하기 위해 대소문자 무시 비교는
        // regionMatches 로 처리한다 (플레이어 수만큼의 String 객체 생성 제거).
        String prefix = (input == null || input.isBlank()) ? null : input;
        int prefixLength = prefix == null ? 0 : prefix.length();
        for (Player p : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            String name = p.getUsername();
            if (prefix == null
                    || name.regionMatches(true, 0, prefix, 0, prefixLength)) {
                suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry(name));
            }
        }
    }
}
