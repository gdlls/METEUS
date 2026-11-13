package kr.meteus.core.chat;

import io.papermc.paper.event.player.AsyncChatEvent;
import java.time.Duration;
import java.time.Instant;
import java.util.ArrayDeque;
import java.util.Deque;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.data.PunishmentRepository;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Durations;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.Profile;
import net.kyori.adventure.sound.Sound;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * Public chat with the PvP server's rules: rank prefix and name colour, 5 s cooldown below VIP,
 * 100 characters, banned words, blocks hide the sender, @mentions ping. Three filtered messages in
 * ten minutes mute the player for 30 minutes (the PvP server banned for a week on the first hit).
 */
public final class ChatService implements Listener {
    private static final long COOLDOWN_MS = 5_000;
    private static final int MAX_LENGTH = 100;
    private static final int STRIKES = 3;
    private static final Duration STRIKE_WINDOW = Duration.ofMinutes(10);
    private static final Duration AUTO_MUTE = Duration.ofMinutes(30);

    private final MeteusCore core;
    private final ChatFilter filter = new ChatFilter();
    private final Map<UUID, Long> lastMessage = new ConcurrentHashMap<>();
    private final Map<UUID, Deque<Instant>> strikes = new ConcurrentHashMap<>();

    public ChatService(MeteusCore core) {
        this.core = core;
    }

    /** Who hears a message and what goes in front of it (a game's team or spectator chat). */
    public interface Scope {
        boolean hears(Player sender, Player viewer);

        /** Text before the line ("[팀] "), or empty. */
        Component prefix(Player sender);

        /** As {@link #hears(Player, Player)}, knowing the message (a "!" shout reaches the whole match). */
        default boolean hears(Player sender, Player viewer, String raw) {
            return hears(sender, viewer);
        }

        default Component prefix(Player sender, String raw) {
            return prefix(sender);
        }

        /** The message with any scope marker removed (e.g. "!" for all in the match). */
        default String message(Player sender, String raw) {
            return raw;
        }
    }

    private volatile Scope scope;
    /** Scopes of games sharing a server (arcade): the sender's game decides. */
    private final List<Map.Entry<java.util.function.Predicate<Player>, Scope>> owned = new java.util.concurrent.CopyOnWriteArrayList<>();

    /** Replaces the chat scope (a game module sets its own; none = everyone on this server). */
    public void scope(Scope scope) {
        this.scope = scope;
    }

    /** A scope for senders {@code owner} accepts (several games on one server). */
    public void scope(java.util.function.Predicate<Player> owner, Scope scope) {
        owned.add(Map.entry(owner, scope));
    }

    private Scope scopeFor(Player sender) {
        for (var e : owned) if (e.getKey().test(sender)) return e.getValue();
        return scope;
    }

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onChat(AsyncChatEvent event) {
        Player sender = event.getPlayer();
        Profile profile = core.profiles().find(sender.getUniqueId()).orElse(null);
        if (profile == null) {
            event.setCancelled(true);
            return;
        }
        String raw = PlainTextComponentSerializer.plainText().serialize(event.message()).strip();
        Rank rank = profile.rank();

        Punishment mute = profile.mute();
        if (mute != null) {
            event.setCancelled(true);
            sender.sendMessage(core.text().get("chat.muted", Messages.arg("remaining", remaining(mute.expiresAt())),
                Messages.arg("reason", mute.reason())));
            return;
        }
        if (raw.length() > MAX_LENGTH) {
            event.setCancelled(true);
            sender.sendMessage(core.text().get("chat.too-long", Messages.arg("max", MAX_LENGTH)));
            return;
        }
        long now = System.currentTimeMillis();
        if (!rank.isAtLeast(Rank.VIP)) {
            Long last = lastMessage.get(sender.getUniqueId());
            if (last != null && now - last < COOLDOWN_MS) {
                event.setCancelled(true);
                sender.sendMessage(core.text().get("chat.cooldown",
                    Messages.arg("seconds", String.format(Locale.ROOT, "%.1f", (COOLDOWN_MS - (now - last)) / 1000.0))));
                return;
            }
        }
        if (!rank.isStaff()) {
            var word = filter.find(raw);
            if (word.isPresent()) {
                event.setCancelled(true);
                sender.sendMessage(core.text().get("chat.filtered"));
                strike(sender);
                return;
            }
        }
        lastMessage.put(sender.getUniqueId(), now);

        event.viewers().removeIf(viewer -> viewer instanceof Player v
            && core.profiles().find(v.getUniqueId()).map(p -> p.hasBlocked(sender.getUniqueId())).orElse(false));
        Scope scope = scopeFor(sender);
        Component scopePrefix = Component.empty();
        if (scope != null) {
            String said = raw;
            event.viewers().removeIf(viewer -> viewer instanceof Player v && !scope.hears(sender, v, said));
            scopePrefix = scope.prefix(sender, said);
            raw = scope.message(sender, raw);
        }
        Component line = core.text().get("chat.format",
            Messages.styled("prefix", rank == Rank.DEFAULT ? "" : rank.prefix() + " "),
            // Network chat style (from the PvP server): rank tag, white name for ranks, grey for players.
            Messages.color("namecolor", rank == Rank.DEFAULT ? "<gray>" : "<white>"),
            Messages.arg("name", profile.displayName()),
            Messages.arg("message", raw));
        Component shown = scope == null ? line : scopePrefix.append(line);
        event.renderer((source, displayName, message, viewer) -> shown);

        String lower = raw.toLowerCase(Locale.ROOT);
        if (lower.contains("@")) {
            Bukkit.getScheduler().runTask(core, () -> {
                for (Player viewer : Bukkit.getOnlinePlayers()) {
                    if (viewer.equals(sender) || !lower.contains("@" + viewer.getName().toLowerCase(Locale.ROOT))) continue;
                    boolean wants = core.profiles().find(viewer.getUniqueId())
                        .map(p -> p.settings().flag(PlayerSettings.Key.MENTION_SOUND)).orElse(true);
                    if (wants) viewer.playSound(Sound.sound(org.bukkit.Sound.ENTITY_EXPERIENCE_ORB_PICKUP, Sound.Source.PLAYER, 1f, 1.4f));
                }
            });
        }
    }

    private void strike(Player sender) {
        Instant now = Instant.now();
        Deque<Instant> list = strikes.computeIfAbsent(sender.getUniqueId(), k -> new ArrayDeque<>());
        synchronized (list) {
            while (!list.isEmpty() && list.peekFirst().isBefore(now.minus(STRIKE_WINDOW))) list.pollFirst();
            list.addLast(now);
            if (list.size() < STRIKES) return;
            list.clear();
        }
        core.punishments().issue(sender.getUniqueId(), null, PunishmentRepository.Kind.MUTE, "부적절한 언어 반복 (자동)",
            null, now.plus(AUTO_MUTE)).thenAccept(p -> {
                core.profiles().find(sender.getUniqueId()).ifPresent(profile -> profile.mute(p));
                core.link().invalidate("mute", sender.getUniqueId());
                sender.sendMessage(core.text().get("chat.auto-muted", Messages.arg("remaining", remaining(p.expiresAt()))));
            }).exceptionally(error -> {
                core.getLogger().warning("auto mute failed: " + error);
                return null;
            });
    }

    private static String remaining(Instant expiresAt) {
        return expiresAt == null ? "영구" : Durations.korean(Duration.between(Instant.now(), expiresAt));
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        lastMessage.remove(event.getPlayer().getUniqueId());
        strikes.remove(event.getPlayer().getUniqueId());
    }
}
