package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.RankingGUI;

public class RankingCommand extends Command {
    public RankingCommand(RankingGUI rankingGUI) {
        super("ranking", "rankings", "랭킹");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            rankingGUI.open(player);
        });
    }
}