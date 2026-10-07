package kr.meteus.pvp;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.data.StatsRepository.Counter;
import kr.meteus.common.data.StatsRepository.Op;
import kr.meteus.common.data.StatsRepository.Rating;
import kr.meteus.common.rating.Elo;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.AsyncPlayerPreLoginEvent;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * PvP data of the players on this server: kit ratings, counters (kills, deaths, streaks, duel
 * wins/losses) and kit layouts, loaded before they join. Changes are kept here at once (the
 * sidebar reads them) and written to the database with each match.
 */
final class PvpPlayers implements Listener {
    static final String MODE = "pvp";

    /** Where a player is in the PvP server's flow. */
    enum State { HUB, FFA, QUEUE, DUEL, PARTY, SPECTATE }

    static final class Data {
        final UUID uuid;
        final Map<String, Rating> ratings;
        final Map<String, Long> counters;
        final Map<String, Map<Integer, Integer>> layouts;
        /** Vanilla kits the player built (slot -> kit). */
        final Map<Integer, kr.meteus.common.data.KitRepository.CustomKit> customKits = new ConcurrentHashMap<>();
        volatile State state = State.HUB;
        volatile Kit ffaKit;
        volatile long streak; // current kill streak (this session; best is stored)

        Data(UUID uuid, Map<String, Rating> ratings, Map<String, Long> counters, Map<String, Map<Integer, Integer>> layouts) {
            this.uuid = uuid;
            this.ratings = new ConcurrentHashMap<>(ratings);
            this.counters = new ConcurrentHashMap<>(counters);
            this.layouts = new ConcurrentHashMap<>(layouts);
        }

        Rating rating(Kit kit) {
            return ratings.getOrDefault(kit.mode(), Rating.fresh(kit.mode()));
        }

        long count(String stat) {
            return counters.getOrDefault(stat, 0L);
        }

        Map<Integer, Integer> layout(Kit kit) {
            return layouts.getOrDefault(kit.id(), Map.of());
        }

        /** Average rating over the kits played (shown as the overall tier). */
        int overallElo() {
            return (int) ratings.values().stream().filter(r -> r.games() > 0).mapToInt(Rating::elo).average().orElse(Elo.START);
        }

        int placedGames() {
            return ratings.values().stream().mapToInt(Rating::games).max().orElse(0);
        }
    }

    private final MeteusPvp pvp;
    private final Map<UUID, Data> online = new ConcurrentHashMap<>();
    private final Map<UUID, Data> pending = new ConcurrentHashMap<>();

    PvpPlayers(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    Data get(Player player) {
        Data data = online.get(player.getUniqueId());
        if (data == null) throw new IllegalStateException("no PvP data for " + player.getName());
        return data;
    }

    Optional<Data> find(UUID uuid) {
        return Optional.ofNullable(online.get(uuid));
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onPreLogin(AsyncPlayerPreLoginEvent event) {
        if (event.getLoginResult() != AsyncPlayerPreLoginEvent.Result.ALLOWED) return;
        UUID uuid = event.getUniqueId();
        var core = pvp.core();
        try {
            var ratings = core.stats().ratings(uuid, MODE + ":");
            var counters = core.stats().counters(uuid, MODE);
            var layouts = pvp.kits().layouts(uuid);
            var custom = pvp.kits().customKits(uuid);
            Data data = new Data(uuid, ratings.get(5, TimeUnit.SECONDS), counters.get(5, TimeUnit.SECONDS), layouts.get(5, TimeUnit.SECONDS));
            data.customKits.putAll(custom.get(5, TimeUnit.SECONDS));
            pending.put(uuid, data);
        } catch (Exception e) {
            pvp.getLogger().warning("Could not load PvP data of " + event.getName() + ": " + e);
            event.disallow(AsyncPlayerPreLoginEvent.Result.KICK_OTHER, core.text().get("common.storage-unavailable"));
        }
    }

    /** Called from the join handler (before anything reads the data). */
    Data join(Player player) {
        Data data = pending.remove(player.getUniqueId());
        if (data == null) data = new Data(player.getUniqueId(), Map.of(), Map.of(), Map.of());
        online.put(player.getUniqueId(), data);
        return data;
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onQuit(PlayerQuitEvent event) {
        online.remove(event.getPlayer().getUniqueId());
        pending.remove(event.getPlayer().getUniqueId());
    }

    // ---- result bookkeeping (memory first, then the match record) ------------------------------------

    /** Applies a kill to the killer: kills+1, streak, best streak. Returns the counters to store. */
    List<Counter> kill(Data killer) {
        killer.streak++;
        killer.counters.merge("kills", 1L, Long::sum);
        killer.counters.merge("best_streak", killer.streak, Math::max);
        return List.of(new Counter(MODE, "kills", Op.ADD, 1), new Counter(MODE, "best_streak", Op.MAX, killer.streak));
    }

    List<Counter> death(Data victim) {
        victim.streak = 0;
        victim.counters.merge("deaths", 1L, Long::sum);
        return List.of(new Counter(MODE, "deaths", Op.ADD, 1));
    }

    List<Counter> duelResult(Data player, boolean won) {
        String stat = won ? "duel_wins" : "duel_losses";
        player.counters.merge(stat, 1L, Long::sum);
        return List.of(new Counter(MODE, stat, Op.ADD, 1));
    }

    /** Moves both ratings for a decided one-on-one and returns {winnerBefore, winnerAfter, loserBefore, loserAfter}. */
    int[] rate(Data winner, Data loser, Kit kit) {
        Rating w = winner.rating(kit), l = loser.rating(kit);
        int wAfter = Elo.apply(w.elo(), Elo.change(w.elo(), l.elo(), true));
        int lAfter = Elo.apply(l.elo(), Elo.change(l.elo(), w.elo(), false));
        winner.ratings.put(kit.mode(), new Rating(kit.mode(), wAfter, Math.max(w.peak(), wAfter), w.games() + 1, w.wins() + 1));
        loser.ratings.put(kit.mode(), new Rating(kit.mode(), lAfter, Math.max(l.peak(), lAfter), l.games() + 1, l.wins()));
        return new int[] {w.elo(), wAfter, l.elo(), lAfter};
    }

    static List<Counter> join(List<Counter> a, List<Counter> b) {
        List<Counter> list = new ArrayList<>(a);
        list.addAll(b);
        return list;
    }

    /** The counters as written with a match; ratings go through the match record itself. */
    static StatsRepository.Participant participant(UUID uuid, int placement, Kit ratedKit, int[] elo, boolean first, boolean won,
                                                  List<Counter> counters, long coins) {
        Integer before = elo == null ? null : first ? elo[0] : elo[2];
        Integer after = elo == null ? null : first ? elo[1] : elo[3];
        return new StatsRepository.Participant(uuid, null, placement, ratedKit == null ? null : ratedKit.mode(), before, after, won, counters, coins);
    }
}
