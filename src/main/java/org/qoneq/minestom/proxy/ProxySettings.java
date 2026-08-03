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
        int gracefulShutdownSeconds,
        // 5-1: secret rotation window. previousSecret는 rotation 중 양립 기간 동안만 유효.
        // Minestom Auth.Velocity는 single secret만 지원하므로 실제 swap은 서버 재시작 필요.
        // 이 필드는 rotation 시점 추적 + CLI 명령에 사용.
        String previousSecret,
        long rotationStartedAtMillis
) {
    public ProxySettings withForwardingSecret(String secret) {
        return new ProxySettings(mode, secret, haproxyProtocol, tcpShieldEnabled,
                trustedProxyCidrs, clusterEnabled, clusterRole, serverId, lobbyServer,
                gracefulShutdownSeconds, previousSecret, rotationStartedAtMillis);
    }

    /**
     * 5-1: 새 secret으로 교체. 이전 secret은 previousSecret에 보관 (rotation window용).
     * 실제 Auth.Velocity swap은 서버 재시작 시 적용됨 (Minestom 한계).
     */
    public ProxySettings withRotatedSecret(String newSecret) {
        return new ProxySettings(mode, newSecret, haproxyProtocol, tcpShieldEnabled,
                trustedProxyCidrs, clusterEnabled, clusterRole, serverId, lobbyServer,
                gracefulShutdownSeconds, this.forwardingSecret, System.currentTimeMillis());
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
                config.getInt("cluster.graceful-shutdown-seconds", 30),
                config.getString("proxy.previous-secret", null),
                0L
        );
    }

    public boolean needsModernForwardingSecret() {
        return mode == ProxyMode.VELOCITY || mode == ProxyMode.METEUS;
    }

    /** 5-1: rotation 진행 중인지. */
    public boolean isRotating() {
        return previousSecret != null && !previousSecret.isBlank();
    }
}
