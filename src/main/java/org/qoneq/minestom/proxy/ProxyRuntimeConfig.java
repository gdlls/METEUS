package org.qoneq.minestom.proxy;

import org.qoneq.minestom.config.Config;

import java.time.Duration;
import java.util.ArrayList;
import java.util.List;

public record ProxyRuntimeConfig(
        String bindHost,
        int bindPort,
        String defaultBackendGroup,
        boolean haproxyProtocol,
        int connectTimeoutMillis,
        int healthIntervalSeconds,
        List<BackendEndpoint> backends
) {
    public static ProxyRuntimeConfig fromConfig(Config config) {
        List<BackendEndpoint> endpoints = new ArrayList<>();
        for (String rawBackend : config.getStringList("proxy.backends")) {
            if (rawBackend == null || rawBackend.isBlank()) {
                continue;
            }
            endpoints.add(BackendEndpoint.parse(rawBackend));
        }

        if (endpoints.isEmpty()) {
            endpoints.add(new BackendEndpoint("pvp-1", "127.0.0.1", 48029, "lobby"));
        }

        return new ProxyRuntimeConfig(
                config.getString("proxy.bind-host", "0.0.0.0"),
                config.getInt("proxy.bind-port", 48108),
                config.getString("proxy.default-backend-group", "lobby"),
                config.getBoolean("proxy.haproxy-protocol", false),
                config.getInt("proxy.connect-timeout-millis", 2000),
                config.getInt("proxy.health-interval-seconds", 3),
                List.copyOf(endpoints)
        );
    }

    public Duration connectTimeout() {
        return Duration.ofMillis(connectTimeoutMillis);
    }

    public Duration healthInterval() {
        return Duration.ofSeconds(healthIntervalSeconds);
    }
}
