package kr.meteus.proxy.net;

import com.google.gson.JsonObject;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import com.velocitypowered.api.proxy.server.ServerInfo;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;

/**
 * The backends the proxy can send players to, and how it chooses one.
 *
 * <p>A backend registers itself: when it links (control link handshake) the proxy adds it to
 * Velocity under its instance id with the port it reported, so instances can be added or replaced
 * without editing velocity.toml or restarting the proxy. Every second the backend reports its state
 * ({@code STARTING} until the server has finished loading, {@code OPEN}, {@code DRAINING},
 * {@code STOPPING}), its player count, its soft and hard caps and its tick time.
 *
 * <p>Routing only uses backends that are {@code OPEN}, have reported within {@link #STALE_NANOS}
 * and are not drained by an operator. Among those, servers of a role are filled one at a time up to
 * their soft cap (players stay together, so matches fill); when every server is past its soft cap
 * the least loaded one under its hard cap takes the player. A server whose tick time has stayed high
 * is used only when no healthy one is left. Players on their way to a server count against it (a
 * reservation, cleared when they arrive or after {@link #RESERVATION_NANOS}), so a burst of joins is
 * spread instead of all landing on the server that looked empty a moment ago.
 */
public final class Backends {
    public enum State { STARTING, OPEN, DRAINING, STOPPING }

    static final long STALE_NANOS = TimeUnit.SECONDS.toNanos(5);
    static final long RESERVATION_NANOS = TimeUnit.SECONDS.toNanos(15);
    static final long OVERLOAD_NANOS = TimeUnit.SECONDS.toNanos(10);
    static final double OVERLOAD_MSPT = 40.0;
    static final double RECOVERED_MSPT = 30.0;

    /** One linked backend and what it last reported. */
    public static final class Backend {
        private final String instance;
        private final String role;
        private final RegisteredServer server;
        private volatile State state = State.STARTING;
        private volatile int reportedPlayers;
        private volatile int softCap;
        private volatile int maxPlayers;
        private volatile double mspt;
        private volatile long lastStatus;
        private volatile long highMsptSince;
        private volatile boolean drained;

        Backend(String instance, String role, RegisteredServer server) {
            this.instance = instance;
            this.role = role;
            this.server = server;
        }

        public String instance() { return instance; }

        public String role() { return role; }

        public RegisteredServer server() { return server; }

        public State state() { return state; }

        public double mspt() { return mspt; }

        public boolean drained() { return drained; }

        /** Players on it as Velocity sees them (or as it reported, whichever is higher). */
        public int players() {
            return Math.max(server.getPlayersConnected().size(), reportedPlayers);
        }

        public int softCap() { return softCap; }

        public int maxPlayers() { return maxPlayers; }

        boolean fresh(long now) {
            return lastStatus != 0 && now - lastStatus < STALE_NANOS;
        }

        /** Takes new players: open, not drained and heard from recently. */
        public boolean routable() {
            return state == State.OPEN && !drained && fresh(System.nanoTime());
        }

        boolean overloaded(long now) {
            return highMsptSince != 0 && now - highMsptSince > OVERLOAD_NANOS;
        }
    }

    private record Reservation(String instance, long until) {}

    private final ProxyServer proxy;
    private final int lobbySoftCap;
    private final Map<String, Backend> linked = new ConcurrentHashMap<>();
    private final Map<UUID, Reservation> reservations = new ConcurrentHashMap<>();

    public Backends(ProxyServer proxy, int lobbySoftCap) {
        this.proxy = proxy;
        this.lobbySoftCap = lobbySoftCap;
    }

    /**
     * Registers a linked backend, adding it to Velocity when it is not known yet (or moving it when
     * it came back on another port). The address is the one the link came from.
     */
    public Backend linked(String instance, String role, InetAddress address, int port) {
        RegisteredServer server = proxy.getServer(instance).orElse(null);
        InetSocketAddress wanted = port > 0 ? new InetSocketAddress(address, port) : null;
        if (wanted != null && (server == null || !sameAddress(server.getServerInfo().getAddress(), wanted))) {
            if (server != null && server.getPlayersConnected().isEmpty()) proxy.unregisterServer(server.getServerInfo());
            if (server == null || server.getPlayersConnected().isEmpty()) server = proxy.registerServer(new ServerInfo(instance, wanted));
        }
        if (server == null) return null;
        Backend backend = new Backend(instance, role, server);
        Backend previous = linked.put(instance, backend);
        if (previous != null) backend.drained = previous.drained; // an operator drain survives a reconnect
        return backend;
    }

    private static boolean sameAddress(InetSocketAddress a, InetSocketAddress b) {
        return a.getPort() == b.getPort() && (a.getAddress() == null || b.getAddress() == null || a.getAddress().equals(b.getAddress()));
    }

    public void unlinked(String instance) {
        linked.remove(instance);
    }

    /** A status report: {@code {state, players, softCap, maxPlayers, mspt}}. */
    public void status(String instance, JsonObject body) {
        Backend b = linked.get(instance);
        if (b == null) return;
        long now = System.nanoTime();
        try {
            b.state = State.valueOf(body.get("state").getAsString().toUpperCase(Locale.ROOT));
        } catch (RuntimeException e) {
            b.state = State.OPEN;
        }
        b.reportedPlayers = body.has("players") ? body.get("players").getAsInt() : 0;
        b.maxPlayers = body.has("maxPlayers") ? body.get("maxPlayers").getAsInt() : 0;
        int soft = body.has("softCap") ? body.get("softCap").getAsInt() : 0;
        if (soft <= 0) soft = b.role.equals("lobby") ? lobbySoftCap : b.maxPlayers;
        b.softCap = b.maxPlayers > 0 ? Math.min(soft, b.maxPlayers) : soft;
        b.mspt = body.has("mspt") ? body.get("mspt").getAsDouble() : 0;
        if (b.mspt > OVERLOAD_MSPT) {
            if (b.highMsptSince == 0) b.highMsptSince = now;
        } else if (b.mspt < RECOVERED_MSPT) {
            b.highMsptSince = 0;
        }
        b.lastStatus = now;
    }

