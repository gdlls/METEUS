package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.ReportsGUI;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.ReportManager;
import org.qoneq.minestom.model.Report;
import org.qoneq.minestom.replay.ReplayManager;

/**
 * /reports — 신고 목록 GUI (관리자).
 * /reports &lt;id&gt; — 해당 신고의 리플레이를 바로 재생.
 */
public class ReportsCommand extends Command {
    public ReportsCommand(ReportsGUI reportsGUI, ReportManager reportManager, ReplayManager replayManager,
            OpManager opManager, PlayerDataManager dataManager) {
        super("reports", "신고목록", "신고관리");

        var idArg = ArgumentType.Integer("id");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage(Component.text("§c/reports 는 게임 내 운영진 전용 명령어입니다."));
                return;
            }
            if (!opManager.hasModeratorPermission(player, dataManager)) {
                player.sendMessage(Component.text("§c운영진 전용 명령어입니다."));
                return;
            }
            reportsGUI.open(player);
        });

        addSyntax((sender, context) -> {
            int id = context.get(idArg);
            if (!(sender instanceof Player player)) {
                sender.sendMessage(Component.text("§c플레이어 전용 명령어입니다."));
                return;
            }
            if (!opManager.hasModeratorPermission(player, dataManager)) {
                player.sendMessage(Component.text("§c운영진 전용 명령어입니다."));
                return;
            }
            reportManager.getReportAsync(id).whenComplete((report, failure) -> {
                if (!player.isOnline()) return;
                if (failure != null || report == null) {
                    player.sendMessage(Component.text("§c신고 #" + id + " 을(를) 찾을 수 없습니다."));
                    return;
                }
                startReplay(player, report, replayManager);
            });
        }, idArg);
    }

    static void startReplay(Player player, Report report, ReplayManager replayManager) {
        if (replayManager.isPlaying(player)) {
            player.sendMessage(Component.text("§c이미 리플레이를 재생 중입니다. §7(/replay stop)"));
            return;
        }
        replayManager.startPlayback(player, report.replayFile());
    }
}
