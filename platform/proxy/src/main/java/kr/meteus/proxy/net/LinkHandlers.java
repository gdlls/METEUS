package kr.meteus.proxy.net;

import com.google.gson.JsonObject;
import com.velocitypowered.api.proxy.Player;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.link.LinkConnection;
import kr.meteus.common.link.LinkServer;
import kr.meteus.proxy.MeteusProxy;

/** What backends ask the proxy over the control link. */
public final class LinkHandlers implements LinkServer.Listener {
    /** Role of a console connection from tools/run.py (authenticated with the same secret). */
    static final String OPERATOR = "operator";

    private final MeteusProxy plugin;

    public LinkHandlers(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    public Map<String, LinkConnection.Handler> handlers() {
        return Map.of("transfer", this::transfer, "invalidate", this::invalidate, "console", this::console, "run", this::run,
            "notify", LinkConnection.sync((connection, message) -> {
                // A server's chat message for a player who is on another server (friend requests from the PvP menus).
                plugin.proxy().getPlayer(UUID.fromString(message.body().get("uuid").getAsString())).ifPresent(player ->
                    player.sendMessage(net.kyori.adventure.text.serializer.gson.GsonComponentSerializer.gson()
                        .deserialize(message.body().get("json").getAsString())));
                return null;
            }),
            "rejoin", this::rejoin, "status", LinkConnection.sync((connection, message) -> {
                LinkServer.Peer peer = plugin.link().peer(connection);
                if (peer != null) plugin.backends().status(peer.instance(), message.body());
                return null;
            }));
    }

    @Override
    public void connected(LinkServer.Peer peer, LinkConnection connection) {
        if (peer.role().equals(OPERATOR)) return; // tools/run.py cmd: not a backend
        Backends.Backend backend = plugin.backends().linked(peer.instance(), peer.role(), connection.remoteAddress(), peer.port());
        if (backend == null) {
            plugin.logger().warn("Backend {} linked without a port and is not in velocity.toml; refused", peer.instance());
            connection.close();
            return;
        }
        plugin.logger().info("Backend {} ({}, {}:{}) linked", peer.instance(), peer.role(),
            connection.remoteAddress().getHostAddress(), peer.port());
        connection.send("network", plugin.backends().snapshot());
        for (var party : plugin.parties().all()) connection.send("party", party.toJson());
        if (backend.drained()) connection.send("drain", drainBody(true));
    }

    static JsonObject drainBody(boolean on) {
        JsonObject body = new JsonObject();
        body.addProperty("on", on);
        return body;
    }

    @Override
    public void disconnected(LinkServer.Peer peer, LinkConnection connection) {
        if (peer.role().equals(OPERATOR)) return;
        // A replaced connection (backend restart) must not unregister the new one.
        if (plugin.link().connection(peer.instance()) == null) {
            plugin.backends().unlinked(peer.instance());
            plugin.logger().info("Backend {} unlinked", peer.instance());
        }
    }

    /**
     * {@code {uuid, target}} where target is {@code lobby}, {@code role:<role>} or
     * {@code instance:<id>}; answers {@code {ok, server}} or {@code {ok:false, error}}.
     */
    private CompletableFuture<JsonObject> transfer(LinkConnection connection, kr.meteus.common.link.LinkMessage message) {
        UUID uuid = UUID.fromString(message.body().get("uuid").getAsString());
        String target = message.body().get("target").getAsString();
        Optional<Player> player = plugin.proxy().getPlayer(uuid);
        if (player.isEmpty()) return CompletableFuture.completedFuture(error("offline"));
        String current = player.get().getCurrentServer().map(s -> s.getServerInfo().getName()).orElse("");
        Optional<Backends.Backend> backend;
        if (target.equals("lobby")) backend = plugin.backends().pick("lobby", current, uuid);
        else if (target.startsWith("role:")) {
            String role = target.substring(5);
            backend = plugin.backends().pick(role, current, uuid);
            if (backend.isEmpty()) {
                if (role.equals("bridge") || role.equals("buildbattle") || role.equals("tntrun")) {
                    backend = plugin.backends().pick("arcade", current, uuid);
                } else if (role.equals("arcade") && message.body().has("hint")) {
                    String hint = message.body().get("hint").getAsString();
                    String game = hint.split(":")[0];
                    if (game.equals("bridge") || game.equals("buildbattle") || game.equals("tntrun")) {
                        backend = plugin.backends().pick(game, current, uuid);
                    }
                }
            }
        }
        else if (target.startsWith("instance:")) backend = plugin.backends().byInstance(target.substring(9));
        else return CompletableFuture.completedFuture(error("bad target"));
        if (backend.isEmpty()) return CompletableFuture.completedFuture(error("no backend"));
        Backends.Backend chosen = backend.get();
        if (message.body().has("hint")) {
            // Tell the destination where the player is headed (e.g. which game hub) before they arrive.
            LinkConnection destination = plugin.link().connection(chosen.instance());
            if (destination != null) {
                JsonObject arrival = new JsonObject();
                arrival.addProperty("uuid", uuid.toString());
                arrival.addProperty("hint", message.body().get("hint").getAsString());
                destination.send("arrival", arrival);
            }
        }
        return player.get().createConnectionRequest(chosen.server()).connect().thenApply(result -> {
            if (!result.isSuccessful()) plugin.backends().arrived(uuid);
            JsonObject reply = new JsonObject();
            reply.addProperty("ok", result.isSuccessful());
            reply.addProperty("server", chosen.instance());
            return reply;
        });
    }

    /**
     * {@code {command}} from an operator connection: runs a proxy console command and answers with
     * the lines it printed (commands that reply after a database call get 1.5 s to do so).
     */
    private CompletableFuture<JsonObject> console(LinkConnection connection, kr.meteus.common.link.LinkMessage message) {
        LinkServer.Peer peer = plugin.link().peer(connection);
        if (peer == null || !peer.role().equals(OPERATOR)) return CompletableFuture.completedFuture(error("not an operator"));
        String command = message.body().get("command").getAsString();
        OperatorSource source = new OperatorSource();
        plugin.logger().info("Operator console: {}", command);
        if (command.equals("shutdown") || command.equals("end")) {
            // Velocity's own shutdown command is for its terminal only; tools/run.py stop uses this.
            JsonObject reply = new JsonObject();
            reply.addProperty("ok", true);
            reply.add("lines", new com.google.gson.JsonArray());
            CompletableFuture.delayedExecutor(300, java.util.concurrent.TimeUnit.MILLISECONDS)
                .execute(() -> plugin.proxy().shutdown(net.kyori.adventure.text.Component.text("Proxy restarting")));
            return CompletableFuture.completedFuture(reply);
        }
        return plugin.proxy().getCommandManager().executeAsync(source, command)
            .thenCompose(found -> CompletableFuture.supplyAsync(() -> found,
                CompletableFuture.delayedExecutor(1500, java.util.concurrent.TimeUnit.MILLISECONDS)))
            .thenApply(found -> {
                JsonObject reply = new JsonObject();
                reply.addProperty("ok", found);
                com.google.gson.JsonArray lines = new com.google.gson.JsonArray();
                source.lines().forEach(lines::add);
                reply.add("lines", lines);
                return reply;
            });
    }

    /** {@code {uuid, server, seconds}}: a game server keeps (or frees) a player's seat for /rejoin. */
    private CompletableFuture<JsonObject> rejoin(LinkConnection connection, kr.meteus.common.link.LinkMessage message) {
        var body = message.body();
        plugin.rejoin().seat(UUID.fromString(body.get("uuid").getAsString()), body.get("server").getAsString(), body.get("seconds").getAsInt());
        return CompletableFuture.completedFuture(null);
    }

    /** {@code {uuid, command}}: runs a proxy command as that player (menus on servers use proxy commands). */
    private CompletableFuture<JsonObject> run(LinkConnection connection, kr.meteus.common.link.LinkMessage message) {
        Optional<Player> player = plugin.proxy().getPlayer(UUID.fromString(message.body().get("uuid").getAsString()));
        if (player.isEmpty()) return CompletableFuture.completedFuture(error("offline"));
        return plugin.proxy().getCommandManager().executeAsync(player.get(), message.body().get("command").getAsString()).thenApply(found -> {
            JsonObject reply = new JsonObject();
            reply.addProperty("ok", found);
            return reply;
        });
    }

    /** A backend changed a player's data: refresh the proxy's copy, then tell every backend. */
    private CompletableFuture<JsonObject> invalidate(LinkConnection connection, kr.meteus.common.link.LinkMessage message) {
        UUID uuid = UUID.fromString(message.body().get("uuid").getAsString());
        String kind = message.body().get("kind").getAsString();
        CompletableFuture<?> reload = plugin.proxy().getPlayer(uuid).isPresent()
            ? plugin.profiles().load(uuid) : CompletableFuture.completedFuture(null);
        return reload.handle((r, error) -> {
            plugin.invalidate(kind, uuid);
            return null;
        });
    }

    private static JsonObject error(String error) {
        JsonObject reply = new JsonObject();
        reply.addProperty("ok", false);
        reply.addProperty("error", error);
        return reply;
    }
}
