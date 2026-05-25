package org.qoneq.minestom.proxy;

import java.net.InetSocketAddress;
import java.time.Instant;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

public final class BackendEndpoint {
    private final String id;
    private final String host;
    private final int port;
    private final String group;
    private final AtomicBoolean healthy = new AtomicBoolean(true);
    private final AtomicInteger activeConnections = new AtomicInteger();
    private final AtomicReference<Instant> lastHealthChange = new AtomicReference<>(Instant.now());

    public BackendEndpoint(String id, String host, int port, String group) {
        this.id = id;
        this.host = host;
        this.port = port;
        this.group = group == null || group.isBlank() ? "default" : group.toLowerCase(Locale.ROOT);
    }

    public static BackendEndpoint parse(String raw) {
        String[] parts = raw.split("\\|");
        if (parts.length < 3) {
            throw new IllegalArgumentException("Backend must be id|host|port or id|host|port|group: " + raw);
        }
        String group = parts.length >= 4 ? parts[3].trim() : "default";
        return new BackendEndpoint(parts[0].trim(), parts[1].trim(), Integer.parseInt(parts[2].trim()), group);
    }

    public String id() {
        return id;
    }

    public String host() {
        return host;
    }

    public int port() {
        return port;
    }

    public String group() {
        return group;
    }

    public InetSocketAddress address() {
        return new InetSocketAddress(host, port);
    }

    public boolean healthy() {
        return healthy.get();
    }

    public void healthy(boolean value) {
        boolean previous = healthy.getAndSet(value);
        if (previous != value) {
            lastHealthChange.set(Instant.now());
        }
    }

    public int activeConnections() {
        return activeConnections.get();
    }

    public void incrementConnections() {
        activeConnections.incrementAndGet();
    }

    public void decrementConnections() {
        activeConnections.updateAndGet(value -> Math.max(0, value - 1));
    }

    public Instant lastHealthChange() {
        return lastHealthChange.get();
    }

    @Override
    public String toString() {
        return id + "(" + host + ":" + port + ", group=" + group + ", healthy=" + healthy() + ")";
    }
}
