package org.qoneq.minestom.proxy;

public enum ClusterRole {
    BACKEND,
    PROXY,
    STANDALONE;

    public static ClusterRole fromConfig(String value) {
        if (value == null || value.isBlank()) {
            return BACKEND;
        }
        return switch (value.trim().toLowerCase()) {
            case "proxy" -> PROXY;
            case "standalone", "single" -> STANDALONE;
            default -> BACKEND;
        };
    }
}
