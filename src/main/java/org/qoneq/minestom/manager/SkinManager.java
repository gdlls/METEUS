package org.qoneq.minestom.manager;

import net.minestom.server.entity.PlayerSkin;
import org.qoneq.minestom.util.SafeLog;

import java.time.Duration;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/**
 * Bounded Mojang skin lookup service with request coalescing.
 */
public final class SkinManager implements AutoCloseable {
    private static final long SUCCESS_TTL_NANOS =
            Duration.ofMinutes(15).toNanos();
    private static final long FAILURE_TTL_NANOS =
            Duration.ofMinutes(1).toNanos();
    private static final int WORKERS = Math.clamp(
            Runtime.getRuntime().availableProcessors() / 2, 2, 8);

    private final Map<String, CacheEntry> cache = new ConcurrentHashMap<>();
    private final Map<String, CompletableFuture<PlayerSkin>> inFlight =
            new ConcurrentHashMap<>();
    private final ExecutorService executor = Executors.newFixedThreadPool(
            WORKERS,
            Thread.ofPlatform().daemon().name("skin-fetch-", 0).factory());

    public CompletableFuture<PlayerSkin> fetchSkin(String username) {
        if (username == null || !username.matches("[A-Za-z0-9_]{1,16}")) {
            return CompletableFuture.completedFuture(null);
        }

        String key = username.toLowerCase(Locale.ROOT);
        CacheEntry cached = cache.get(key);
        long now = System.nanoTime();
        if (cached != null && now < cached.expiresAtNanos()) {
            return CompletableFuture.completedFuture(cached.skin());
        }
        if (cached != null) cache.remove(key, cached);

        CompletableFuture<PlayerSkin> candidate = new CompletableFuture<>();
        CompletableFuture<PlayerSkin> existing =
                inFlight.putIfAbsent(key, candidate);
        if (existing != null) return existing;

        executor.execute(() -> {
            PlayerSkin skin = null;
            try {
                skin = PlayerSkin.fromUsername(username);
            } catch (Throwable failure) {
                SafeLog.warn("Mojang skin lookup failed for " + username,
                        failure);
            } finally {
                long ttl = skin == null
                        ? FAILURE_TTL_NANOS
                        : SUCCESS_TTL_NANOS;
                cache.put(key, new CacheEntry(
                        skin, System.nanoTime() + ttl));
                candidate.complete(skin);
                inFlight.remove(key, candidate);
            }
        });
        return candidate;
    }

    @Override
    public void close() {
        executor.shutdown();
        try {
            if (!executor.awaitTermination(5, TimeUnit.SECONDS)) {
                executor.shutdownNow();
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            executor.shutdownNow();
        }
    }

    private record CacheEntry(PlayerSkin skin, long expiresAtNanos) {
    }
}
