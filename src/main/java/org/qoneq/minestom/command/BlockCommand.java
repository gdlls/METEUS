package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.BlockManager;
import org.qoneq.minestom.manager.PlayerDataManager;

import java.util.UUID;

public class BlockCommand extends Command {
    public BlockCommand(BlockManager blockManager, PlayerDataManager dataManager) {
        super("block", "차단");

        var playerNameArg = ArgumentType.String("playerName")
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            
            String targetName = context.get(playerNameArg);
            
            // Try to find online player first for better experience
            Player onlineTarget = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(targetName);
            
            if (onlineTarget != null) {
                handleBlockToggle(player, onlineTarget.getUuid(), onlineTarget.getUsername(), blockManager);
            } else {
                // If offline, resolve via database
                dataManager.getUuidByName(targetName).whenComplete((uuid, failure) -> {
                    net.minestom.server.MinecraftServer.getSchedulerManager()
                            .scheduleNextTick(() -> {
                                if (!player.isOnline()) return;
                                if (failure != null) {
                                    org.qoneq.minestom.util.SafeLog.warn(
                                            "Failed to resolve blocked player name",
                                            failure);
                                    player.sendMessage(Component.text(
                                            "플레이어 정보를 확인하지 못했습니다. 잠시 후 다시 시도해 주세요.",
                                            NamedTextColor.RED));
                                    return;
                                }
                                if (uuid == null) {
                                    player.sendMessage(Component.text(
                                            "플레이어를 찾을 수 없습니다.",
                                            NamedTextColor.RED));
                                    return;
                                }
                                handleBlockToggle(player, uuid, targetName,
                                        blockManager);
                            });
                });
            }
        }, playerNameArg);

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("사용법: /block <플레이어>", NamedTextColor.RED));
        });
    }

    private void handleBlockToggle(Player player, UUID targetUuid, String targetName, BlockManager blockManager) {
        if (player.getUuid().equals(targetUuid)) {
            player.sendMessage(Component.text("자신을 차단할 수 없습니다.", NamedTextColor.RED));
            return;
        }

        if (blockManager.isBlocked(player.getUuid(), targetUuid)) {
            blockManager.unblock(player, targetUuid);
            player.sendMessage(Component.text(targetName + "님의 차단을 해제했습니다.", NamedTextColor.GREEN));
        } else {
            blockManager.block(player, targetUuid);
            player.sendMessage(Component.text(targetName + "님을 차단했습니다.", NamedTextColor.GREEN));
        }
    }
}
