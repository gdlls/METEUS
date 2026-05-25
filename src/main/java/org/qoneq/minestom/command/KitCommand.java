package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.KitSelectorGUI;

public class KitCommand extends Command {
    public KitCommand(KitSelectorGUI kitSelectorGUI) {
        super("kit", "킷", "k");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            kitSelectorGUI.open(player);
        });
    }
}
