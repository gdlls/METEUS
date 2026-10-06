package kr.meteus.proxy.command;

import com.velocitypowered.api.command.CommandSource;
import com.velocitypowered.api.command.SimpleCommand;
import java.time.Duration;
import java.time.Instant;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.stream.Collectors;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Durations;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/**
 * Console-only rank management (staff ranks are set by the operators from the console, never by
 * players): {@code rank <player>}, {@code rank <player> set <rank> [duration]},
 * {@code rank <player> remove <rank>}.
 */
public final class RankCommand implements SimpleCommand {
    private final MeteusProxy plugin;

    public RankCommand(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    @Override
    public boolean hasPermission(Invocation invocation) {
        return Commands.isConsole(invocation.source());
    }

    @Override
    public void execute(Invocation invocation) {
        CommandSource source = invocation.source();
        String[] args = invocation.arguments();
        if (!Commands.isConsole(source)) {
            plugin.send(source, "rank.console-only");
            return;
        }
        if (args.length == 0 || (args.length > 1 && args.length < 3)) {
            plugin.send(source, "common.usage", Messages.arg("usage", "rank <플레이어> [set <랭크> [기간] | remove <랭크>]"));
            return;
        }
        plugin.players().findByName(args[0]).thenAccept(found -> {
            if (found.isEmpty()) {
                plugin.send(source, "rank.never-joined", Messages.arg("name", args[0]));
                return;
            }
            var target = found.get();
            if (args.length == 1) {
                show(source, target.uuid(), target.name());
                return;
            }
            Optional<Rank> rank = Rank.byId(args[2]);
            if (rank.isEmpty() || rank.get() == Rank.DEFAULT) {
                plugin.send(source, "rank.unknown", Messages.arg("rank", args[2]), Messages.arg("ranks",
                    Arrays.stream(Rank.values()).filter(r -> r != Rank.DEFAULT).map(Rank::id).collect(Collectors.joining(", "))));
                return;
            }
            switch (args[1].toLowerCase(Locale.ROOT)) {
                case "set" -> {
                    Instant expires = null;
                    if (args.length > 3) {
                        try {
                            Duration d = Durations.parse(args[3]);
                            expires = d == null ? null : Instant.now().plus(d);
                        } catch (IllegalArgumentException e) {
                            plugin.send(source, "punish.bad-duration");
                            return;
                        }
                    }
                    Instant until = expires;
                    plugin.players().grantRank(target.uuid(), rank.get(), "console", null, until).thenRun(() -> {
                        plugin.send(source, "rank.set", Messages.arg("name", target.name()), Messages.styled("rank", label(rank.get())),
                            Messages.arg("remaining", MeteusProxy.remaining(until)));
                        changed(target.uuid());
                    });
                }
                case "remove" -> plugin.players().revokeRank(target.uuid(), rank.get(), null).thenAccept(removed -> {
                    plugin.send(source, removed ? "rank.removed" : "rank.not-held", Messages.arg("name", target.name()),
                        Messages.styled("rank", label(rank.get())));
                    if (removed) changed(target.uuid());
                });
                default -> plugin.send(source, "common.usage", Messages.arg("usage", "rank <플레이어> [set <랭크> [기간] | remove <랭크>]"));
            }
        }).exceptionally(error -> {
            plugin.logger().warn("rank command failed: {}", error.toString());
            plugin.send(source, "common.storage-unavailable");
            return null;
        });
    }

    private void show(CommandSource source, java.util.UUID uuid, String name) {
        plugin.players().load(uuid).thenAccept(record -> record.ifPresent(r -> {
            String grants = r.ranks().isEmpty() ? "-" : r.ranks().stream()
                .map(g -> g.rank().id() + (g.expiresAt() == null ? "" : " ~" + MeteusProxy.remaining(g.expiresAt())))
                .collect(Collectors.joining(", "));
            plugin.send(source, "rank.show", Messages.arg("name", name), Messages.styled("rank", label(r.rank(Instant.now()))),
                Messages.arg("grants", grants));
        }));
    }

    /** Reloads the proxy's copy and tells the player and every backend. */
    private void changed(java.util.UUID uuid) {
        plugin.proxy().getPlayer(uuid).ifPresent(player -> plugin.profiles().load(uuid).thenAccept(record ->
            plugin.send(player, "rank.changed", Messages.styled("rank", label(record.rank(Instant.now()))))));
        plugin.invalidate("rank", uuid);
    }

    static String label(Rank rank) {
        return rank == Rank.DEFAULT ? "<gray>DEFAULT</gray>" : rank.prefix();
    }

    @Override
    public List<String> suggest(Invocation invocation) {
        String[] args = invocation.arguments();
        if (args.length <= 1) return Commands.onlineNames(plugin.proxy(), args.length == 0 ? "" : args[0]);
        if (args.length == 2) return List.of("set", "remove");
        if (args.length == 3) {
            return Arrays.stream(Rank.values()).filter(r -> r != Rank.DEFAULT).map(Rank::id)
                .filter(id -> id.startsWith(args[2].toLowerCase(Locale.ROOT))).toList();
        }
        return List.of();
    }
}
