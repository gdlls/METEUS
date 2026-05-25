package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.AFKManager;

public class AFKCommand extends Command {
    public AFKCommand(AFKManager afkManager) {
        super("afk", "잠수");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            afkManager.toggleAFK(player);
        });
    }
}
