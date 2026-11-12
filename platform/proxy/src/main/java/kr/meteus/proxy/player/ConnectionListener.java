package kr.meteus.proxy.player;

import com.velocitypowered.api.event.EventTask;
import com.velocitypowered.api.event.ResultedEvent;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.connection.DisconnectEvent;
import com.velocitypowered.api.event.connection.LoginEvent;
import com.velocitypowered.api.event.connection.PostLoginEvent;
import com.velocitypowered.api.event.permission.PermissionsSetupEvent;
import com.velocitypowered.api.event.player.PlayerChooseInitialServerEvent;
import com.velocitypowered.api.event.player.ServerPreConnectEvent;
import com.velocitypowered.api.event.proxy.ProxyPingEvent;
import com.velocitypowered.api.permission.PermissionFunction;
import com.velocitypowered.api.permission.Tristate;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import com.velocitypowered.api.proxy.server.ServerPing;
import com.velocitypowered.api.util.GameProfile;
import java.time.Instant;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.link.LinkConnection;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;
import kr.meteus.proxy.net.Backends;
import net.kyori.adventure.text.Component;

/** Login checks, permissions by rank, the first server, the server list entry and friend notices. */
public final class ConnectionListener {
    private final MeteusProxy plugin;
    private final Map<String, String> hostRoles;
    private final Map<UUID, Instant> joinedAt = new ConcurrentHashMap<>();

    public ConnectionListener(MeteusProxy plugin, Map<String, String> hostRoles) {
        this.plugin = plugin;
        this.hostRoles = hostRoles;
    }

    /**
     * Velocity allows its own commands (/server, /glist, /send) when a permission is undefined, so
     * every velocity.* node is decided here: staff get /server and /glist, admins everything.
     */
    @Subscribe
    public void onPermissionsSetup(PermissionsSetupEvent event) {
        if (!(event.getSubject() instanceof Player player)) return;
        UUID uuid = player.getUniqueId();
        event.setProvider(subject -> (PermissionFunction) permission -> {
            Rank rank = plugin.profiles().rank(uuid);
            if (rank.isAtLeast(Rank.ADMIN)) return Tristate.TRUE;
            if (permission.startsWith("meteus.staff")) return Tristate.fromBoolean(rank.isStaff());
            if (permission.equals("velocity.command.server") || permission.equals("velocity.command.glist")) {
                return Tristate.fromBoolean(rank.isStaff());
            }
            if (permission.startsWith("velocity.")) return Tristate.FALSE;
            return Tristate.UNDEFINED;
        });
    }

    /** Ban check, identity refresh and profile load; a player is never let in without a profile. */
    @Subscribe
    public EventTask onLogin(LoginEvent event) {
        Player player = event.getPlayer();
        UUID uuid = player.getUniqueId();
        String ip = player.getRemoteAddress().getAddress().getHostAddress();
        Optional<GameProfile.Property> textures = player.getGameProfileProperties().stream()
            .filter(p -> p.getName().equals("textures")).findFirst();
        // One connection, one round trip: ban check, identity refresh, wallet, profile, mute, blocks.
        CompletableFuture<?> work = plugin.players().login(uuid, player.getUsername(),
                textures.map(GameProfile.Property::getValue).orElse(null),
                textures.map(GameProfile.Property::getSignature).orElse(null), ip)
            .thenAccept(state -> {
                if (state.ban().isPresent()) {
                    var ban = state.ban().get();
                    event.setResult(ResultedEvent.ComponentResult.denied(plugin.msg("login.banned",
                        Messages.arg("reason", ban.reason()), Messages.arg("remaining", MeteusProxy.remaining(ban.expiresAt())))));
                    return;
                }
                plugin.profiles().accept(state);
                joinedAt.put(uuid, Instant.now());
            }).exceptionally(error -> {
                plugin.logger().error("Login of {} failed: {}", player.getUsername(), error.toString());
                event.setResult(ResultedEvent.ComponentResult.denied(plugin.msg("login.storage-unavailable")));
                return null;
            });
        return EventTask.resumeWhenComplete(work);
    }

