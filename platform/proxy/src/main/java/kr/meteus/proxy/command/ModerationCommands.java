package kr.meteus.proxy.command;

import com.velocitypowered.api.command.CommandSource;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PunishmentRepository.Kind;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Durations;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/** /ban, /unban, /mute, /unmute, /kick for staff (MODERATOR and up) and the console. */
public final class ModerationCommands {
    private final MeteusProxy plugin;

    public ModerationCommands(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    private abstract class StaffCommand implements SimpleCommand {
        final int minArgs;
        final String usage;

        StaffCommand(int minArgs, String usage) {
            this.minArgs = minArgs;
            this.usage = usage;
        }

        @Override
        public boolean hasPermission(Invocation invocation) {
            return Commands.isStaff(plugin, invocation.source());
        }

        @Override
        public void execute(Invocation invocation) {
            String[] args = invocation.arguments();
            if (args.length < minArgs) {
                plugin.send(invocation.source(), "common.usage", Messages.arg("usage", usage));
                return;
            }
            plugin.resolve(args[0]).thenAccept(found -> found.ifPresentOrElse(target -> run(invocation.source(), target, args),
                () -> plugin.send(invocation.source(), "common.player-not-found"))).exceptionally(error -> {
                    plugin.logger().warn("moderation command failed: {}", error.toString());
                    plugin.send(invocation.source(), "common.storage-unavailable");
                    return null;
                });
        }

        abstract void run(CommandSource source, PlayerRepository.NameEntry target, String[] args);

        @Override
        public List<String> suggest(Invocation invocation) {
            String[] args = invocation.arguments();
            return args.length <= 1 ? Commands.onlineNames(plugin.proxy(), args.length == 0 ? "" : args[0]) : List.of();
        }
    }

    private UUID actor(CommandSource source) {
        return source instanceof Player p ? p.getUniqueId() : null;
    }

    private String actorName(CommandSource source) {
        return source instanceof Player p ? p.getUsername() : "콘솔";
    }

    /** Staff may not punish staff; the console and admins may punish anyone below admin. */
    private CompletableFuture<Boolean> isProtectedTarget(CommandSource source, UUID target) {
        if (Commands.isConsole(source)) return CompletableFuture.completedFuture(false);
        var online = plugin.profiles().get(target);
        if (online.isPresent()) {
            Rank targetRank = online.get().rank(Instant.now());
            return CompletableFuture.completedFuture(isProtected(source, targetRank));
        }
        return plugin.players().load(target).handle((recordOpt, err) -> {
            if (err != null || recordOpt == null || recordOpt.isEmpty()) return false;
            Rank targetRank = recordOpt.get().rank(Instant.now());
            return isProtected(source, targetRank);
        });
    }

    private boolean isProtected(CommandSource source, Rank targetRank) {
        if (!targetRank.isStaff()) return false;
        Rank actorRank = Commands.rank(plugin, source);
        return !(actorRank.isAtLeast(Rank.ADMIN) && !targetRank.isAtLeast(Rank.ADMIN)) && !Commands.isConsole(source);
    }

    private void staffBroadcast(CommandSource source, String name, String action, String reason) {
        for (Player p : plugin.proxy().getAllPlayers()) {
            if (plugin.profiles().rank(p.getUniqueId()).isStaff()) {
                plugin.send(p, "punish.staff-broadcast", Messages.arg("staff", actorName(source)), Messages.arg("name", name),
                    Messages.arg("action", action), Messages.arg("reason", reason));
            }
        }
    }

    /** Parses the duration argument; returns false (after telling the source) when it is malformed. */
    private Optional<Optional<Instant>> expiry(CommandSource source, String text) {
        try {
            Duration duration = Durations.parse(text);
            return Optional.of(Optional.ofNullable(duration == null ? null : Instant.now().plus(duration)));
        } catch (IllegalArgumentException e) {
            plugin.send(source, "punish.bad-duration");
            return Optional.empty();
        }
    }

    public SimpleCommand ban() {
        return new StaffCommand(3, "/ban <플레이어> <기간|perm> <사유>") {
            @Override
            void run(CommandSource source, PlayerRepository.NameEntry target, String[] args) {
                expiry(source, args[1]).ifPresent(expires -> {
                    isProtectedTarget(source, target.uuid()).thenAccept(isProtected -> {
                        if (isProtected) {
                            plugin.send(source, "punish.staff-target");
                            return;
                        }
                        String reason = Commands.join(args, 2);
                        plugin.punishments().issue(target.uuid(), null, Kind.BAN, reason, actor(source), expires.orElse(null)).thenAccept(p -> {
                            String remaining = MeteusProxy.remaining(p.expiresAt());
                            plugin.send(source, "punish.banned", Messages.arg("name", target.name()), Messages.arg("remaining", remaining),
                                Messages.arg("reason", reason));
                            plugin.proxy().getPlayer(target.uuid()).ifPresent(online -> online.disconnect(plugin.msg("login.banned",
                                Messages.arg("reason", reason), Messages.arg("remaining", remaining))));
                            staffBroadcast(source, target.name(), "접속 금지(" + remaining + ")", reason);
                        });
                    });
                });
            }
        };
    }

    public SimpleCommand unban() {
        return new StaffCommand(1, "/unban <플레이어>") {
            @Override
            void run(CommandSource source, PlayerRepository.NameEntry target, String[] args) {
                plugin.punishments().revoke(target.uuid(), Kind.BAN, actor(source), Commands.join(args, 1)).thenAccept(count ->
                    plugin.send(source, count > 0 ? "punish.unbanned" : "punish.none", Messages.arg("name", target.name())));
            }
        };
    }

    public SimpleCommand mute() {
        return new StaffCommand(3, "/mute <플레이어> <기간|perm> <사유>") {
            @Override
            void run(CommandSource source, PlayerRepository.NameEntry target, String[] args) {
                expiry(source, args[1]).ifPresent(expires -> {
                    isProtectedTarget(source, target.uuid()).thenAccept(isProtected -> {
                        if (isProtected) {
                            plugin.send(source, "punish.staff-target");
                            return;
                        }
                        String reason = Commands.join(args, 2);
                        plugin.punishments().issue(target.uuid(), null, Kind.MUTE, reason, actor(source), expires.orElse(null)).thenAccept(p -> {
                            String remaining = MeteusProxy.remaining(p.expiresAt());
                            plugin.profiles().setMute(target.uuid(), p);
                            plugin.invalidate("mute", target.uuid());
                            plugin.send(source, "punish.muted", Messages.arg("name", target.name()), Messages.arg("remaining", remaining),
                                Messages.arg("reason", reason));
                            plugin.proxy().getPlayer(target.uuid()).ifPresent(online -> plugin.send(online, "punish.mute-notice",
                                Messages.arg("remaining", remaining), Messages.arg("reason", reason)));
                            staffBroadcast(source, target.name(), "채팅 금지(" + remaining + ")", reason);
                        });
                    });
                });
            }
        };
    }

    public SimpleCommand unmute() {
        return new StaffCommand(1, "/unmute <플레이어>") {
            @Override
            void run(CommandSource source, PlayerRepository.NameEntry target, String[] args) {
                plugin.punishments().revoke(target.uuid(), Kind.MUTE, actor(source), Commands.join(args, 1)).thenAccept(count -> {
                    plugin.profiles().setMute(target.uuid(), null);
                    plugin.invalidate("mute", target.uuid());
                    plugin.send(source, count > 0 ? "punish.unmuted" : "punish.none", Messages.arg("name", target.name()));
                    if (count > 0) plugin.proxy().getPlayer(target.uuid()).ifPresent(online -> plugin.send(online, "punish.unmute-notice"));
                });
            }
        };
    }

    public SimpleCommand kick() {
        return new StaffCommand(2, "/kick <플레이어> <사유>") {
            @Override
            void run(CommandSource source, PlayerRepository.NameEntry target, String[] args) {
                Optional<Player> online = plugin.proxy().getPlayer(target.uuid());
                if (online.isEmpty()) {
                    plugin.send(source, "common.player-offline");
                    return;
                }
                isProtectedTarget(source, target.uuid()).thenAccept(isProtected -> {
                    if (isProtected) {
                        plugin.send(source, "punish.staff-target");
                        return;
                    }
                    String reason = Commands.join(args, 1);
                    plugin.punishments().issue(target.uuid(), null, Kind.KICK, reason, actor(source), Instant.now()).thenAccept(p -> {
                        online.get().disconnect(plugin.msg("punish.kick-screen", Messages.arg("reason", reason)));
                        plugin.send(source, "punish.kicked", Messages.arg("name", target.name()), Messages.arg("reason", reason));
                        staffBroadcast(source, target.name(), "추방", reason);
                    });
                });
            }
        };
    }
}
