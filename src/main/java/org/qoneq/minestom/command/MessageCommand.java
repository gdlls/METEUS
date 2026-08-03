package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.MessageManager;
import org.qoneq.minestom.util.PlayerUtils;

/**
 * Private (whisper) messaging.
 *
 * <p>Aliases (all take {@code <player> <message...>}):
 * <ul>
 *   <li>{@code /m} — primary (m = message)</li>
 *   <li>{@code /w} — whisper alias</li>
 *   <li>{@code /msg} / {@code /tell} / {@code /whisper} — long forms</li>
 * </ul>
 *
 * <p>{@code /r} and {@code /reply} live in {@link ReplyCommand} because they have
 * a different signature (no target).
 */
public class MessageCommand extends Command {

    public MessageCommand(MessageManager messageManager) {
        super("message", "m", "w", "whisper", "tell", "msg", "귓속말");

        // Restrict to players only — there's no meaningful target for the console here.
        setCondition((sender, commandString) -> sender instanceof Player);

        var playerArg = ArgumentType.Word("player")
                .setSuggestionCallback(PlayerUtils::suggestOnlinePlayers);
        var messageArg = ArgumentType.StringArray("message");

        // /m <player> <message...>
        addSyntax((sender, context) -> {
            Player player = (Player) sender;
            String targetName = context.get(playerArg);
            String message = String.join(" ", context.get(messageArg));

            Player target = PlayerUtils.getOnlinePlayerByUsername(targetName);
            if (target == null) {
                player.sendMessage(Component.text("§c플레이어 '" + targetName + "'을(를) 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }

            messageManager.sendPrivateMessage(player, target, message);
        }, playerArg, messageArg);

        // No-arg help
        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            player.sendMessage(Component.text("§e=== 개인 메시지 ==="));
            player.sendMessage(Component.text("§f/m <플레이어> <메시지> §7- 쪽지 보내기"));
            player.sendMessage(Component.text("§f/w <플레이어> <메시지> §7- /m의 단축 명령어"));
            player.sendMessage(Component.text("§f/r <메시지> §7- 가장 최근에 받은 쪽지에 답장 (ReplyCommand)"));
        });
    }
}
