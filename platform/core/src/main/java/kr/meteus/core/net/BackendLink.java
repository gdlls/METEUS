package kr.meteus.core.net;

import com.google.gson.JsonObject;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.Meteus;
import kr.meteus.common.link.LinkClient;
import kr.meteus.common.link.LinkConnection;
import kr.meteus.common.link.LinkServer;
import kr.meteus.core.CoreConfig;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/**
 * This server's control link to the proxy. It connects once the core is enabled and reconnects by
 * itself; the proxy treats a linked backend as ready to receive players.
 */
public final class BackendLink implements AutoCloseable {
    private record Arrival(String hint, long at) {}

    private final MeteusCore core;
    private final LinkClient client;
    private final Map<UUID, Arrival> arrivals = new java.util.concurrent.ConcurrentHashMap<>();

    public BackendLink(MeteusCore core, CoreConfig config) {
        this.core = core;
        Map<String, LinkConnection.Handler> handlers = Map.of(
            "invalidate", LinkConnection.sync((connection, message) -> {
                core.profiles().reload(UUID.fromString(message.body().get("uuid").getAsString()));
                return null;
            }),
            "network", LinkConnection.sync((connection, message) -> {
                core.network().update(message.body());
                return null;
            }),
            "party", LinkConnection.sync((connection, message) -> {
                core.parties().update(message.body());
                return null;
            }),
            "party.clear", LinkConnection.sync((connection, message) -> {
                core.parties().clear(message.body());
                return null;
            }),
            "open", LinkConnection.sync((connection, message) -> {
                UUID uuid = UUID.fromString(message.body().get("uuid").getAsString());
                String screen = message.body().get("screen").getAsString();
                Bukkit.getScheduler().runTask(core, () -> {
                    Player player = Bukkit.getPlayer(uuid);
                    if (player != null) core.openScreen(player, screen);
                });
                return null;
            }),
            "arrival", LinkConnection.sync((connection, message) -> {
                arrivals.put(UUID.fromString(message.body().get("uuid").getAsString()),
                    new Arrival(message.body().get("hint").getAsString(), System.currentTimeMillis()));
                return null;
            }),
            // The proxy pushes the profile it already loaded, just before routing the player here:
            // the pre-login then needs no database query (Profiles falls back to one if it is absent).
            "profile", LinkConnection.sync((connection, message) -> {
                core.profiles().offer(kr.meteus.common.data.ProfileSnapshot.fromJson(message.body()));
                return null;
            }));
        this.client = new LinkClient(config.linkPort(), config.linkSecret(),
            new LinkServer.Peer(Meteus.instance(), Meteus.role(), Bukkit.getPort()), handlers,
            new LinkClient.Listener() {
                @Override
                public void connected(LinkConnection connection) {
                    core.getLogger().info("Control link to the proxy is up");
                }

                @Override
                public void disconnected() {
                    core.getLogger().warning("Control link to the proxy is down; reconnecting");
                }
            },
            error -> core.getLogger().warning("control link: " + error));
    }

    public boolean connected() {
        return client.isConnected();
    }

    /**
     * Asks the proxy to move a player: {@code lobby}, {@code role:<role>} or {@code instance:<id>}.
     * Completes with the instance the player was sent to, or fails.
     */
    public CompletableFuture<String> transfer(Player player, String target) {
        return transfer(player, target, null);
    }

    /**
     * Like {@link #transfer(Player, String)}, with a hint for the destination server (which game hub
     * or mode the player chose); the destination reads it with {@link #takeArrivalHint(Player)}.
     */
    public CompletableFuture<String> transfer(Player player, String target, String hint) {
        JsonObject body = new JsonObject();
        body.addProperty("uuid", player.getUniqueId().toString());
        body.addProperty("target", target);
        if (hint != null) body.addProperty("hint", hint);
        return client.request("transfer", body).thenApply(reply -> {
            JsonObject b = reply.body();
            if (!b.has("ok") || !b.get("ok").getAsBoolean()) {
                throw new IllegalStateException(b.has("error") ? b.get("error").getAsString() : "transfer failed");
            }
            return b.get("server").getAsString();
        });
    }

    /** Registers a control-link message handled by this server (see {@link LinkClient#on}). */
    public void on(String type, LinkConnection.Handler handler) {
        client.on(type, handler);
    }

    /**
     * Tells the proxy (and through it every server) that cached data of a player changed:
     * {@code settings}, {@code mute}, {@code rank}, {@code block}.
     */
    public void invalidate(String kind, UUID uuid) {
        JsonObject body = new JsonObject();
        body.addProperty("kind", kind);
        body.addProperty("uuid", uuid.toString());
        if (!client.send("invalidate", body)) {
            core.profiles().reload(uuid); // at least this server sees the change while the link is down
        }
    }

    /**
     * A player left a match they may come back to for {@code seconds} (0 = no longer): the proxy then
     * sends them back here on /rejoin, or when they log in again.
     */
    public void rejoin(UUID uuid, int seconds) {
        JsonObject body = new JsonObject();
        body.addProperty("uuid", uuid.toString());
        body.addProperty("server", kr.meteus.common.Meteus.instance());
        body.addProperty("seconds", seconds);
        client.send("rejoin", body);
    }

    /** Runs a proxy command as the player (party, friend ... from menus on this server). */
    public void runProxyCommand(Player player, String command) {
        JsonObject body = new JsonObject();
        body.addProperty("uuid", player.getUniqueId().toString());
        body.addProperty("command", command);
        client.request("run", body).exceptionally(error -> {
            player.sendMessage(core.text().get("common.storage-unavailable"));
            return null;
        });
    }

    /** The hint without taking it (games sharing a server look at it to see whose player this is). */
    public java.util.Optional<String> peekArrivalHint(Player player) {
        Arrival arrival = arrivals.get(player.getUniqueId());
        if (arrival == null || System.currentTimeMillis() - arrival.at() > 30_000) return java.util.Optional.empty();
        return java.util.Optional.of(arrival.hint());
    }

    /** The hint sent with this player's transfer here (once; hints older than 30 s are dropped). */
    public java.util.Optional<String> takeArrivalHint(Player player) {
        Arrival arrival = arrivals.remove(player.getUniqueId());
        if (arrival == null || System.currentTimeMillis() - arrival.at() > 30_000) return java.util.Optional.empty();
        return java.util.Optional.of(arrival.hint());
    }

    public void forget(UUID uuid) {
        arrivals.remove(uuid);
    }

    @Override
    public void close() {
        client.close();
    }
}
