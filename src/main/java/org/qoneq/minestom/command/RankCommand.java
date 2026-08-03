package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.RankingGUI;
import org.qoneq.minestom.gui.RankShopGUI;

public class RankCommand extends Command {
    public RankCommand(RankingGUI rankingGUI, RankShopGUI rankShopGUI) {
        super("rank", "랭크");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            // By default, open ranking GUI, or send help message. Let's open ranking GUI.
            rankingGUI.open(player);
        });

        // /rank list
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            rankingGUI.open(player);
        }, ArgumentType.Literal("list"));

        // /rank shop
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            rankShopGUI.open(player);
        }, ArgumentType.Literal("shop"));
    }
}