    /** An operator closes (true) or reopens (false) a backend for new players. */
    public boolean drain(String instance, boolean on) {
        Backend b = linked.get(instance);
        if (b == null) return false;
        b.drained = on;
        return true;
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

    /** Backends sorted by instance id with numbers compared as numbers (lobby-2 before lobby-10). */
    static final Comparator<Backend> ORDER = (a, b) -> naturalCompare(a.instance, b.instance);

    static int naturalCompare(String a, String b) {
        int i = 0, j = 0;
        while (i < a.length() && j < b.length()) {
            char ca = a.charAt(i), cb = b.charAt(j);
            if (Character.isDigit(ca) && Character.isDigit(cb)) {
                int si = i, sj = j;
                while (i < a.length() && Character.isDigit(a.charAt(i))) i++;
                while (j < b.length() && Character.isDigit(b.charAt(j))) j++;
                long na = Long.parseLong(a.substring(si, Math.min(i, si + 18)));
                long nb = Long.parseLong(b.substring(sj, Math.min(j, sj + 18)));
                if (na != nb) return Long.compare(na, nb);
            } else {
                if (ca != cb) return Character.compare(ca, cb);
                i++;
                j++;
            }
        }
        return Integer.compare(a.length() - i, b.length() - j);
    }

    /** Players counted against a backend: on it, plus those on their way (except {@code who}). */
    int load(Backend b, UUID who, long now) {
        int incoming = 0;
        for (Map.Entry<UUID, Reservation> e : reservations.entrySet()) {
            Reservation r = e.getValue();
            if (r.until < now) {
                reservations.remove(e.getKey(), r);
            } else if (r.instance.equals(b.instance) && !e.getKey().equals(who)) {
                incoming++;
            }
        }
        return b.players() + incoming;
    }

    /** {@link #pick(String, String, UUID)} without a player to reserve for. */
    public Optional<Backend> pick(String role, String avoidInstance) {
        return pick(role, avoidInstance, null);
    }

    /**
     * The backend of {@code role} a player should go to (see the class comment), never
     * {@code avoidInstance}; reserves a seat for {@code who} when given. Empty when no backend of
     * the role can take a player.
     */
    public Optional<Backend> pick(String role, String avoidInstance, UUID who) {
        long now = System.nanoTime();
        List<Backend> candidates = new ArrayList<>();
        for (Backend b : linked.values()) {
            if (b.role.equals(role) && !b.instance.equals(avoidInstance) && b.state == State.OPEN && !b.drained && b.fresh(now)) {
                candidates.add(b);
            }
        }
        if (candidates.isEmpty()) return Optional.empty();
        candidates.sort(ORDER);
        Backend chosen = null;
        // 1. healthy servers in order, up to their soft cap
        for (Backend b : candidates) {
            if (!b.overloaded(now) && load(b, who, now) < cap(b.softCap, b)) {
                chosen = b;
                break;
            }
        }
        // 2. the least loaded under its hard cap, healthy ones first
        if (chosen == null) {
            int best = Integer.MAX_VALUE;
            boolean bestOverloaded = true;
            for (Backend b : candidates) {
                int load = load(b, who, now);
                if (load >= cap(b.maxPlayers, b)) continue;
                boolean overloaded = b.overloaded(now);
                if ((bestOverloaded && !overloaded) || (overloaded == bestOverloaded && load < best)) {
                    chosen = b;
                    best = load;
                    bestOverloaded = overloaded;
                }
            }
        }
        if (chosen == null) return Optional.empty();
        if (who != null) reservations.put(who, new Reservation(chosen.instance, now + RESERVATION_NANOS));
        return Optional.of(chosen);
    }

    private static int cap(int value, Backend b) {
        return value > 0 ? value : Integer.MAX_VALUE;
    }

    /** The player arrived somewhere or left: their reservation no longer counts. */
    public void arrived(UUID who) {
        reservations.remove(who);
    }

    /** Per role and per instance player counts and states, sent to every backend. */
    public JsonObject snapshot() {
        JsonObject roles = new JsonObject();
        JsonObject instances = new JsonObject();
        for (Backend b : linked.values()) {
            int players = b.players();
            roles.addProperty(b.role(), (roles.has(b.role()) ? roles.get(b.role()).getAsInt() : 0) + players);
            JsonObject i = new JsonObject();
            i.addProperty("role", b.role());
            i.addProperty("players", players);
            i.addProperty("open", b.routable());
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
     * linked backend, its role, its player count, whether it takes players). The proxy only
     * broadcasts when this differs; the sum is order independent because backends live in a map.
     */
    public int fingerprint() {
        int hash = proxy.getPlayerCount();
        for (Backend b : linked.values()) {
            hash += b.instance().hashCode() * 31 + b.role().hashCode() * 7 + b.players() + (b.routable() ? 1 << 20 : 0);
        }
        return hash;
    }
}