    /**
     * Pushes the player's profile to the backend right before the connection is made, so the
     * backend's pre-login does not query the database for a player the proxy just loaded. Covers
     * every way a player reaches a server: the first join, /server, a transfer, a party follow and
     * a rejoin.
     */
    @Subscribe
    public void onServerPreConnect(ServerPreConnectEvent event) {
        Optional<RegisteredServer> target = event.getResult().getServer();
        if (target.isEmpty()) return;
        LinkConnection connection = plugin.link().connection(target.get().getServerInfo().getName());
        if (connection == null || !connection.isOpen()) return;
        plugin.profiles().snapshot(event.getPlayer().getUniqueId()).ifPresent(snapshot -> {
            try {
                connection.send("profile", snapshot.toJson());
            } catch (RuntimeException error) {
                plugin.logger().warn("could not push the profile of {}: {}", event.getPlayer().getUsername(), error.toString());
            }
        });
    }

    @Subscribe
    public void onPostLogin(PostLoginEvent event) {
        Player player = event.getPlayer();
        notifyFriends(player, "friend.joined");
    }

    /** Forced host (e.g. pvp.meteus.xgs.kr -> pvp) or the lobby with room. */
    @Subscribe
    public void onChooseInitialServer(PlayerChooseInitialServerEvent event) {
        String host = event.getPlayer().getVirtualHost().map(a -> a.getHostString().toLowerCase(Locale.ROOT)).orElse("");
        // A kept seat in a match comes first (the game server rejoins the player on arrival).
        var seat = plugin.rejoin().seatOf(event.getPlayer().getUniqueId());
        if (seat.isPresent()) {
            event.setInitialServer(seat.get().server());
            return;
        }
        String role = hostRoles.getOrDefault(host, "lobby");
        UUID uuid = event.getPlayer().getUniqueId();
        Optional<Backends.Backend> backend = plugin.backends().pick(role, "", uuid);
        if (backend.isEmpty() && !role.equals("lobby")) backend = plugin.backends().pick("lobby", "", uuid);
        if (backend.isPresent()) {
            event.setInitialServer(backend.get().server());
        } else if (plugin.backends().all().stream().anyMatch(b -> b.role().equals("lobby"))) {
            // Lobbies are linked but none takes a player (all full or closed): say so instead of
            // letting Velocity's try list push the player onto a full server.
            event.setInitialServer(null);
            event.getPlayer().disconnect(plugin.msg("server.network-full"));
        }
        // No linked lobby at all: leave Velocity's own choice (try list); it fails cleanly if none is up.
    }

    /** The player is on a server now: the seat reserved for the move no longer counts. */
    @Subscribe
    public void onArrived(com.velocitypowered.api.event.player.ServerPostConnectEvent event) {
        plugin.backends().arrived(event.getPlayer().getUniqueId());
        redirects.remove(event.getPlayer().getUniqueId());
    }

    private record Redirects(int count, long since) {}

    private final Map<UUID, Redirects> redirects = new ConcurrentHashMap<>();

    /**
     * A backend dropped a player: it stopped, crashed, is draining, was full or refused the join.
     * Instead of disconnecting them, send them to another server of the same game (when they were
     * joining one) or to a lobby. A deliberate kick from a healthy server the player was already on
     * (anticheat, packet limiter) is left as it is. A player bounced three times within 20 s is
     * disconnected with the last reason, so two failing servers cannot pass a player back and forth.
     */
    @Subscribe
    public void onKicked(com.velocitypowered.api.event.player.KickedFromServerEvent event) {
        Player player = event.getPlayer();
        UUID uuid = player.getUniqueId();
        plugin.backends().arrived(uuid);
        String from = event.getServer().getServerInfo().getName();
        Optional<Backends.Backend> source = plugin.backends().byInstance(from);
        Component reason = event.getServerKickReason().orElse(null);
        boolean serverGoing = source.map(b -> !b.routable()).orElse(true) || reason == null || isShutdown(reason);
        if (!serverGoing && !event.kickedDuringServerConnect()) return;
        long now = System.currentTimeMillis();
        Redirects seen = redirects.compute(uuid, (k, r) -> r == null || now - r.since() > 20_000 ? new Redirects(1, now) : new Redirects(r.count() + 1, r.since()));
        if (seen.count() > 3) {
            redirects.remove(uuid);
            return; // Velocity's result (disconnect with the server's reason) stands
        }
        String role = source.map(Backends.Backend::role).orElse("lobby");
        Optional<Backends.Backend> next = Optional.empty();
        if (event.kickedDuringServerConnect() && !role.equals("lobby")) next = plugin.backends().pick(role, from, uuid);
        if (next.isEmpty()) next = plugin.backends().pick("lobby", from, uuid);
        if (next.isEmpty()) {
            if (player.getCurrentServer().isPresent() && event.kickedDuringServerConnect()) {
                // Still on the previous server: just tell them the move did not happen.
                event.setResult(com.velocitypowered.api.event.player.KickedFromServerEvent.Notify.create(
                    plugin.msg("transfer.failed", Messages.arg("server", from))));
            } else {
                event.setResult(com.velocitypowered.api.event.player.KickedFromServerEvent.DisconnectPlayer.create(
                    plugin.msg("server.none-available")));
            }
            return;
        }
        Component note = plugin.msg("server.fallback", Messages.arg("server", from));
        event.setResult(com.velocitypowered.api.event.player.KickedFromServerEvent.RedirectPlayer.create(next.get().server(), note));
    }

