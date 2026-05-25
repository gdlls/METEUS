package org.qoneq.minestom.proxy;

import net.minestom.server.Auth;

public final class ProxyAuthFactory {
    private ProxyAuthFactory() {
    }

    public static Auth createAuth(ProxySettings settings) {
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
                System.out.println("[PROXY] Running without proxy forwarding.");
                yield new Auth.Offline();
            }
        };
    }

    private static Auth createVelocityAuth(ProxySettings settings) {
        String secret = settings.forwardingSecret();
        if (secret == null || secret.isBlank()) {
            System.err.println("[PROXY] Velocity/Meteus forwarding secret is empty. Falling back to offline auth.");
            return new Auth.Offline();
        }

        System.out.println("[PROXY] Modern forwarding enabled.");
        return new Auth.Velocity(secret);
    }
}
