package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.MatchResultGUI;

/** {@code /matchresult} (aliases {@code /lastmatch}, {@code /mr}) — opens the last match result. */
public class MatchResultCommand extends Command {
    public MatchResultCommand(MatchResultGUI matchResultGUI) {
        super("matchresult", "lastmatch", "mr", "경기결과");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("§c이 명령어는 플레이어만 사용할 수 있습니다.");
                return;
            }
            matchResultGUI.openSummary(player);
        });
    }
}
