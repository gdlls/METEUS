package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;
import kr.meteus.common.data.ReportRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/**
 * /report &lt;player&gt; &lt;reason&gt; for everyone (the network's report, also used by game report items),
 * /reports [accept|reject &lt;id&gt;] for staff. A new report is shown to every staff member online.
 */
public final class ReportCommands {
    private static final DateTimeFormatter TIME = DateTimeFormatter.ofPattern("MM-dd HH:mm").withZone(ZoneId.of("Asia/Seoul"));
    private static final int FLOOD_SECONDS = 60;
    private static final int FLOOD_MAX = 3;

    private final MeteusProxy plugin;
    private final ReportRepository reports;

    public ReportCommands(MeteusProxy plugin, ReportRepository reports) {
        this.plugin = plugin;
        this.reports = reports;
    }

    public SimpleCommand report() {
        return new SimpleCommand() {
            @Override
            public boolean hasPermission(Invocation invocation) {
                return invocation.source() instanceof Player;
            }

            @Override
            public void execute(Invocation invocation) {
                Player reporter = (Player) invocation.source();
                String[] args = invocation.arguments();
                if (args.length < 2) {
                    plugin.send(reporter, "common.usage", Messages.arg("usage", "report <플레이어> <사유>"));
                    return;
                }
                String reason = String.join(" ", Arrays.copyOfRange(args, 1, args.length));
                if (reason.length() > 200) reason = reason.substring(0, 200);
                String why = reason;
                String server = reporter.getCurrentServer().map(s -> s.getServerInfo().getName()).orElse("-");
                plugin.resolve(args[0]).thenCompose(found -> {
                    if (found.isEmpty()) {
                        plugin.send(reporter, "common.player-not-found");
                        return java.util.concurrent.CompletableFuture.completedFuture(null);
                    }
                    var target = found.get();
                    if (target.uuid().equals(reporter.getUniqueId())) {
                        plugin.send(reporter, "report.self");
                        return java.util.concurrent.CompletableFuture.completedFuture(null);
                    }
                    return reports.recent(reporter.getUniqueId(), FLOOD_SECONDS).thenCompose(n -> {
                        if (n >= FLOOD_MAX) {
                            plugin.send(reporter, "report.too-many");
                            return java.util.concurrent.CompletableFuture.completedFuture(null);
                        }
                        return reports.file(reporter.getUniqueId(), target.uuid(), why, server).thenAccept(id -> {
                            plugin.send(reporter, "report.filed", Messages.arg("name", target.name()));
                            for (Player staff : plugin.proxy().getAllPlayers()) {
                                if (!plugin.profiles().rank(staff.getUniqueId()).isStaff()) continue;
                                plugin.send(staff, "report.staff", Messages.arg("id", id), Messages.arg("reporter", reporter.getUsername()),
                                    Messages.arg("target", target.name()), Messages.arg("reason", why), Messages.arg("server", server),
                                    Messages.click("accept", "/reports accept " + id), Messages.click("reject", "/reports reject " + id));
                            }
                        });
                    });
                }).exceptionally(error -> {
                    plugin.logger().warn("report failed: {}", error.toString());
                    plugin.send(reporter, "common.storage-unavailable");
                    return null;
                });
            }

            @Override
            public List<String> suggest(Invocation invocation) {
                String[] args = invocation.arguments();
                return args.length <= 1 ? Commands.onlineNames(plugin.proxy(), args.length == 0 ? "" : args[0]) : List.of();
            }
        };
    }

    public SimpleCommand reports() {
        return new SimpleCommand() {
            @Override
            public boolean hasPermission(Invocation invocation) {
                return Commands.isStaff(plugin, invocation.source());
            }

            @Override
            public void execute(Invocation invocation) {
                var source = invocation.source();
                String[] args = invocation.arguments();
                if (args.length >= 2 && (args[0].equalsIgnoreCase("accept") || args[0].equalsIgnoreCase("reject"))) {
                    long id;
                    try {
                        id = Long.parseLong(args[1]);
                    } catch (NumberFormatException e) {
                        plugin.send(source, "common.usage", Messages.arg("usage", "reports [accept|reject <번호>]"));
                        return;
                    }
                    boolean accept = args[0].equalsIgnoreCase("accept");
                    UUID staff = source instanceof Player p ? p.getUniqueId() : null;
                    reports.handle(id, accept, staff).thenAccept(ok -> plugin.send(source, ok ? (accept ? "report.accepted" : "report.rejected") : "report.not-open",
                        Messages.arg("id", id))).exceptionally(error -> {
                            plugin.send(source, "common.storage-unavailable");
                            return null;
                        });
                    return;
                }
                reports.open(10).thenAccept(list -> {
                    if (list.isEmpty()) {
                        plugin.send(source, "report.none");
                        return;
                    }
                    plugin.send(source, "report.list-header", Messages.arg("count", list.size()));
                    for (ReportRepository.Report r : list) {
                        plugin.send(source, "report.list-line", Messages.arg("id", r.id()), Messages.arg("time", TIME.format(r.createdAt())),
                            Messages.arg("reporter", r.reporterName()), Messages.arg("target", r.targetName()), Messages.arg("reason", r.reason()),
                            Messages.arg("server", r.server()));
                    }
                }).exceptionally(error -> {
                    plugin.send(source, "common.storage-unavailable");
                    return null;
                });
            }
        };
    }
}
