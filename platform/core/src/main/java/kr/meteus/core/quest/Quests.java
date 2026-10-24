package kr.meteus.core.quest;

import com.google.gson.Gson;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.DayOfWeek;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.temporal.TemporalAdjusters;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.BiConsumer;
import kr.meteus.common.data.QuestRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * Quests and challenges for every game (content/quests.json). Games report events
 * ({@code bedwars:win}, {@code bedwars:buy:TNT} ...); daily and weekly quests count them in the
 * database and complete exactly once per period, paying coins in the same transaction. Challenges
 * count within one game and are limited per day. Rewards other than coins (a game's experience) go to
 * the handler that game registered.
 */
public final class Quests implements Listener {
    public record Quest(String id, String game, String kind, String period, String event, int goal, String title,
                        String description, Map<String, Integer> rewards) {
        boolean challenge() {
            return "challenge".equals(kind);
        }

        long coins() {
            return rewards == null ? 0 : rewards.getOrDefault("coins", 0);
        }
    }

    private record Json(String zone, String weeklyResetDay, int dailyChallenges, List<Quest> quests) {}

    private final MeteusCore core;
    private final QuestRepository repository;
    private final Json content;
    private final ZoneId zone;
    private final Map<String, BiConsumer<Player, Integer>> rewardHandlers = new ConcurrentHashMap<>();
    /** Challenge progress within the current game: player -> (quest@game -> count). */
    private final Map<UUID, Map<String, Integer>> games = new ConcurrentHashMap<>();
    /** Quests by the event they count, so a kill only looks at the quests of that event. */
    private final Map<String, List<Quest>> byEvent;
    private final Map<String, Quest> questsById;
    /** Progress not written yet: (player, quest, period) -> increase. Flushed in batches. */
    private final Map<Key, AtomicInteger> pending = new ConcurrentHashMap<>();
    private final AtomicBoolean flushing = new AtomicBoolean();
    /** The current day and week, refreshed when the date changes instead of on every event. */
    private volatile LocalDate day;
    private volatile String dayPeriod;
    private volatile String weekPeriod;

    private record Key(UUID uuid, String quest, String period) {}

    public Quests(MeteusCore core, QuestRepository repository) throws java.io.IOException {
        this.core = core;
        this.repository = repository;
        Path file = Path.of(System.getProperty("meteus.content", "content"), "quests.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            content = new Gson().fromJson(reader, Json.class);
        }
        zone = ZoneId.of(content.zone());
        Map<String, List<Quest>> byEvent = new HashMap<>();
        Map<String, Quest> byId = new HashMap<>();
        for (Quest quest : content.quests()) {
            byEvent.computeIfAbsent(quest.event(), e -> new ArrayList<>()).add(quest);
            byId.put(quest.id(), quest);
        }
        byEvent.replaceAll((event, quests) -> List.copyOf(quests));
        this.byEvent = Map.copyOf(byEvent);
        this.questsById = Map.copyOf(byId);
        LocalDate today = ZonedDateTime.now(zone).toLocalDate();
        day = today;
        dayPeriod = today.toString();
        weekPeriod = weekly(today);
        // Progress alone is written when it is convenient: every 5 s, on quit and at match end.
        Bukkit.getScheduler().runTaskTimerAsynchronously(core, this::flush, 100L, 100L);
    }

    /** A game's own reward type (e.g. "bedwars_exp"), given after the quest completed. */
    public void rewardHandler(String type, BiConsumer<Player, Integer> handler) {
        rewardHandlers.put(type, handler);
    }

    public List<Quest> of(String game) {
        return content.quests().stream().filter(q -> q.game().equals(game)).toList();
    }

    String period(Quest quest) {
        refreshPeriods();
        return switch (quest.period()) {
            case "daily" -> dayPeriod;
            case "weekly" -> weekPeriod;
            case "once" -> "once";
            default -> dayPeriod;
        };
    }

    private String weekly(LocalDate today) {
        return "W" + today.with(TemporalAdjusters.previousOrSame(DayOfWeek.valueOf(content.weeklyResetDay()))).toString();
    }

    private void refreshPeriods() {
        LocalDate today = ZonedDateTime.now(zone).toLocalDate();
        if (!today.equals(day)) {
            day = today;
            dayPeriod = today.toString();
            weekPeriod = weekly(today);
        }
    }

    String today() {
        refreshPeriods();
        return dayPeriod;
    }

    int dailyChallenges() {
        return content.dailyChallenges();
    }

    /**
     * A game event happened for the player. {@code game} identifies the match for challenges (counts
     * reset with every new match). Only the quests of this event are looked at, and plain progress
     * is accumulated in memory: it costs no database round trip per event.
     */
    public void progress(Player player, String event, int amount, String game) {
        List<Quest> quests = byEvent.get(event);
        if (quests == null) return;
        UUID uuid = player.getUniqueId();
        for (Quest quest : quests) {
            if (quest.challenge()) {
                String key = quest.id() + "@" + game;
                Map<String, Integer> counts = games.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>());
                int before = counts.getOrDefault(key, 0);
                if (before >= quest.goal()) continue; // once per game
                int now = before + amount;
                counts.put(key, now);
                if (now < quest.goal()) continue;
                repository.challenge(uuid, quest.id(), today(), game, content.dailyChallenges(), quest.coins())
                    .thenAccept(paid -> {
                        if (core.isEnabled()) {
                            Bukkit.getScheduler().runTask(core, () -> {
                                if (paid) completed(player, quest);
                            });
                        }
                    })
                    .exceptionally(error -> {
                        core.getLogger().warning("challenge " + quest.id() + " of " + player.getName() + " not saved: " + error);
                        return null;
                    });
            } else {
                pending.computeIfAbsent(new Key(uuid, quest.id(), period(quest)), k -> new AtomicInteger()).addAndGet(amount);
            }
        }
    }

    /**
     * Writes the progress accumulated so far (one transaction, two batched statements) and shows the
     * completion reward of every quest this flush finished. Called every 5 seconds, when a player
     * leaves and when a match ends.
     */
    public void flush() {
        if (pending.isEmpty() || !flushing.compareAndSet(false, true)) return;
        List<QuestRepository.Delta> deltas = new ArrayList<>();
        List<Key> drained = new ArrayList<>();
        List<Integer> counts = new ArrayList<>();
        try {
            for (Map.Entry<Key, AtomicInteger> entry : pending.entrySet()) {
                Key key = entry.getKey();
                Quest quest = questsById.get(key.quest());
                if (quest == null) {
                    pending.remove(key);
                    continue;
                }
                int count = entry.getValue().getAndSet(0);
                if (count <= 0) {
                    pending.remove(key, entry.getValue());
                    continue;
                }
                deltas.add(new QuestRepository.Delta(key.uuid(), key.quest(), key.period(), count, quest.goal(), quest.coins()));
                drained.add(key);
                counts.add(count);
            }
            if (deltas.isEmpty()) {
                flushing.set(false);
                return;
            }
            repository.flush(deltas).whenComplete((completed, error) -> {
                flushing.set(false);
                if (error != null) {
                    // The database is down: keep the progress and try again on the next flush.
                    for (int i = 0; i < drained.size(); i++) {
                        pending.computeIfAbsent(drained.get(i), k -> new AtomicInteger()).addAndGet(counts.get(i));
                    }
                    core.getLogger().warning("quest progress not saved yet: " + error);
                    return;
                }
                if (completed != null && !completed.isEmpty() && core.isEnabled()) {
                    Bukkit.getScheduler().runTask(core, () -> {
                        for (QuestRepository.Completed done : completed) {
                            Player player = Bukkit.getPlayer(done.uuid());
                            Quest quest = questsById.get(done.quest());
                            if (player != null && quest != null && player.isOnline()) completed(player, quest);
                        }
                    });
                }
            });
        } catch (Throwable t) {
            flushing.set(false);
            throw t;
        }
    }

    public void close() {
        flush();
        long deadline = System.currentTimeMillis() + 3_000;
        while (flushing.get() && System.currentTimeMillis() < deadline) {
            try {
                Thread.sleep(20);
            } catch (InterruptedException ignored) {
                break;
            }
        }
    }

    /** A game ended: its challenge counts are no longer needed. */
    public void gameOver(Player player, String game) {
        Map<String, Integer> counts = games.get(player.getUniqueId());
        if (counts != null) counts.keySet().removeIf(k -> k.endsWith("@" + game));
        flush();
    }

    private void completed(Player player, Quest quest) {
        if (!player.isOnline()) return;
        if (quest.rewards() != null) {
            quest.rewards().forEach((type, amount) -> {
                if (type.equals("coins")) return; // paid with the completion
                BiConsumer<Player, Integer> handler = rewardHandlers.get(type);
                if (handler != null) handler.accept(player, amount);
            });
        }
        if (quest.coins() > 0) core.profiles().adjustCoins(player.getUniqueId(), quest.coins());
        player.sendMessage(core.text().get("quest.completed", Messages.arg("title", quest.title())));
        player.sendMessage(rewardLine(quest));
        core.toasts().show(player, new org.bukkit.inventory.ItemStack(org.bukkit.Material.WRITABLE_BOOK),
            core.text().get("quest.toast", Messages.arg("title", quest.title())), kr.meteus.core.display.Toasts.Frame.CHALLENGE);
        Sounds.success(player);
    }

    Component rewardLine(Quest quest) {
        List<Component> parts = new ArrayList<>();
        if (quest.rewards() != null) {
            quest.rewards().forEach((type, amount) -> parts.add(core.text().get("quest.reward." + type, Messages.arg("amount", String.format("%,d", amount)))));
        }
        return core.text().get("quest.rewards", Messages.arg("list", Component.join(net.kyori.adventure.text.JoinConfiguration.separator(Component.text(", ")), parts)));
    }

    /** The quest screen of a game: every quest with progress, then challenges with today's remaining count. */
    public void open(Player player, String game) {
        List<Quest> list = of(game);
        List<String[]> keys = new ArrayList<>();
        for (Quest q : list) if (!q.challenge()) keys.add(new String[] {q.id(), period(q)});
        repository.load(player.getUniqueId(), keys).thenCombine(repository.challengesDone(player.getUniqueId(), today()), (progress, done) -> {
            Bukkit.getScheduler().runTask(core, () -> {
                if (!player.isOnline()) return;
                var text = core.text();
                var dialog = core.menus().dialog(text.get("quest.title"));
                for (Quest q : list) {
                    if (q.challenge()) continue;
                    var p = progress.get(q.id());
                    String state = p != null && p.completed() ? "done" : "active";
                    dialog.text(text.get("quest.entry." + state, Messages.arg("title", q.title()), Messages.arg("description", q.description()),
                        Messages.arg("progress", p == null ? 0 : p.progress()), Messages.arg("goal", q.goal()), Messages.arg("rewards", rewardLine(q)),
                        Messages.arg("period", text.get("quest.period." + q.period()))));
                }
                dialog.text(text.get("quest.challenges", Messages.arg("left", Math.max(0, content.dailyChallenges() - done))));
                for (Quest q : list) {
                    if (!q.challenge()) continue;
                    dialog.text(text.get("quest.challenge", Messages.arg("title", q.title()), Messages.arg("description", q.description()),
                        Messages.arg("rewards", rewardLine(q))));
                }
                dialog.exit(text.get("quest.close")).open(player);
            });
            return null;
        }).exceptionally(error -> {
            player.sendMessage(core.text().get("common.storage-unavailable"));
            return null;
        });
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        games.remove(event.getPlayer().getUniqueId());
        flush(); // their progress is written now rather than with the next timer tick
    }
}
