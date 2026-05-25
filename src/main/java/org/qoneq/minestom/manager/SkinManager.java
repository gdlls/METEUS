package org.qoneq.minestom.manager;

import net.minestom.server.entity.PlayerSkin;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.Map;

public class SkinManager {
    private final Map<String, PlayerSkin> skinCache = new ConcurrentHashMap<>();

    public CompletableFuture<PlayerSkin> fetchSkin(String username) {
        // Always fetch fresh skin to avoid cache issues on rejoin
        return CompletableFuture.supplyAsync(() -> {
            try {
                PlayerSkin skin = PlayerSkin.fromUsername(username);
                return skin;
            } catch (Exception e) {
                e.printStackTrace();
                return null;
            }
        });
    }
}
