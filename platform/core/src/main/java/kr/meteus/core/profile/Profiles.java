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
    private final MeteusCore core;
    private final PlayerRepository players;
    private final PunishmentRepository punishments;
    private final SocialRepository social;
    private final Map<UUID, Profile> online = new ConcurrentHashMap<>();
    private final Map<UUID, Profile> pending = new ConcurrentHashMap<>();

    public Profiles(MeteusCore core, PlayerRepository players, PunishmentRepository punishments, SocialRepository social) {
        this.core = core;
        this.players = players;
        this.punishments = punishments;
        this.social = social;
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

    private CompletableFuture<Profile> load(UUID uuid) {
        CompletableFuture<PlayerRecord> record = players.load(uuid).thenApply(r -> r.orElseThrow(
            () -> new IllegalStateException("player " + uuid + " has no row (did they come through the proxy?)")));
        CompletableFuture<Optional<PunishmentRepository.Punishment>> mute = punishments.activeMute(uuid);
        CompletableFuture<Set<UUID>> blocked = social.blockedIds(uuid);
        return CompletableFuture.allOf(record, mute, blocked)
            .thenApply(v -> new Profile(record.join(), mute.join().orElse(null), blocked.join()));
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onPreLogin(AsyncPlayerPreLoginEvent event) {
        if (event.getLoginResult() != AsyncPlayerPreLoginEvent.Result.ALLOWED) return;
        try {
            pending.put(event.getUniqueId(), load(event.getUniqueId()).get(5, TimeUnit.SECONDS));
        } catch (Exception e) {
            core.getLogger().warning("Could not load the profile of " + event.getName() + ": " + e);
            event.disallow(AsyncPlayerPreLoginEvent.Result.KICK_OTHER, core.text().get("common.storage-unavailable"));
        }
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onJoin(PlayerJoinEvent event) {
        Player player = event.getPlayer();
        event.joinMessage(null); // servers show their own (lobby) join messages; friends hear it from the proxy
        Profile profile = pending.remove(player.getUniqueId());
        if (profile == null) { // should not happen; never let a player play without a profile
            player.kick(core.text().get("common.storage-unavailable"));
            return;
        }
        online.put(player.getUniqueId(), profile);
        Bukkit.getPluginManager().callEvent(new ProfileChangeEvent(player, profile, true));
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onQuitMessage(PlayerQuitEvent event) {
        event.quitMessage(null);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onQuit(PlayerQuitEvent event) {
        online.remove(event.getPlayer().getUniqueId());
        pending.remove(event.getPlayer().getUniqueId());
    }

    /** Reloads an online player's profile (after the proxy said it changed) and fires the change event. */
    public CompletableFuture<Profile> reload(UUID uuid) {
        if (!online.containsKey(uuid)) return CompletableFuture.completedFuture(null);
        return load(uuid).thenCompose(loaded -> core.onMain(() -> {
            Profile profile = online.get(uuid);
            Player player = Bukkit.getPlayer(uuid);
            if (profile == null || player == null) return null;
            profile.replace(loaded);
            Bukkit.getPluginManager().callEvent(new ProfileChangeEvent(player, profile, false));
            return profile;
        }));
    }
}
