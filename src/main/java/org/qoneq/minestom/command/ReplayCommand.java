package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.minestom.server.command.builder.CommandExecutor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.replay.ReplayPlayback;
import org.qoneq.minestom.replay.ReplayManager;

/**
 * /replay &lt;id&gt; — 해당 신고의 리플레이 재생 (관리자).
 * /replay pause|resume|stop|unfollow
 * /replay speed &lt;n&gt;
 * /replay follow &lt;닉&gt;
 */
public class ReplayCommand extends Command {
    private final ReplayManager replayManager;
    private final OpManager opManager;
    private final PlayerDataManager dataManager;

    public ReplayCommand(ReplayManager replayManager, OpManager opManager, PlayerDataManager dataManager) {
        super("replay", "리플레이");
        this.replayManager = replayManager;
        this.opManager = opManager;
        this.dataManager = dataManager;

        var idArg = ArgumentType.Integer("id");
        var speedArg = ArgumentType.Double("speed");
        var nameArg = ArgumentType.String("player")
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage(Component.text("§c사용법: /replay <id> | pause | resume | speed <n> | follow <닉> | stop"));
                return;
            }
            if (!opManager.hasModeratorPermission(player, dataManager)) {
                player.sendMessage(Component.text("§c운영진 전용 명령어입니다."));
                return;
            }
            player.sendMessage(Component.text("§8[ §f리플레이 명령어 가이드 §8]"));
            player.sendMessage(Component.text("§7- §a/replay <id> §f: 특정 리플레이를 재생합니다."));
            player.sendMessage(Component.text("§7- §a/replay pause|resume §f: 재생을 일시정지하거나 재개합니다."));
            player.sendMessage(Component.text("§7- §a/replay speed <n> §f: 재생 배속을 조절합니다 (0.25 ~ 8.0)."));
            player.sendMessage(Component.text("§7- §a/replay follow <닉네임> §f: 해당 유저 시점을 고정해 따라갑니다."));
            player.sendMessage(Component.text("§7- §a/replay unfollow §f: 시점 고정을 해제합니다."));
            player.sendMessage(Component.text("§7- §a/replay stop §f: 리플레이를 종료하고 로비로 돌아갑니다."));
        });

        // /replay <id> — ReportsCommand 와 달리 파일명 조회가 필요하므로 ReportManager 경유
        addSyntax((sender, context) -> {
            if (!requireStaff(sender)) return;
            int id = context.get(idArg);
            org.qoneq.minestom.manager.ReportManager reportManager =
                    org.qoneq.minestom.Main.getReportManager();
            if (reportManager == null) {
                sender.sendMessage(Component.text("§c신고 시스템이 초기화되지 않았습니다."));
                return;
            }
            reportManager.getReportAsync(id).whenComplete((report, failure) -> {
                if (!(sender instanceof Player player) || !player.isOnline()) return;
                if (failure != null || report == null) {
                    player.sendMessage(Component.text("§c신고 #" + id + " 을(를) 찾을 수 없습니다."));
                    return;
                }
                if (replayManager.isPlaying(player)) {
                    player.sendMessage(Component.text("§c이미 리플레이를 재생 중입니다. §7(/replay stop)"));
                    return;
                }
                replayManager.startPlayback(player, report.replayFile());
            });
        }, idArg);

        // 일시정지/재개/배속/팔로우/팔로우해제/정지/나가기 한글 별칭 포함
        CommandExecutor pauseExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            if (!control(player, "pause")) return;
            ReplayPlayback playback = replayManager.getPlayback(player);
            if (playback != null) playback.pause();
        };
        addSyntax(pauseExec, ArgumentType.Literal("pause"));
        addSyntax(pauseExec, ArgumentType.Literal("일시정지"));

        CommandExecutor resumeExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            if (!control(player, "resume")) return;
            ReplayPlayback playback = replayManager.getPlayback(player);
            if (playback != null) playback.resume();
        };
        addSyntax(resumeExec, ArgumentType.Literal("resume"));
        addSyntax(resumeExec, ArgumentType.Literal("재개"));

        CommandExecutor speedExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            if (!control(player, "speed")) return;
            double speed = context.get(speedArg);
            ReplayPlayback playback = replayManager.getPlayback(player);
            if (playback != null) playback.setSpeed(speed);
        };
        addSyntax(speedExec, ArgumentType.Literal("speed"), speedArg);
        addSyntax(speedExec, ArgumentType.Literal("배속"), speedArg);

        CommandExecutor followExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            if (!control(player, "follow")) return;
            String name = context.get(nameArg);
            ReplayPlayback playback = replayManager.getPlayback(player);
            if (playback != null) playback.follow(name);
        };
        addSyntax(followExec, ArgumentType.Literal("follow"), nameArg);
        addSyntax(followExec, ArgumentType.Literal("팔로우"), nameArg);

        CommandExecutor unfollowExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            if (!control(player, "unfollow")) return;
            ReplayPlayback playback = replayManager.getPlayback(player);
            if (playback != null) playback.unfollow();
        };
        addSyntax(unfollowExec, ArgumentType.Literal("unfollow"));
        addSyntax(unfollowExec, ArgumentType.Literal("팔로우해제"));

        CommandExecutor stopExec = (sender, context) -> {
            if (!requireStaff(sender)) return;
            if (!(sender instanceof Player player)) return;
            replayManager.stopPlayback(player);
        };
        addSyntax(stopExec, ArgumentType.Literal("stop"));
        addSyntax(stopExec, ArgumentType.Literal("정지"));

        addSyntax(stopExec, ArgumentType.Literal("leave"));
        addSyntax(stopExec, ArgumentType.Literal("나가기"));
    }

    private boolean requireStaff(net.minestom.server.command.CommandSender sender) {
        if (!(sender instanceof Player player)) {
            sender.sendMessage(Component.text("§c플레이어 전용 명령어입니다."));
            return false;
        }
        if (!opManager.hasModeratorPermission(player, dataManager)) {
            player.sendMessage(Component.text("§c운영진 전용 명령어입니다."));
            return false;
        }
        return true;
    }

    private boolean control(Player player, String action) {
        ReplayPlayback playback = replayManager.getPlayback(player);
        if (playback == null) {
            player.sendMessage(Component.text("§c현재 재생 중인 리플레이가 없습니다. §7(/reports 로 신고 목록을 확인하세요)"));
            return false;
        }
        return true;
    }
}
