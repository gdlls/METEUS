package org.qoneq.minestom.proxy;

import java.io.IOException;
import java.net.Socket;
import java.time.Duration;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Optional;
import java.util.concurrent.CopyOnWriteArrayList;

public final class BackendRegistry {
    private final List<BackendEndpoint> backends = new CopyOnWriteArrayList<>();
    private final Duration connectTimeout;

    public BackendRegistry(List<BackendEndpoint> backends, Duration connectTimeout) {
        this.backends.addAll(backends);
        this.connectTimeout = connectTimeout;
    }

    public List<BackendEndpoint> backends() {
        return List.copyOf(backends);
    }

    public Optional<BackendEndpoint> select(String group) {
        String desiredGroup = group == null || group.isBlank() ? "default" : group;
        return backends.stream()
                .filter(BackendEndpoint::healthy)
                .filter(backend -> backend.group().equalsIgnoreCase(desiredGroup))
                .min(Comparator.comparingInt(BackendEndpoint::activeConnections))
                .or(() -> backends.stream()
                        .filter(BackendEndpoint::healthy)
                        .min(Comparator.comparingInt(BackendEndpoint::activeConnections)));
    }

    public void checkHealth() {
        for (BackendEndpoint backend : backends) {
            backend.healthy(canConnect(backend));
        }
    }

    private boolean canConnect(BackendEndpoint backend) {
        try (Socket socket = new Socket()) {
            socket.connect(backend.address(), (int) connectTimeout.toMillis());
            return true;
        } catch (IOException ignored) {
            return false;
        }
    }

    public String describe() {
        List<String> lines = new ArrayList<>();
        for (BackendEndpoint backend : backends) {
            lines.add(" - " + backend + ", active=" + backend.activeConnections());
        }
        return String.join(System.lineSeparator(), lines);
    }
}
