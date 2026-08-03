package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.MessageManager;

/**
 * Reply to the most recent inbound private message.
 *
 * <p>Usage: {@code /r <message...>} or {@code /reply <message...>}.
 * Resolves the recipient from {@link MessageManager}'s last-inbound map.
 */
public class ReplyCommand extends Command {

    public ReplyCommand(MessageManager messageManager) {
        super("reply", "r", "답장");

        setCondition((sender, commandString) -> sender instanceof Player);

        var messageArg = ArgumentType.StringArray("message");

        addSyntax((sender, context) -> {
            Player player = (Player) sender;
            String message = String.join(" ", context.get(messageArg));
            messageManager.reply(player, message);
        }, messageArg);

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            player.sendMessage(Component.text("§c사용법: §f/r <메시지>", NamedTextColor.RED));
        });
    }
}
