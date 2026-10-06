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
    private final MeteusCore core;
    private final LinkClient client;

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
        JsonObject body = new JsonObject();
        body.addProperty("uuid", player.getUniqueId().toString());
        body.addProperty("target", target);
        return client.request("transfer", body).thenApply(reply -> {
            JsonObject b = reply.body();
            if (!b.has("ok") || !b.get("ok").getAsBoolean()) {
                throw new IllegalStateException(b.has("error") ? b.get("error").getAsString() : "transfer failed");
            }
            return b.get("server").getAsString();
        });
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

    @Override
    public void close() {
        client.close();
    }
}
