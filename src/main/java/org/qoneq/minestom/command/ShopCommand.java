package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.ShopGUI;

import org.qoneq.minestom.gui.RankShopGUI;
import net.minestom.server.command.builder.arguments.ArgumentType;

public class ShopCommand extends Command {
    public ShopCommand(ShopGUI shopGUI, RankShopGUI rankShopGUI) {
        super("shop", "상점");
        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            shopGUI.open(player);
        });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            rankShopGUI.open(player);
        }, ArgumentType.Literal("rank"));
    }
}
