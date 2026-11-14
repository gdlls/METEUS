package kr.meteus.core.profile;

import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import kr.meteus.common.data.PlayerRecord;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PunishmentRepository;
import kr.meteus.common.data.SocialRepository;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.AsyncPlayerPreLoginEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * Loads each player's profile before they enter (pre-login, off the main thread) and keeps it while
 * they are on this server. A player whose profile cannot be loaded is not let in.
 */
public final class Profiles implements Listener {
    private static final long PUSH_MAX_AGE_MS = 60_000;

    private record Pushed(PlayerRecord record, PunishmentRepository.Punishment mute, Set<UUID> blocked, long at) {}

    /** A profile loaded at pre-login for a player who has not joined yet. */
    private record Pending(Profile profile, long at) {}

    private final MeteusCore core;
    private final PlayerRepository players;
    private final PunishmentRepository punishments;
    private final SocialRepository social;
    private final Map<UUID, Profile> online = new ConcurrentHashMap<>();
    private final Map<UUID, Pending> pending = new ConcurrentHashMap<>();
    /**
     * Players whose data changed after their profile was loaded for this login (between pre-login and
     * join): they are read again right after joining instead of playing with the old rank or mute.
     */
    private final Set<UUID> staleAtJoin = ConcurrentHashMap.newKeySet();
    /** When the proxy last said a player who is not here changed (a pre-login may be reading right now). */
    private final Map<UUID, Long> changedAt = new ConcurrentHashMap<>();
    /** Profiles the proxy pushed over the control link just before routing the player here. */
    private final Map<UUID, Pushed> pushed = new ConcurrentHashMap<>();

    public Profiles(MeteusCore core, PlayerRepository players, PunishmentRepository punishments, SocialRepository social) {
        this.core = core;
        this.players = players;
        this.punishments = punishments;
        this.social = social;
    }

    /**
     * A profile from the proxy (its own login load), delivered on the control link right before the
     * player is routed here. The pre-login then costs the backend no database query at all.
     */
    public void offer(kr.meteus.common.data.ProfileSnapshot snapshot) {
        pushed.put(snapshot.record().uuid(), new Pushed(snapshot.record(), snapshot.mute(), snapshot.blocked(), System.currentTimeMillis()));
    }

    /** The profile of an online player (always present between join and quit). */
    public Profile get(Player player) {
        Profile profile = online.get(player.getUniqueId());
        if (profile == null) throw new IllegalStateException("no profile for " + player.getName());
        return profile;
    }

    public Optional<Profile> find(UUID uuid) {
        return Optional.ofNullable(online.get(uuid));
    }

    /** One query for the whole profile (record, mute and block list), or the proxy's push. */
    private Profile load(UUID uuid) throws Exception {
        Pushed offered = pushed.remove(uuid);
        if (offered != null && System.currentTimeMillis() - offered.at() < PUSH_MAX_AGE_MS) {
            return new Profile(offered.record(), offered.mute(), offered.blocked());
        }
        Optional<kr.meteus.common.data.ProfileSnapshot> snapshot = players.loadFull(uuid).get(5, TimeUnit.SECONDS);
        return snapshot.map(s -> new Profile(s.record(), s.mute(), s.blocked())).orElse(null);
    }

    /** Reads the profile from the database (never from a push): the proxy said something changed. */
    private CompletableFuture<Profile> loadFresh(UUID uuid) {
        return players.loadFull(uuid).thenApply(snapshot ->
            snapshot.map(s -> new Profile(s.record(), s.mute(), s.blocked())).orElse(null));
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onPreLogin(AsyncPlayerPreLoginEvent event) {
        if (event.getLoginResult() != AsyncPlayerPreLoginEvent.Result.ALLOWED) return;
        // Logins that never reached the join (refused later, connection lost) and pushes for players
        // who never arrived would otherwise stay in memory for good.
        long now = System.currentTimeMillis();
        pending.values().removeIf(p -> now - p.at() > PUSH_MAX_AGE_MS);
        pushed.values().removeIf(p -> now - p.at() > PUSH_MAX_AGE_MS);
        changedAt.values().removeIf(at -> now - at > PUSH_MAX_AGE_MS);
        try {
            Profile profile = load(event.getUniqueId());
            if (profile == null) throw new IllegalStateException("no player row for " + event.getUniqueId());
            pending.put(event.getUniqueId(), new Pending(profile, now));
            Long changed = changedAt.remove(event.getUniqueId());
            if (changed != null && changed >= now) staleAtJoin.add(event.getUniqueId()); // changed while we read
        } catch (Exception e) {
            core.getLogger().warning("Could not load the profile of " + event.getName() + ": " + e);
            event.disallow(AsyncPlayerPreLoginEvent.Result.KICK_OTHER, core.text().get("common.storage-unavailable"));
        }
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onJoin(PlayerJoinEvent event) {
        Player player = event.getPlayer();
        event.joinMessage(null); // servers show their own (lobby) join messages; friends hear it from the proxy
        Pending entry = pending.remove(player.getUniqueId());
        if (entry == null) { // should not happen; never let a player play without a profile
            player.kick(core.text().get("common.storage-unavailable"));
            return;
        }
        Profile profile = entry.profile();
        online.put(player.getUniqueId(), profile);
        Bukkit.getPluginManager().callEvent(new ProfileChangeEvent(player, profile, true));
        if (staleAtJoin.remove(player.getUniqueId())) reload(player.getUniqueId());
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onQuitMessage(PlayerQuitEvent event) {
        event.quitMessage(null);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onQuit(PlayerQuitEvent event) {
        UUID uuid = event.getPlayer().getUniqueId();
        online.remove(uuid);
        pending.remove(uuid);
        pushed.remove(uuid);
        staleAtJoin.remove(uuid);
        changedAt.remove(uuid);
        if (core.link() != null) core.link().forget(uuid);
    }

    /** Reloads an online player's profile (after the proxy said it changed) and fires the change event. */
    public CompletableFuture<Profile> reload(UUID uuid) {
        if (!online.containsKey(uuid)) {
            // Not here (yet): a push waiting for this player is out of date, and a login in progress
            // reads the profile again once the player has joined.
            pushed.remove(uuid);
            changedAt.put(uuid, System.currentTimeMillis());
            if (pending.containsKey(uuid)) staleAtJoin.add(uuid);
            return CompletableFuture.completedFuture(null);
        }
        return loadFresh(uuid).thenCompose(loaded -> core.onMain(() -> {
            Profile profile = online.get(uuid);
            Player player = Bukkit.getPlayer(uuid);
            if (loaded == null || profile == null || player == null) return null;
            profile.replace(loaded);
            Bukkit.getPluginManager().callEvent(new ProfileChangeEvent(player, profile, false));
            return profile;
        }));
    }

    /**
     * Moves the coin balance this server has in memory (a match reward, a quest completion) instead
     * of re-reading the whole profile from the database: the row was already written by the same
     * transaction that paid, so a reload would only cost four queries per player per match.
     */
    public void adjustCoins(UUID uuid, long delta) {
        Profile profile = online.get(uuid);
        if (profile != null) profile.coins(profile.coins() + delta);
    }
}
