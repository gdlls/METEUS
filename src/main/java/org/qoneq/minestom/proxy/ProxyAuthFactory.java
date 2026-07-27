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

        System.out.println("[PROXY] Modern forwarding enabled.");
        return new Auth.Velocity(secret);
    }
}
