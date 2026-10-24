package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.function.BiConsumer;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.data.SocialRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/** /friend, /block and /unblock. */
public final class FriendCommands {
    private static final List<String> SUBCOMMANDS = List.of("add", "accept", "deny", "remove", "list", "requests");
    private final MeteusProxy plugin;

    public FriendCommands(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    public SimpleCommand friend() {
        return new SimpleCommand() {
            @Override
            public void execute(Invocation invocation) {
                if (!(invocation.source() instanceof Player player)) {
                    plugin.send(invocation.source(), "common.player-only");
                    return;
                }
                String[] args = invocation.arguments();
                String sub = args.length == 0 ? "list" : args[0].toLowerCase(Locale.ROOT);
                switch (sub) {
                    case "list" -> list(player);
                    case "requests" -> requests(player);
                    case "add", "accept", "deny", "remove" -> {
                        if (args.length < 2) {
                            plugin.send(player, "common.usage", Messages.arg("usage", "/friend " + sub + " <플레이어>"));
                            return;
                        }
                        withTarget(player, args[1], switch (sub) {
                            case "add" -> FriendCommands.this::add;
                            case "accept" -> FriendCommands.this::accept;
                            case "deny" -> FriendCommands.this::deny;
                            default -> FriendCommands.this::remove;
                        });
                    }
                    default -> plugin.send(player, "common.usage",
                        Messages.arg("usage", "/friend <add|accept|deny|remove|list|requests> [플레이어]"));
                }
            }

            @Override
            public List<String> suggest(Invocation invocation) {
                String[] args = invocation.arguments();
                if (args.length <= 1) {
                    String prefix = args.length == 0 ? "" : args[0].toLowerCase(Locale.ROOT);
                    return SUBCOMMANDS.stream().filter(s -> s.startsWith(prefix)).toList();
                }
                return args.length == 2 ? Commands.onlineNames(plugin.proxy(), args[1]) : List.of();
            }
        };
    }

    public SimpleCommand block() {
        return invocation -> {
            if (!(invocation.source() instanceof Player player)) return;
            if (invocation.arguments().length < 1) {
                plugin.send(player, "common.usage", Messages.arg("usage", "/block <플레이어>"));
                return;
            }
            withTarget(player, invocation.arguments()[0], (me, target) -> {
                if (target.uuid().equals(me.getUniqueId())) {
                    plugin.send(me, "block.self");
                    return;
                }
                plugin.social().block(me.getUniqueId(), target.uuid()).thenAccept(done -> {
                    if (done) {
                        plugin.profiles().load(me.getUniqueId());
                        plugin.invalidate("block", me.getUniqueId());
                    }
                    plugin.send(me, done ? "block.done" : "block.already", Messages.arg("name", target.name()));
                }).exceptionally(fail(me));
            });
        };
    }

    public SimpleCommand unblock() {
        return invocation -> {
            if (!(invocation.source() instanceof Player player)) return;
            if (invocation.arguments().length < 1) {
                plugin.send(player, "common.usage", Messages.arg("usage", "/unblock <플레이어>"));
                return;
            }
            withTarget(player, invocation.arguments()[0], (me, target) ->
                plugin.social().unblock(me.getUniqueId(), target.uuid()).thenAccept(done -> {
                    if (done) {
                        plugin.profiles().load(me.getUniqueId());
                        plugin.invalidate("block", me.getUniqueId());
                    }
                    plugin.send(me, done ? "block.undone" : "block.not-blocked", Messages.arg("name", target.name()));
                }).exceptionally(fail(me)));
        };
    }

    private void withTarget(Player player, String name, BiConsumer<Player, PlayerRepository.NameEntry> action) {
        plugin.resolve(name).thenAccept(found -> found.ifPresentOrElse(t -> action.accept(player, t),
            () -> plugin.send(player, "common.player-not-found"))).exceptionally(fail(player));
    }

    private void add(Player me, PlayerRepository.NameEntry target) {
        if (target.uuid().equals(me.getUniqueId())) {
            plugin.send(me, "friend.self");
            return;
        }
        Optional<Player> online = plugin.proxy().getPlayer(target.uuid());
        boolean refuses = online.flatMap(p -> plugin.profiles().get(p.getUniqueId()))
            .map(r -> r.settings().audience(PlayerSettings.Key.FRIEND_REQUESTS) == PlayerSettings.Audience.NONE).orElse(false);
        if (refuses) {
            plugin.send(me, "friend.disabled", Messages.arg("name", target.name()));
            return;
        }
        int max = plugin.profiles().rank(me.getUniqueId()).maxFriends();
        plugin.social().friends(me.getUniqueId()).thenCompose(list -> {
            if (list.size() >= max) {
                plugin.send(me, "friend.limit", Messages.arg("max", max));
                return CompletableFuture.completedFuture(null);
            }
            return plugin.social().request(me.getUniqueId(), target.uuid()).thenAccept(result -> {
                switch (result) {
                    case SENT -> {
                        plugin.send(me, "friend.sent", Messages.arg("name", target.name()));
                        online.ifPresent(p -> plugin.send(p, "friend.received", Messages.arg("name", me.getUsername()),
                            Messages.click("accept", "/friend accept " + me.getUsername()), Messages.click("deny", "/friend deny " + me.getUsername())));
                    }
                    case ALREADY_FRIENDS -> plugin.send(me, "friend.already");
                    case ALREADY_SENT -> plugin.send(me, "friend.already-sent");
                    case BLOCKED -> plugin.send(me, "friend.blocked");
                    case ACCEPTED_THEIRS -> {
                        plugin.send(me, "friend.accepted", Messages.arg("name", target.name()));
                        online.ifPresent(p -> plugin.send(p, "friend.accepted", Messages.arg("name", me.getUsername())));
                    }
                }
            });
        }).exceptionally(fail(me));
    }

    private void accept(Player me, PlayerRepository.NameEntry target) {
        plugin.social().accept(me.getUniqueId(), target.uuid()).thenAccept(ok -> {
            if (!ok) {
                plugin.send(me, "friend.no-request", Messages.arg("name", target.name()));
                return;
            }
            plugin.send(me, "friend.accepted", Messages.arg("name", target.name()));
            plugin.proxy().getPlayer(target.uuid()).ifPresent(p -> plugin.send(p, "friend.accepted", Messages.arg("name", me.getUsername())));
        }).exceptionally(fail(me));
    }

    private void deny(Player me, PlayerRepository.NameEntry target) {
        plugin.social().deny(me.getUniqueId(), target.uuid()).thenAccept(ok ->
            plugin.send(me, ok ? "friend.denied" : "friend.no-request", Messages.arg("name", target.name()))).exceptionally(fail(me));
    }

    private void remove(Player me, PlayerRepository.NameEntry target) {
        plugin.social().remove(me.getUniqueId(), target.uuid()).thenAccept(ok ->
            plugin.send(me, ok ? "friend.removed" : "friend.not-friends", Messages.arg("name", target.name()))).exceptionally(fail(me));
    }

    private void list(Player me) {
        plugin.social().friends(me.getUniqueId()).thenAccept(friends -> {
            plugin.send(me, "friend.list.header", Messages.arg("count", friends.size()));
            if (friends.isEmpty()) {
                plugin.send(me, "friend.list.empty");
                return;
            }
            // Online friends first, then offline, each by name.
            friends.stream().sorted((a, b) -> Boolean.compare(online(b.uuid()).isPresent(), online(a.uuid()).isPresent()))
                .forEach(f -> online(f.uuid()).ifPresentOrElse(
                    p -> plugin.send(me, "friend.list.online", Messages.arg("name", f.name()),
                        Messages.arg("server", p.getCurrentServer().map(s -> s.getServerInfo().getName()).orElse("-"))),
                    () -> plugin.send(me, "friend.list.offline", Messages.arg("name", f.name()))));
        }).exceptionally(fail(me));
    }

    private void requests(Player me) {
        plugin.social().incomingRequests(me.getUniqueId()).thenAccept(list -> {
            if (list.isEmpty()) {
                plugin.send(me, "friend.requests.empty");
                return;
            }
            plugin.send(me, "friend.requests.header", Messages.arg("count", list.size()));
            for (SocialRepository.Friend f : list) {
                plugin.send(me, "friend.requests.entry", Messages.arg("name", f.name()),
                    Messages.click("accept", "/friend accept " + f.name()), Messages.click("deny", "/friend deny " + f.name()));
            }
        }).exceptionally(fail(me));
    }

    private Optional<Player> online(UUID uuid) {
        return plugin.proxy().getPlayer(uuid);
    }

    private <T> java.util.function.Function<Throwable, T> fail(Player player) {
        return error -> {
            plugin.logger().warn("friend command failed: {}", error.toString());
            plugin.send(player, "common.storage-unavailable");
            return null;
        };
    }
}
