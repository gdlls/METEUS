package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.StealthManager;

public class StealthCommand extends Command {
    public StealthCommand(StealthManager stealthManager) {
        super("stealth", "은신", "v");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            stealthManager.toggleStealth(player);
        });
    }
}
