package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.OnlinePlayersGUI;

public class ListCommand extends Command {
    public ListCommand(org.qoneq.minestom.manager.FriendManager friendManager) {
        super("list", "who", "접속자");
        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            OnlinePlayersGUI.openForList(player);
        });
    }
}
