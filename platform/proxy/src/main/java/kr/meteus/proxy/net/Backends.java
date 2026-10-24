package kr.meteus.proxy.net;

import com.google.gson.JsonObject;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Backends that are linked and ready. A backend links after its modules are enabled, so a linked
 * backend is a joinable one; the server entry itself comes from velocity.toml (named by instance id).
 */
public final class Backends {
    public record Backend(String instance, String role, RegisteredServer server) {
        public int players() {
            return server.getPlayersConnected().size();
        }
    }

    private final ProxyServer proxy;
    private final int lobbySoftCap;
    private final Map<String, Backend> linked = new ConcurrentHashMap<>();

    public Backends(ProxyServer proxy, int lobbySoftCap) {
        this.proxy = proxy;
        this.lobbySoftCap = lobbySoftCap;
    }

    /** Registers a linked backend; false when velocity.toml has no server of that name. */
    public boolean linked(String instance, String role) {
        Optional<RegisteredServer> server = proxy.getServer(instance);
        if (server.isEmpty()) return false;
        linked.put(instance, new Backend(instance, role, server.get()));
        return true;
    }

    public void unlinked(String instance) {
        linked.remove(instance);
    }

    public Optional<Backend> byInstance(String instance) {
        return Optional.ofNullable(linked.get(instance));
    }

    public Optional<Backend> byServer(RegisteredServer server) {
        return byInstance(server.getServerInfo().getName());
    }

    public Collection<Backend> all() {
        return linked.values();
    }

    /**
     * The backend of {@code role} a player should go to. Lobbies fill one at a time up to the soft
     * cap (fewer instances for players to be spread over); every other role takes the emptiest.
     */
    public Optional<Backend> pick(String role, String avoidInstance) {
        List<Backend> candidates = linked.values().stream()
            .filter(b -> b.role().equals(role) && !b.instance().equals(avoidInstance))
            .sorted(Comparator.comparing(Backend::instance))
            .toList();
        if (candidates.isEmpty()) return Optional.empty();
        if (role.equals("lobby")) {
            for (Backend b : candidates) {
                if (b.players() < lobbySoftCap) return Optional.of(b);
            }
        }
        return candidates.stream().min(Comparator.comparingInt(Backend::players));
    }

    /** Per role and per instance player counts, sent to every backend once a second. */
    public JsonObject snapshot() {
        JsonObject roles = new JsonObject();
        JsonObject instances = new JsonObject();
        for (Backend b : linked.values()) {
            int players = b.players();
            roles.addProperty(b.role(), (roles.has(b.role()) ? roles.get(b.role()).getAsInt() : 0) + players);
            JsonObject i = new JsonObject();
            i.addProperty("role", b.role());
            i.addProperty("players", players);
            instances.add(b.instance(), i);
        }
        JsonObject body = new JsonObject();
        body.addProperty("total", proxy.getPlayerCount());
        body.add("roles", roles);
        body.add("instances", instances);
        return body;
    }

    /**
     * A cheap value that changes when anything the network view shows changes (the player count, a
     * linked backend, its role, its player count). The proxy only broadcasts when this differs, so
     * a quiet network does not send an unchanged snapshot every second; the sum is order
     * independent because backends live in a concurrent map.
     */
    public int fingerprint() {
        int hash = proxy.getPlayerCount();
        for (Backend b : linked.values()) {
            hash += b.instance().hashCode() * 31 + b.role().hashCode() * 7 + b.players();
        }
        return hash;
    }
}
