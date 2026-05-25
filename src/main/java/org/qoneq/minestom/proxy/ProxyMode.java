package org.qoneq.minestom.proxy;

public enum ProxyMode {
    NONE,
    VELOCITY,
    BUNGEECORD,
    METEUS;

    public static ProxyMode fromConfig(String value) {
        if (value == null || value.isBlank()) {
            return NONE;
        }
        return switch (value.trim().toLowerCase()) {
            case "velocity" -> VELOCITY;
            case "bungee", "bungeecord" -> BUNGEECORD;
            case "meteus", "custom", "internal" -> METEUS;
            default -> NONE;
        };
    }
}
