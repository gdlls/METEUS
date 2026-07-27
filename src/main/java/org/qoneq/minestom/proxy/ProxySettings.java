package org.qoneq.minestom.proxy;

import org.qoneq.minestom.config.Config;

import java.util.Arrays;
import java.util.List;

public record ProxySettings(
        ProxyMode mode,
        String forwardingSecret,
        boolean haproxyProtocol,
        boolean tcpShieldEnabled,
        List<String> trustedProxyCidrs,
        boolean clusterEnabled,
        ClusterRole clusterRole,
        String serverId,
        String lobbyServer,
        int gracefulShutdownSeconds
) {
    public ProxySettings withForwardingSecret(String secret) {
        return new ProxySettings(mode, secret, haproxyProtocol, tcpShieldEnabled,
                trustedProxyCidrs, clusterEnabled, clusterRole, serverId, lobbyServer,
                gracefulShutdownSeconds);
    }

    public static ProxySettings fromConfig(Config config) {
        String legacyVelocitySecret = config.getString("proxy.velocity-secret", "");
        String forwardingSecret = config.getString("proxy.forwarding-secret", legacyVelocitySecret);

        return new ProxySettings(
                ProxyMode.fromConfig(config.getString("proxy.type", "none")),
                forwardingSecret,
                config.getBoolean("proxy.haproxy-protocol", false),
                config.getBoolean("proxy.tcpshield.enabled", false),
                List.copyOf(Arrays.asList(config.getStringList("proxy.tcpshield.allowed-cidrs"))),
                config.getBoolean("cluster.enabled", false),
                ClusterRole.fromConfig(config.getString("cluster.role", "backend")),
                config.getString("cluster.server-id", "pvp-1"),
                config.getString("cluster.lobby-server", "lobby-1"),
                config.getInt("cluster.graceful-shutdown-seconds", 30)
        );
    }

    public boolean needsModernForwardingSecret() {
        return mode == ProxyMode.VELOCITY || mode == ProxyMode.METEUS;
    }
}
