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
 *
 * <p>Only a database that cannot be reached is worth waiting for. A match the database refuses (a
 * constraint, bad data) would be refused again forever, and the drain stops at the first failure, so
 * one such match used to hold back every match spooled after it: those are set aside as
 * {@code <id>.failed} (with the reason in {@code <id>.failed.txt}) and the drain goes on.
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
                showRewards(match);
                return true;
            }
            if (!unreachable(error)) {
                core.getLogger().severe("Match " + match.matchId() + " was refused by the database (" + rootCause(error) + "); set aside as .failed");
                setAside(match.matchId(), GSON.toJson(match), error);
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

    /** The rewards were written with the match; online players see them without a profile reload (main thread). */
    private void showRewards(Match match) {
        if (match.participants().stream().noneMatch(p -> p.coins() != 0) || !core.isEnabled()) return;
        Bukkit.getScheduler().runTask(core, () -> match.participants().stream().filter(p -> p.coins() != 0)
            .forEach(p -> core.profiles().adjustCoins(p.uuid(), p.coins())));
    }

    /**
     * True when the database could not be reached (worth retrying): connection problems (SQL state
     * class 08, a pool timeout), the server shutting down or out of connections, or a transaction that
     * lost a serialization race. Anything else is the database refusing this match.
     */
    static boolean unreachable(Throwable error) {
        for (Throwable t = error; t != null; t = t.getCause()) {
            if (t instanceof java.sql.SQLTransientException || t instanceof java.sql.SQLRecoverableException
                || t instanceof java.sql.SQLNonTransientConnectionException || t instanceof java.net.ConnectException
                || t instanceof java.net.SocketException || t instanceof java.io.EOFException) {
                return true;
            }
            if (t instanceof java.sql.SQLException sql && sql.getSQLState() != null) {
                String state = sql.getSQLState();
                if (state.startsWith("08") || state.startsWith("57P") || state.equals("53300") || state.equals("40001") || state.equals("40P01")) {
                    return true;
                }
                return false;
            }
        }
        return true; // no database answer at all (e.g. the pool could not even be asked): keep it
    }

    private static String rootCause(Throwable error) {
        Throwable t = error;
        while (t.getCause() != null && t.getCause() != t) t = t.getCause();
        return t.toString();
    }

    private void setAside(java.util.UUID matchId, String json, Throwable error) {
        try {
            Files.createDirectories(spool);
            Files.writeString(spool.resolve(matchId + ".failed"), json, StandardCharsets.UTF_8);
            Files.writeString(spool.resolve(matchId + ".failed.txt"), rootCause(error), StandardCharsets.UTF_8);
        } catch (IOException io) {
            core.getLogger().severe("Match " + matchId + " could not be set aside: " + io);
        }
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
                    showRewards(match);
                } catch (RuntimeException e) {
                    if (unreachable(e)) return; // still down; try again later
                    core.getLogger().severe("Spooled match " + match.matchId() + " was refused by the database (" + rootCause(e) + "); set aside as .failed");
                    setAside(match.matchId(), GSON.toJson(match), e);
                    Files.deleteIfExists(file);
                }
            }
        } catch (IOException e) {
            core.getLogger().warning("match spool: " + e);
        } finally {
            draining.set(false);
        }
    }
}
