package kr.meteus.core.stats;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonDeserializer;
import com.google.gson.JsonPrimitive;
import com.google.gson.JsonSerializer;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.time.Instant;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.atomic.AtomicBoolean;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.data.StatsRepository.Match;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;

/**
 * Writes finished matches. When PostgreSQL does not answer, the match goes to a spool file and is
 * retried every 30 seconds (and at the next start); the match id makes the retry safe, so a short
 * database outage loses nothing and never stops a game.
 */
public final class MatchRecorder {
    private static final Gson GSON = new GsonBuilder()
        .registerTypeAdapter(Instant.class, (JsonSerializer<Instant>) (v, t, c) -> new JsonPrimitive(v.toString()))
        .registerTypeAdapter(Instant.class, (JsonDeserializer<Instant>) (j, t, c) -> Instant.parse(j.getAsString()))
        .create();

    private final MeteusCore core;
    private final StatsRepository stats;
    private final Path spool;
    private final AtomicBoolean draining = new AtomicBoolean();

    public MatchRecorder(MeteusCore core, StatsRepository stats) {
        this.core = core;
        this.stats = stats;
        this.spool = Path.of("spool", "matches").toAbsolutePath();
        Bukkit.getScheduler().runTaskTimerAsynchronously(core, this::drain, 20L * 10, 20L * 30);
    }

    /** Records the match; completes true once it is stored or safely spooled. */
    public CompletableFuture<Boolean> record(Match match) {
        return stats.record(match).handle((stored, error) -> {
            if (error == null) {
                // The reward was written by the same transaction; show it without re-reading the profile.
                match.participants().stream().filter(p -> p.coins() != 0)
                    .forEach(p -> core.profiles().adjustCoins(p.uuid(), p.coins()));
                return true;
            }
            core.getLogger().warning("Match " + match.matchId() + " could not be written now (" + error.getCause() + "); spooled");
            try {
                Files.createDirectories(spool);
                Path tmp = spool.resolve(match.matchId() + ".tmp");
                Files.writeString(tmp, GSON.toJson(match), StandardCharsets.UTF_8);
                Files.move(tmp, spool.resolve(match.matchId() + ".json"), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
                return true;
            } catch (IOException io) {
                core.getLogger().severe("Match " + match.matchId() + " could not be spooled: " + io);
                return false;
            }
        });
    }

    /** Retries spooled matches (off the main thread). */
    public void drain() {
        if (!Files.isDirectory(spool) || !draining.compareAndSet(false, true)) return;
        try (DirectoryStream<Path> files = Files.newDirectoryStream(spool, "*.json")) {
            for (Path file : files) {
                Match match;
                try {
                    match = GSON.fromJson(Files.readString(file, StandardCharsets.UTF_8), Match.class);
                } catch (Exception e) {
                    core.getLogger().severe("Corrupted match spool file " + file.getFileName() + ", renaming to .corrupt: " + e);
                    try {
                        Files.move(file, spool.resolve(file.getFileName().toString() + ".corrupt"), StandardCopyOption.REPLACE_EXISTING);
                    } catch (IOException ignored) {}
                    continue;
                }
                try {
                    stats.record(match).join();
                    Files.delete(file);
                    core.getLogger().info("Spooled match " + match.matchId() + " written");
                } catch (RuntimeException e) {
                    return; // still down; try again later
                }
            }
        } catch (IOException e) {
            core.getLogger().warning("match spool: " + e);
        } finally {
            draining.set(false);
        }
    }
}
