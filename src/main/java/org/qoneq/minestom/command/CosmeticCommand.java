package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.CosmeticMenuGUI;
import org.qoneq.minestom.manager.CosmeticManager;

public class CosmeticCommand extends Command {
    public CosmeticCommand(CosmeticManager cosmeticManager, CosmeticMenuGUI cosmeticMenuGUI) {
        super("cosmetic", "cosmetics", "치장", "치장품", "c");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            cosmeticMenuGUI.open(player);
        });
    }
}