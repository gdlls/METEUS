package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.ReportManager;
import org.qoneq.minestom.replay.ReplayConfig;
import org.qoneq.minestom.util.PlayerUtils;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * /report &lt;닉&gt; &lt;사유...&gt; — 마지막 인자로 "N분전" 을 주면 그 시점부터
 * 지금까지를 캡처한다 (예: /report Steve 크리핑 5분전).
 */
public class ReportCommand extends Command {
    private final ReportManager reportManager;
    private final Map<UUID, Long> lastReportMillis = new ConcurrentHashMap<>();

    public ReportCommand(ReportManager reportManager) {
        super("report", "신고");
        this.reportManager = reportManager;

        var targetArg = ArgumentType.String("target")
                .setSuggestionCallback(PlayerUtils::suggestOnlinePlayers);
        var reasonArg = ArgumentType.StringArray("reason");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                player.sendMessage(Component.text(
                        "§c사용법: /report <닉네임> <사유...> [N분전]"));
                player.sendMessage(Component.text(
                        "§7예: §f/report Steve 크리핑 사용 §7(최근 90초 기록)"));
                player.sendMessage(Component.text(
                        "§7예: §f/report Steve 크리핑 의심 3분전 §7(3분 전부터 기록)"));
            }
        });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String targetName = context.get(targetArg);
            String[] reasonParts = context.get(reasonArg);
            if (reasonParts == null || reasonParts.length == 0) {
                player.sendMessage(Component.text("§c사유를 적어주세요."));
                return;
            }

            // 마지막 인자가 "N분전" 패턴이면 시간대 지정
            int windowSeconds = ReplayConfig.DEFAULT_CAPTURE_SECONDS;
            StringBuilder reason = new StringBuilder();
            for (int i = 0; i < reasonParts.length; i++) {
                String part = reasonParts[i];
                if (i == reasonParts.length - 1) {
                    var match = java.util.regex.Pattern.compile("^(\\d+)분전$").matcher(part);
                    if (match.matches()) {
                        int minutes = Integer.parseInt(match.group(1));
                        windowSeconds = Math.min(minutes * 60, ReplayConfig.MAX_CAPTURE_SECONDS);
                        continue;
                    }
                }
                if (reason.length() > 0) reason.append(' ');
                reason.append(part);
            }
            if (reason.length() == 0) {
                player.sendMessage(Component.text("§c사유를 적어주세요."));
                return;
            }

            if (targetName.equalsIgnoreCase(player.getUsername())) {
                player.sendMessage(Component.text("§c자기 자신은 신고할 수 없습니다."));
                return;
            }

            long now = System.currentTimeMillis();
            long cooldownMillis = ReplayConfig.COOLDOWN_SECONDS * 1000L;
            // 쿨다운 맵 정리 (오래된 항목 제거 — 무한 성장 방지)
            lastReportMillis.entrySet().removeIf(entry -> now - entry.getValue() > cooldownMillis);
            long last = lastReportMillis.getOrDefault(player.getUuid(), 0L);
            if (now - last < cooldownMillis) {
                long left = (cooldownMillis - (now - last)) / 1000L + 1;
                player.sendMessage(Component.text("§c신고 쿨다운: §f" + left + "초§c 후에 다시 시도하세요."));
                return;
            }
            lastReportMillis.put(player.getUuid(), now);

            player.sendMessage(Component.text("§7[신고] §f신고를 접수 중입니다..."));

            final int captureWindow = windowSeconds;
            final String finalReason = reason.length() > 255 ? reason.substring(0, 255) : reason.toString();
            if (reason.length() > 255) {
                player.sendMessage(Component.text("§e[알림] §7신고 사유가 너무 길어 255자로 축소되어 접수됩니다."));
            }
            reportManager.resolveTargetUuidAsync(targetName).whenComplete((targetUuid, resolveFailure) -> {
                if (!player.isOnline()) return;
                reportManager.submit(player, targetName, targetUuid, finalReason, captureWindow)
                        .whenComplete((report, failure) -> {
                            if (!player.isOnline()) return;
                            if (failure != null) {
                                player.sendMessage(Component.text("§c[신고] " + failure.getMessage()));
                                return;
                            }
                            player.sendMessage(Component.text(
                                    "§a[신고] §f접수되었습니다. §7(신고번호 #" + report.id() + ", "
                                            + report.durationSeconds() + "초 기록)"));
                            player.sendMessage(Component.text(
                                    "§7신고는 관리자에게 전달되며, 해당 시점의 리플레이가 저장됩니다."));
                        });
            });
        }, targetArg, reasonArg);
    }
}
