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
 * itself.
 *
 * <p>Every second it reports this server's state to the proxy: {@code STARTING} until the server
 * has finished loading (ServerLoadEvent, after every module is enabled), then {@code OPEN},
 * {@code DRAINING} while an operator drains it and {@code STOPPING} once it shuts down; with the
 * player count, the soft and hard caps and the average tick time. The proxy only routes players to
 * an {@code OPEN} server that reported within the last seconds.
 */
public final class BackendLink implements AutoCloseable, org.bukkit.event.Listener {
    public enum State { STARTING, OPEN, DRAINING, STOPPING }

    private record Arrival(String hint, long at) {}

    private final MeteusCore core;
    private final LinkClient client;
    private final int softCap;
    private final Map<UUID, Arrival> arrivals = new java.util.concurrent.ConcurrentHashMap<>();
    /** Rejoin seats this server holds (uuid -> until, epoch ms), sent again after a reconnect. */
    private final Map<UUID, Long> seats = new java.util.concurrent.ConcurrentHashMap<>();
    private volatile boolean loaded;
    private volatile boolean drained;
    private volatile boolean stopping;

    public BackendLink(MeteusCore core, CoreConfig config) {
        this.core = core;
        this.softCap = config.softCap();
        Map<String, LinkConnection.Handler> handlers = Map.of(
            "invalidate", LinkConnection.sync((connection, message) -> {
                UUID uuid = UUID.fromString(message.body().get("uuid").getAsString());
                core.profiles().reload(uuid);
                String kind = message.body().has("kind") ? message.body().get("kind").getAsString() : "";
                changed(kind, java.util.Set.of(uuid));
                return null;
            }),
            "network", LinkConnection.sync((connection, message) -> {
                core.network().update(message.body());
                return null;
            }),
            "party", LinkConnection.sync((connection, message) -> {
                changed("party", core.parties().update(message.body()));
                return null;
            }),
            "party.clear", LinkConnection.sync((connection, message) -> {
                changed("party", core.parties().clear(message.body()));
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
            }),
            "drain", LinkConnection.sync((connection, message) -> {
                drained = message.body().has("on") && message.body().get("on").getAsBoolean();
                Bukkit.getScheduler().runTask(core, this::sendStatus);
                return null;
            }));
        this.client = new LinkClient(config.linkPort(), config.linkSecret(),
            new LinkServer.Peer(Meteus.instance(), Meteus.role(), Bukkit.getPort()), handlers,
            new LinkClient.Listener() {
                @Override
                public void connected(LinkConnection connection) {
                    core.getLogger().info("Control link to the proxy is up");
                    // The proxy sends every current party right after this (before any other message
                    // is read); parties it no longer has (a restarted proxy has none) must not stay.
                    changed("party", core.parties().reset());
                    // A restarted proxy has forgotten this server's rejoin seats: tell it again.
                    long now = System.currentTimeMillis();
                    seats.forEach((uuid, until) -> {
                        long left = (until - now) / 1000;
                        if (left > 0) sendSeat(uuid, (int) left);
                        else seats.remove(uuid, until);
                    });
                    if (core.isEnabled()) Bukkit.getScheduler().runTask(core, BackendLink.this::sendStatus);
                }

                @Override
                public void disconnected() {
                    core.getLogger().warning("Control link to the proxy is down; reconnecting");
                }
            },
            error -> core.getLogger().warning("control link: " + error));
        Bukkit.getScheduler().runTaskTimer(core, this::sendStatus, 20L, 20L);
    }

    /** The server finished starting (every module enabled, worlds loaded): it takes players now. */
    @org.bukkit.event.EventHandler
    public void onLoad(org.bukkit.event.server.ServerLoadEvent event) {
        loaded = true;
        sendStatus();
    }

    public State state() {
        if (stopping) return State.STOPPING;
        if (!loaded) return State.STARTING;
        return drained ? State.DRAINING : State.OPEN;
    }

    /** True while an operator drains this server: games should not start new matches if they can avoid it. */
    public boolean draining() {
        return drained;
    }

    /** Main thread: the status line the proxy routes by. */
    private void sendStatus() {
        JsonObject body = new JsonObject();
        body.addProperty("state", state().name());
        body.addProperty("players", Bukkit.getOnlinePlayers().size());
        body.addProperty("maxPlayers", Bukkit.getMaxPlayers());
        body.addProperty("softCap", softCap);
        body.addProperty("mspt", Math.round(Bukkit.getAverageTickTime() * 100.0) / 100.0);
        client.send("status", body);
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

    /** Tells this server's modules (on the main thread) that shared data of these players changed. */
    private void changed(String kind, java.util.Set<UUID> players) {
        if (players.isEmpty() || !core.isEnabled()) return;
        Bukkit.getScheduler().runTask(core, () -> Bukkit.getPluginManager().callEvent(new NetworkChangeEvent(kind, players)));
    }

    /**
     * Sends a chat message to a player wherever they are on the network (the proxy delivers it); used
     * for players who are not on this server.
     */
    public void tell(UUID uuid, net.kyori.adventure.text.Component message) {
        Player here = Bukkit.getPlayer(uuid);
        if (here != null) {
            here.sendMessage(message);
            return;
        }
        JsonObject body = new JsonObject();
        body.addProperty("uuid", uuid.toString());
        body.addProperty("json", net.kyori.adventure.text.serializer.gson.GsonComponentSerializer.gson().serialize(message));
        client.send("notify", body);
    }

    /** Registers a control-link message handled by this server (see {@link LinkClient#on}). */
    public void on(String type, LinkConnection.Handler handler) {
        client.on(type, handler);
    }

    /**
     * Tells the proxy (and through it every server) that cached data of a player changed:
     * {@code settings}, {@code mute}, {@code rank}, {@code block}, {@code friend}.
     */
    public void invalidate(String kind, UUID uuid) {
        JsonObject body = new JsonObject();
        body.addProperty("kind", kind);
        body.addProperty("uuid", uuid.toString());
        if (!client.send("invalidate", body)) {
            core.profiles().reload(uuid); // at least this server sees the change while the link is down
            changed(kind, java.util.Set.of(uuid));
        }
    }

    /**
     * A player left a match they may come back to for {@code seconds} (0 = no longer): the proxy then
     * sends them back here on /rejoin, or when they log in again.
     */
    public void rejoin(UUID uuid, int seconds) {
        if (seconds > 0) seats.put(uuid, System.currentTimeMillis() + seconds * 1000L);
        else seats.remove(uuid);
        sendSeat(uuid, seconds);
    }

    private void sendSeat(UUID uuid, int seconds) {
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

    /**
     * Shutdown: the proxy hears STOPPING before Paper kicks the remaining players with the shutdown
     * message, so it moves them to another server instead of disconnecting them.
     */
    @Override
    public void close() {
        stopping = true;
        try {
            sendStatus();
        } catch (RuntimeException ignored) {
            // shutting down anyway
        }
        client.closeGracefully(java.time.Duration.ofSeconds(1));
    }
}
