package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.NickManager;

public class NickCommand extends Command {
    public NickCommand(NickManager nickManager) {
        super("nick", "nickname", "unnick");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            if (context.getCommandName().equalsIgnoreCase("unnick")) {
                nickManager.clearNickname(player);
                return;
            }

            player.sendMessage(Component.text("/nick <name>", NamedTextColor.YELLOW));
            player.sendMessage(Component.text("/nick off", NamedTextColor.YELLOW));
        });

        var nickArg = ArgumentType.String("nickname");
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;

            String nick = context.get(nickArg);
            if (nick.equalsIgnoreCase("off") || nick.equalsIgnoreCase("reset") || nick.equalsIgnoreCase("clear")) {
                nickManager.clearNickname(player);
                return;
            }

            nickManager.setNickname(player, nick);
        }, nickArg);
    }
}
