package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.RankShopGUI;

public class RankShopCommand extends Command {
    public RankShopCommand(RankShopGUI rankShopGUI) {
        super("rankshop", "랭크상점");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("플레이어만 사용 가능합니다.");
                return;
            }
            rankShopGUI.open(player);
        });
    }
}
