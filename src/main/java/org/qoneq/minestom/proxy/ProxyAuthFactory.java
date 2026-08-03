package org.qoneq.minestom.proxy;

import net.minestom.server.Auth;

public final class ProxyAuthFactory {
    private ProxyAuthFactory() {
    }

    public static Auth createAuth(ProxySettings settings, boolean standaloneOnlineMode) {
        System.out.println("[PROXY] Mode: " + settings.mode().name().toLowerCase()
                + ", cluster role: " + settings.clusterRole().name().toLowerCase()
                + ", server id: " + settings.serverId());

        if (settings.haproxyProtocol()) {
            System.out.println("[PROXY] HAProxy PROXY protocol is reserved for the Meteus proxy edge.");
        }
        if (settings.tcpShieldEnabled()) {
            System.out.println("[PROXY] TCPShield allowlist entries: " + settings.trustedProxyCidrs().size());
        }

        return switch (settings.mode()) {
            case VELOCITY, METEUS -> createVelocityAuth(settings);
            case BUNGEECORD -> {
                System.out.println("[PROXY] BungeeCord forwarding enabled.");
                yield new Auth.Bungee();
            }
            case NONE -> {
                if (standaloneOnlineMode) {
                    System.out.println("[PROXY] Running without proxy forwarding using Mojang online auth.");
                    yield new Auth.Online();
                }
                System.err.println("[PROXY] Standalone offline auth enabled; player identities are not verified.");
                yield new Auth.Offline();
            }
        };
    }

    private static Auth createVelocityAuth(ProxySettings settings) {
        String secret = settings.forwardingSecret();
        if (secret == null || secret.isBlank()) {
            throw new IllegalStateException(
                    "[PROXY] Velocity/Meteus forwarding secret is empty. "
                            + "Set proxy.forwarding-secret, enable the embedded proxy runtime, "
                            + "or use proxy.type: none for standalone mode.");
        }
        // 1-12: 16자 미만은 무차별 대입에 취약 (특히 LAN/내부망). 표준은
        // `openssl rand -base64 32`로 생성된 44자 base64.
        if (secret.length() < 16) {
            throw new IllegalStateException(
                    "[PROXY] Velocity forwarding secret is too short (min 16 chars). "
                            + "Generate a strong secret with `openssl rand -base64 32`.");
        }

        System.out.println("[PROXY] Modern forwarding enabled.");
        return new Auth.Velocity(secret);
    }
}
