package kr.meteus.core.profile;

import java.time.Instant;
import java.util.Set;
import java.util.UUID;
import kr.meteus.common.data.PlayerRecord;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.rank.Rank;

/**
 * An online player's network data on this server. The parts are replaced as a whole when the proxy
 * says they changed (rank, mute, settings, blocks); readers never see a half-updated profile.
 */
public final class Profile {
    private final UUID uuid;
    private volatile PlayerRecord record;
    private volatile Punishment mute;
    private volatile Set<UUID> blocked;

    Profile(PlayerRecord record, Punishment mute, Set<UUID> blocked) {
        this.uuid = record.uuid();
        this.record = record;
        this.mute = mute;
        this.blocked = blocked;
    }

    void replace(Profile loaded) {
        this.record = loaded.record;
        this.mute = loaded.mute;
        this.blocked = loaded.blocked;
    }

    public UUID uuid() { return uuid; }

    public PlayerRecord record() { return record; }

    public Rank rank() { return record.rank(Instant.now()); }

    public PlayerSettings settings() { return record.settings(); }

    public String displayName() { return record.displayName(); }

    public long coins() { return record.coins(); }

    /** The active mute, or null. */
    public Punishment mute() {
        Punishment m = mute;
        if (m != null && m.expiresAt() != null && m.expiresAt().isBefore(Instant.now())) {
            mute = null;
            return null;
        }
        return m;
    }

    public void mute(Punishment mute) {
        this.mute = mute;
    }

    /** True when this player blocked {@code other} (their chat is hidden from this player). */
    public boolean hasBlocked(UUID other) {
        return blocked.contains(other);
    }

    public void settings(PlayerSettings settings) {
        PlayerRecord r = record;
        record = new PlayerRecord(r.uuid(), r.name(), r.nick(), r.skinValue(), r.skinSignature(), settings, r.ranks(),
            r.coins(), r.firstSeen(), r.rulesAgreedAt());
    }

    /** The coin balance as this server knows it (a reward was just written by the same transaction). */
    public void coins(long coins) {
        PlayerRecord r = record;
        record = new PlayerRecord(r.uuid(), r.name(), r.nick(), r.skinValue(), r.skinSignature(), r.settings(), r.ranks(),
            coins, r.firstSeen(), r.rulesAgreedAt());
    }
}
