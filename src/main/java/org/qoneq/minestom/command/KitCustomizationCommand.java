package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.KitCustomizationManager;
import org.qoneq.minestom.gui.KitCustomizationGUI;

public class KitCustomizationCommand extends Command {
    public KitCustomizationCommand(KitCustomizationManager manager) {
        super("kitcustom", "킷커스텀");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            KitCustomizationGUI.open(player, manager);
        });
    }
}