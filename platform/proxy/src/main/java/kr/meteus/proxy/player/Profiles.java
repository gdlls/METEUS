package kr.meteus.proxy.player;

import java.time.Instant;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerRecord;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.ProfileSnapshot;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.rank.Rank;

/**
 * What the proxy keeps about online players: one snapshot each (record, mute, blocks), taken by the
 * single login query. The same snapshot is pushed to a backend right before the player is routed
 * there, so a server move costs the backend no database query at all.
 */
public final class Profiles {
    private final PlayerRepository players;
    private final Map<UUID, ProfileSnapshot> states = new ConcurrentHashMap<>();

    public Profiles(PlayerRepository players) {
        this.players = players;
    }

    /** Takes what the login query returned for this player. */
    public void accept(PlayerRepository.LoginState state) {
        states.put(state.profile().record().uuid(), state.profile());
    }

    /** Reloads (or reloads after a change) one player with a single query. */
    public CompletableFuture<PlayerRecord> load(UUID uuid) {
        return players.loadFull(uuid).thenApply(loaded -> {
            ProfileSnapshot snapshot = loaded.orElseThrow(() -> new IllegalStateException("no player row for " + uuid));
            states.put(uuid, snapshot);
            return snapshot.record();
        });
    }

    public void forget(UUID uuid) {
        states.remove(uuid);
    }

    public Optional<PlayerRecord> get(UUID uuid) {
        ProfileSnapshot snapshot = states.get(uuid);
        return snapshot == null ? Optional.empty() : Optional.of(snapshot.record());
    }

    /** The whole snapshot, for pushing it to a backend. */
    public Optional<ProfileSnapshot> snapshot(UUID uuid) {
        return Optional.ofNullable(states.get(uuid));
    }

    public Rank rank(UUID uuid) {
        ProfileSnapshot snapshot = states.get(uuid);
        return snapshot == null ? Rank.DEFAULT : snapshot.record().rank(Instant.now());
    }

    /** The active mute, dropping it once it has expired. */
    public Optional<Punishment> mute(UUID uuid) {
        ProfileSnapshot snapshot = states.get(uuid);
        if (snapshot == null || snapshot.mute() == null) return Optional.empty();
        Punishment mute = snapshot.mute();
        if (mute.expiresAt() != null && mute.expiresAt().isBefore(Instant.now())) {
            states.put(uuid, new ProfileSnapshot(snapshot.record(), null, snapshot.blocked()));
            return Optional.empty();
        }
        return Optional.of(mute);
    }

    public void setMute(UUID uuid, Punishment mute) {
        ProfileSnapshot snapshot = states.get(uuid);
        if (snapshot != null) states.put(uuid, new ProfileSnapshot(snapshot.record(), mute, snapshot.blocked()));
    }
}
