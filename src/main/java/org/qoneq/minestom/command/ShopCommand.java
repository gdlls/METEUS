package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.ShopGUI;

public class ShopCommand extends Command {
    public ShopCommand(ShopGUI shopGUI) {
        super("shop", "상점");
        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            shopGUI.open(player);
        });
    }
}
