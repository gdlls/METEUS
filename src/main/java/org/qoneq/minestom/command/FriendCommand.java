package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import net.minestom.server.utils.entity.EntityFinder;
import org.qoneq.minestom.manager.FriendManager;

import java.util.UUID;

import org.qoneq.minestom.gui.FriendGUI;

public class FriendCommand extends Command {
    public FriendCommand(FriendManager friendManager, FriendGUI friendGUI) {
        super("friend", "친구", "f");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                friendGUI.open(player);
            }
        });

        var playerArg = ArgumentType.Word("player").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        addSubcommand(new Command("list", "목록") {
            {
                setDefaultExecutor((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;
                    player.sendMessage(Component.text("--- 친구 목록 ---", NamedTextColor.AQUA));
                    for (UUID friendUuid : friendManager.getFriends(player.getUuid())) {
                        player.sendMessage(Component.text("- " + friendUuid, NamedTextColor.WHITE));
                    }
                });
            }
        });

        addSubcommand(new Command("add", "추가") {
            {
                addSyntax((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;
                    String targetName = context.get(playerArg);
                    Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);
                    if (target == null) {
                        player.sendMessage(Component.text("플레이어가 온라인이 아닙니다.", NamedTextColor.RED));
                        return;
                    }
                    if (target.equals(player)) {
                        player.sendMessage(Component.text("자기 자신에게는 요청을 보낼 수 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    friendManager.sendRequest(player, target);
                }, playerArg);
            }
        });

        addSubcommand(new Command("accept", "수락") {
            {
                addSyntax((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;
                    String targetName = context.get(playerArg);
                    Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);

                    UUID targetUuid;
                    if (target != null) {
                        targetUuid = target.getUuid();
                    } else {
                        // 오프라인 플레이어의 경우 이름을 통해 UUID를 찾아야 함 (현재는 온라인만 우선 지원)
                        player.sendMessage(Component.text("플레이어가 온라인이 아닙니다.", NamedTextColor.RED));
                        return;
                    }

                    if (friendManager.getIncomingRequests(player.getUuid()).contains(targetUuid)) {
                        friendManager.acceptRequest(player, targetUuid);
                    } else {
                        player.sendMessage(Component.text("받은 요청이 없습니다.", NamedTextColor.RED));
                    }
                }, playerArg);
            }
        });

        addSubcommand(new Command("deny", "거절") {
            {
                addSyntax((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;
                    String targetName = context.get(playerArg);
                    Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);

                    UUID targetUuid;
                    if (target != null) {
                        targetUuid = target.getUuid();
                    } else {
                        player.sendMessage(Component.text("플레이어가 온라인이 아닙니다.", NamedTextColor.RED));
                        return;
                    }

                    if (friendManager.getIncomingRequests(player.getUuid()).contains(targetUuid)) {
                        friendManager.denyRequest(player, targetUuid);
                    } else {
                        player.sendMessage(Component.text("받은 요청이 없습니다.", NamedTextColor.RED));
                    }
                }, playerArg);
            }
        });

        addSubcommand(new Command("remove", "삭제") {
            {
                addSyntax((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;
                    String targetName = context.get(playerArg);
                    Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetName);

                    if (target == null) {
                        player.sendMessage(Component.text("플레이어가 온라인이 아닙니다.", NamedTextColor.RED));
                        return;
                    }

                    if (friendManager.areFriends(player.getUuid(), target.getUuid())) {
                        friendManager.removeFriend(player.getUuid(), target.getUuid());
                        player.sendMessage(
                                Component.text(target.getUsername() + "님을 친구 목록에서 삭제했습니다.", NamedTextColor.RED));
                    } else {
                        player.sendMessage(Component.text("친구 상태가 아닙니다.", NamedTextColor.RED));
                    }
                }, playerArg);
            }
        });
    }
}