    /** The vanilla "Server closed" or Spigot's restart message. */
    private static boolean isShutdown(Component reason) {
        if (reason instanceof net.kyori.adventure.text.TranslatableComponent t
            && t.key().equals("multiplayer.disconnect.server_shutdown")) return true;
        String plain = net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer.plainText().serialize(reason);
        return plain.equals("Server closed") || plain.equals("Server is restarting");
    }

    @Subscribe
    public void onDisconnect(DisconnectEvent event) {
        Player player = event.getPlayer();
        UUID uuid = player.getUniqueId();
        Instant since = joinedAt.remove(uuid);
        if (since != null) {
            String server = player.getCurrentServer().map(s -> s.getServerInfo().getName()).orElse(null);
            plugin.players().recordSession(uuid, server, java.time.Duration.between(since, Instant.now()).toSeconds())
                .exceptionally(error -> {
                    plugin.logger().warn("Could not record the session of {}: {}", player.getUsername(), error.toString());
                    return null;
                });
            notifyFriends(player, "friend.left");
        }
        plugin.partyCommand().disconnected(player);
        plugin.backends().arrived(uuid);
        redirects.remove(uuid);
        plugin.profiles().forget(uuid);
        plugin.parties().removePlayer(uuid);
        if (plugin.messageCommands() != null) plugin.messageCommands().disconnected(uuid);
        plugin.rejoin().sweep();
    }

    /** Members waiting in a lobby follow their party leader onto a game server. */
    @Subscribe
    public void onServerConnected(com.velocitypowered.api.event.player.ServerConnectedEvent event) {
        Player leader = event.getPlayer();
        var party = plugin.parties().of(leader.getUniqueId()).orElse(null);
        if (party == null || !party.leader().equals(leader.getUniqueId())) return;
        var target = plugin.backends().byServer(event.getServer()).orElse(null);
        if (target == null || target.role().equals("lobby")) return;
        for (UUID member : party.members()) {
            if (member.equals(leader.getUniqueId())) continue;
            plugin.proxy().getPlayer(member).ifPresent(m -> {
                boolean inLobby = m.getCurrentServer().flatMap(s -> plugin.backends().byServer(s.getServer()))
                    .map(b -> b.role().equals("lobby")).orElse(false);
                if (!inLobby) return;
                plugin.send(m, "party.following", Messages.arg("name", leader.getUsername()));
                m.createConnectionRequest(target.server()).fireAndForget();
            });
        }
    }

    @Subscribe
    public void onPing(ProxyPingEvent event) {
        ServerPing ping = event.getPing();
        Component motd = plugin.msg("motd.line1").appendNewline().append(plugin.msg("motd.line2"));
        event.setPing(ping.asBuilder().description(motd).onlinePlayers(plugin.proxy().getPlayerCount()).build());
    }

    private void notifyFriends(Player player, String key) {
        plugin.social().friends(player.getUniqueId()).thenAccept(friends -> {
            for (var friend : friends) {
                plugin.proxy().getPlayer(friend.uuid()).ifPresent(online -> {
                    boolean wants = plugin.profiles().get(online.getUniqueId())
                        .map(r -> r.settings().flag(PlayerSettings.Key.FRIEND_JOIN_NOTICE)).orElse(true);
                    if (wants) plugin.send(online, key, Messages.arg("name", player.getUsername()));
                });
            }
        }).exceptionally(error -> null);
    }
}
