package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.TokenExchangeGUI;

public class ExchangeCommand extends Command {
    public ExchangeCommand(TokenExchangeGUI tokenExchangeGUI) {
        super("exchange", "exchangebox");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                tokenExchangeGUI.open(player);
            } else {
                sender.sendMessage("이 명령어는 플레이어만 사용할 수 있습니다.");
            }
        });
    }
}
