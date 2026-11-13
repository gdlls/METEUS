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
    private static final List<String> SUBCOMMANDS = List.of("add", "accept", "deny", "cancel", "remove", "list", "requests",
        "block", "unblock", "menu", "help");

    /**
     * Sub-command names with the Korean and short aliases of the PvP server (the network's friend
     * commands follow the PvP server).
     */
    private static final java.util.Map<String, String> ALIASES = aliases(
        "add", "추가 request 요청",
        "accept", "수락 a 승낙",
        "deny", "거절 reject d",
        "cancel", "취소",
        "remove", "삭제 delete del",
        "list", "목록",
        "requests", "요청목록 받은요청",
        "block", "차단",
        "unblock", "해제 차단해제",
        "menu", "메뉴 gui",
        "help", "도움말 ? 명령어");

    static java.util.Map<String, String> aliases(String... pairs) {
        java.util.Map<String, String> map = new java.util.HashMap<>();
        for (int i = 0; i < pairs.length; i += 2) {
            map.put(pairs[i], pairs[i]);
            for (String alias : pairs[i + 1].split(" ")) map.put(alias, pairs[i]);
        }
        return java.util.Map.copyOf(map);
    }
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
                if (args.length == 0) {
                    plugin.openScreen(player, "friends"); // the server's friend menu (a chat list where there is none)
                    return;
                }
                String typed = args[0].toLowerCase(Locale.ROOT);
                String sub = ALIASES.get(typed);
                if (sub == null) {
                    // "/friend Name" adds that player, as on the PvP server.
                    if (args.length == 1 && typed.length() >= 3) {
                        withTarget(player, args[0], FriendCommands.this::add);
                        return;
                    }
                    plugin.send(player, "friend.help");
                    return;
                }
                switch (sub) {
                    case "list" -> list(player);
                    case "requests" -> requests(player);
                    case "menu" -> plugin.openScreen(player, "friends");
                    case "help" -> plugin.send(player, "friend.help");
                    case "accept" -> {
                        if (args.length >= 2) withTarget(player, args[1], FriendCommands.this::accept);
                        else acceptLatest(player);
                    }
                    case "add", "deny", "cancel", "remove", "block", "unblock" -> {
                        if (args.length < 2) {
                            plugin.send(player, "common.usage", Messages.arg("usage", "/friend " + sub + " <플레이어>"));
                            return;
                        }
                        withTarget(player, args[1], switch (sub) {
                            case "add" -> FriendCommands.this::add;
                            case "deny" -> FriendCommands.this::deny;
                            case "cancel" -> FriendCommands.this::cancel;
                            case "block" -> FriendCommands.this::block;
                            case "unblock" -> FriendCommands.this::unblock;
                            default -> FriendCommands.this::remove;
                        });
                    }
                    default -> plugin.send(player, "friend.help");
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
            withTarget(player, invocation.arguments()[0], this::block);
        };
    }

    private void block(Player me, PlayerRepository.NameEntry target) {
        if (target.uuid().equals(me.getUniqueId())) {
            plugin.send(me, "block.self");
            return;
        }
        plugin.social().block(me.getUniqueId(), target.uuid()).thenAccept(done -> {
            if (done) {
                plugin.profiles().load(me.getUniqueId());
                // A block also ends the friendship and pending requests: both sides re-read.
                plugin.invalidate("block", me.getUniqueId());
                plugin.invalidate("block", target.uuid());
            }
            plugin.send(me, done ? "block.done" : "block.already", Messages.arg("name", target.name()));
        }).exceptionally(fail(me));
    }

    private void unblock(Player me, PlayerRepository.NameEntry target) {
        plugin.social().unblock(me.getUniqueId(), target.uuid()).thenAccept(done -> {
            if (done) {
                plugin.profiles().load(me.getUniqueId());
                plugin.invalidate("block", me.getUniqueId());
                plugin.invalidate("block", target.uuid());
            }
            plugin.send(me, done ? "block.undone" : "block.not-blocked", Messages.arg("name", target.name()));
        }).exceptionally(fail(me));
    }

    /** Friend data of both players changed: every server re-reads it (the PvP server caches it). */
    private void changed(UUID a, UUID b) {
        plugin.invalidate("friend", a);
        plugin.invalidate("friend", b);
    }

    public SimpleCommand unblock() {
        return invocation -> {
            if (!(invocation.source() instanceof Player player)) return;
            if (invocation.arguments().length < 1) {
                plugin.send(player, "common.usage", Messages.arg("usage", "/unblock <플레이어>"));
                return;
            }
            withTarget(player, invocation.arguments()[0], this::unblock);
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
                        changed(me.getUniqueId(), target.uuid());
                        plugin.send(me, "friend.sent", Messages.arg("name", target.name()));
                        online.ifPresent(p -> plugin.send(p, "friend.received", Messages.arg("name", me.getUsername()),
                            Messages.click("accept", "/friend accept " + me.getUsername()), Messages.click("deny", "/friend deny " + me.getUsername())));
                    }
                    case ALREADY_FRIENDS -> plugin.send(me, "friend.already");
                    case ALREADY_SENT -> plugin.send(me, "friend.already-sent");
                    case BLOCKED -> plugin.send(me, "friend.blocked");
                    case ACCEPTED_THEIRS -> {
                        changed(me.getUniqueId(), target.uuid());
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
            changed(me.getUniqueId(), target.uuid());
            plugin.send(me, "friend.accepted", Messages.arg("name", target.name()));
            plugin.proxy().getPlayer(target.uuid()).ifPresent(p -> plugin.send(p, "friend.accepted", Messages.arg("name", me.getUsername())));
        }).exceptionally(fail(me));
    }

    /** "/friend accept" without a name: the most recent request (as on the PvP server). */
    private void acceptLatest(Player me) {
        plugin.social().incomingRequests(me.getUniqueId()).thenAccept(list -> {
            if (list.isEmpty()) {
                plugin.send(me, "friend.requests.empty");
                return;
            }
            SocialRepository.Friend latest = list.getLast();
            accept(me, new PlayerRepository.NameEntry(latest.uuid(), latest.name()));
        }).exceptionally(fail(me));
    }

    private void deny(Player me, PlayerRepository.NameEntry target) {
        plugin.social().deny(me.getUniqueId(), target.uuid()).thenAccept(ok -> {
            if (ok) changed(me.getUniqueId(), target.uuid());
            plugin.send(me, ok ? "friend.denied" : "friend.no-request", Messages.arg("name", target.name()));
        }).exceptionally(fail(me));
    }

    /** Takes back a request this player sent. */
    private void cancel(Player me, PlayerRepository.NameEntry target) {
        plugin.social().deny(target.uuid(), me.getUniqueId()).thenAccept(ok -> {
            if (ok) changed(me.getUniqueId(), target.uuid());
            plugin.send(me, ok ? "friend.cancelled" : "friend.no-outgoing", Messages.arg("name", target.name()));
        }).exceptionally(fail(me));
    }

    private void remove(Player me, PlayerRepository.NameEntry target) {
        plugin.social().remove(me.getUniqueId(), target.uuid()).thenAccept(ok -> {
            if (ok) changed(me.getUniqueId(), target.uuid());
            plugin.send(me, ok ? "friend.removed" : "friend.not-friends", Messages.arg("name", target.name()));
        }).exceptionally(fail(me));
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
