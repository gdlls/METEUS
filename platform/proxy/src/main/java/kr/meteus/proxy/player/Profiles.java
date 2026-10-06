package kr.meteus.proxy.player;

import java.time.Instant;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerRecord;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PunishmentRepository;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.rank.Rank;

/** What the proxy keeps about online players: their record (rank, settings) and active mute. */
public final class Profiles {
    private final PlayerRepository players;
    private final PunishmentRepository punishments;
    private final Map<UUID, PlayerRecord> records = new ConcurrentHashMap<>();
    private final Map<UUID, Punishment> mutes = new ConcurrentHashMap<>();

    public Profiles(PlayerRepository players, PunishmentRepository punishments) {
        this.players = players;
        this.punishments = punishments;
    }

    /** Loads (or reloads) the record and mute of a player. */
    public CompletableFuture<PlayerRecord> load(UUID uuid) {
        CompletableFuture<PlayerRecord> record = players.load(uuid).thenApply(r -> r.orElseThrow(
            () -> new IllegalStateException("no player row for " + uuid)));
        CompletableFuture<Optional<Punishment>> mute = punishments.activeMute(uuid);
        return record.thenCombine(mute, (r, m) -> {
            records.put(uuid, r);
            m.ifPresentOrElse(p -> mutes.put(uuid, p), () -> mutes.remove(uuid));
            return r;
        });
    }

    public void forget(UUID uuid) {
        records.remove(uuid);
        mutes.remove(uuid);
    }

    public Optional<PlayerRecord> get(UUID uuid) {
        return Optional.ofNullable(records.get(uuid));
    }

    public Rank rank(UUID uuid) {
        PlayerRecord record = records.get(uuid);
        return record == null ? Rank.DEFAULT : record.rank(Instant.now());
    }

    /** The active mute, dropping it once it has expired. */
    public Optional<Punishment> mute(UUID uuid) {
        Punishment mute = mutes.get(uuid);
        if (mute != null && mute.expiresAt() != null && mute.expiresAt().isBefore(Instant.now())) {
            mutes.remove(uuid, mute);
            return Optional.empty();
        }
        return Optional.ofNullable(mute);
    }

    public void setMute(UUID uuid, Punishment mute) {
        if (mute == null) mutes.remove(uuid);
        else mutes.put(uuid, mute);
    }
}
