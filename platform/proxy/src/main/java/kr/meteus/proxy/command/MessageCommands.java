package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/** /msg and /r across the whole network (mute, blocks and the receiver's settings apply). */
public final class MessageCommands {
    private final MeteusProxy plugin;
    private final Map<UUID, UUID> lastPartner = new ConcurrentHashMap<>();

    public MessageCommands(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    public void disconnected(UUID uuid) {
        lastPartner.remove(uuid);
        lastPartner.values().removeIf(p -> p.equals(uuid));
    }

    public SimpleCommand msg() {
        return new SimpleCommand() {
            @Override
            public void execute(Invocation invocation) {
                String[] args = invocation.arguments();
                if (!(invocation.source() instanceof Player sender)) {
                    plugin.send(invocation.source(), "common.player-only");
                    return;
                }
                if (args.length < 2) {
                    plugin.send(sender, "common.usage", Messages.arg("usage", "/msg <플레이어> <메시지>"));
                    return;
                }
                Optional<Player> target = plugin.proxy().getPlayer(args[0]);
                if (target.isEmpty()) {
                    plugin.send(sender, "common.player-offline");
                    return;
                }
                deliver(sender, target.get(), Commands.join(args, 1));
            }

            @Override
            public List<String> suggest(Invocation invocation) {
                String[] args = invocation.arguments();
                return args.length <= 1 ? Commands.onlineNames(plugin.proxy(), args.length == 0 ? "" : args[0]) : List.of();
            }
        };
    }

    public SimpleCommand reply() {
        return invocation -> {
            if (!(invocation.source() instanceof Player sender)) {
                plugin.send(invocation.source(), "common.player-only");
                return;
            }
            if (invocation.arguments().length == 0) {
                plugin.send(sender, "common.usage", Messages.arg("usage", "/r <메시지>"));
                return;
            }
            UUID partner = lastPartner.get(sender.getUniqueId());
            Optional<Player> target = partner == null ? Optional.empty() : plugin.proxy().getPlayer(partner);
            if (target.isEmpty()) {
                plugin.send(sender, "msg.no-reply");
                return;
            }
            deliver(sender, target.get(), Commands.join(invocation.arguments(), 0));
        };
    }

    private void deliver(Player sender, Player target, String text) {
        if (text.isEmpty()) return;
        if (sender.equals(target)) {
            plugin.send(sender, "msg.self");
            return;
        }
        var mute = plugin.profiles().mute(sender.getUniqueId());
        if (mute.isPresent()) {
            plugin.send(sender, "muted.chat", Messages.arg("remaining", MeteusProxy.remaining(mute.get().expiresAt())),
                Messages.arg("reason", mute.get().reason()));
            return;
        }
        allowed(sender, target).thenAccept(refusal -> {
            if (refusal != null) {
                plugin.send(sender, refusal, Messages.arg("name", target.getUsername()));
                return;
            }
            plugin.send(sender, "msg.to", Messages.arg("name", target.getUsername()), Messages.arg("message", text));
            plugin.send(target, "msg.from", Messages.arg("name", sender.getUsername()), Messages.arg("message", text));
            lastPartner.put(sender.getUniqueId(), target.getUniqueId());
            lastPartner.put(target.getUniqueId(), sender.getUniqueId());
        }).exceptionally(error -> {
            plugin.send(sender, "common.storage-unavailable");
            return null;
        });
    }

    /** Null when the message may be sent, else the key of the refusal message. Staff always may. */
    private CompletableFuture<String> allowed(Player sender, Player target) {
        if (plugin.profiles().rank(sender.getUniqueId()).isStaff()) return CompletableFuture.completedFuture(null);
        PlayerSettings.Audience audience = plugin.profiles().get(target.getUniqueId())
            .map(r -> r.settings().audience(PlayerSettings.Key.PRIVATE_MESSAGES)).orElse(PlayerSettings.Audience.ALL);
        if (audience == PlayerSettings.Audience.NONE) return CompletableFuture.completedFuture("msg.disabled");
        return plugin.social().blockedEitherWay(sender.getUniqueId(), target.getUniqueId()).thenCompose(blocked -> {
            if (blocked) return CompletableFuture.completedFuture("msg.blocked");
            if (audience == PlayerSettings.Audience.ALL) return CompletableFuture.completedFuture(null);
            return plugin.social().areFriends(sender.getUniqueId(), target.getUniqueId())
                .thenApply(friends -> friends ? null : "msg.friends-only");
        });
    }
}
