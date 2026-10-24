package kr.meteus.buildbattle;

import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ThreadLocalRandom;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.rating.Elo;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.bossbar.BossBar;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.entity.Firework;
import org.bukkit.entity.Player;
import org.bukkit.scheduler.BukkitTask;

/**
 * One Build Battle match on a fresh clone (BuildBattle 4.5.2 flow).
 *
 * <p>Solo and teams: everyone gets a plot (teams of two share one), votes on one of five random themes,
 * builds in creative, then every plot is visited in turn and rated with the vote items (1-6, 3 when
 * not voted); the plot with the most points wins. Guess The Build: each player builds once on their
 * plot while everyone else guesses the theme in chat; guessers and the builder earn the theme's
 * points (easy 1, medium 2, hard 3); the most points win.</p>
 */
final class Game {
    enum State { WAITING, STARTING, THEME_VOTE, BUILD, PLOT_VOTE, GTB_SELECT, GTB_BUILD, GTB_DELAY, ENDING }

    final UUID id = UUID.randomUUID();
    final MeteusBuildBattle plugin;
    final Content.Arena arena;
    final World world;
    final List<Plot> plots = new ArrayList<>();
    final Set<UUID> everyone = ConcurrentHashMap.newKeySet();
    final List<UUID> joinOrder = new ArrayList<>();
    final Map<UUID, Plot> plotOf = new ConcurrentHashMap<>();
    volatile State state = State.WAITING;
    volatile int timer;
    Instant started;
    private final BossBar bar;
    private final BukkitTask task;
    private BukkitTask particlesTask;
    private int waitingNotice;

    // solo / teams
    final Map<Content.Theme, Integer> themeVotes = new LinkedHashMap<>();
    final Map<UUID, Content.Theme> themeVoteOf = new ConcurrentHashMap<>();
    Content.Theme theme;
    private final List<Plot> voteQueue = new ArrayList<>();
    Plot votingPlot;
    final Map<UUID, Integer> voteOf = new ConcurrentHashMap<>();
    final Set<String> reported = ConcurrentHashMap.newKeySet();

    // Guess The Build
    final Map<UUID, Integer> gtbPoints = new ConcurrentHashMap<>();
    final List<UUID> builders = new ArrayList<>();
    int round;
    UUID builder;
    int difficulty;
    final List<UUID> guessed = new ArrayList<>();
    final Set<Integer> revealed = new HashSet<>();
    List<Content.Theme> offered = List.of();
    private final java.util.concurrent.atomic.AtomicBoolean closed = new java.util.concurrent.atomic.AtomicBoolean();

    Game(MeteusBuildBattle plugin, Content.Arena arena, World world) {
        this.plugin = plugin;
        this.arena = arena;
        this.world = world;
        for (int i = 0; i < arena.plots().size(); i++) plots.add(new Plot(i, arena.plots().get(i)));
        bar = BossBar.bossBar(plugin.msg("bar.waiting"), 1f, BossBar.Color.YELLOW, BossBar.Overlay.PROGRESS);
        task = Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 20L);
        if (arena.floorNpcs() != null) {
            var core = MeteusCore.get();
            for (int i = 0; i < arena.floorNpcs().size(); i++) {
                Content.FloorNpc n = arena.floorNpcs().get(i);
                core.npcs().spawn(npcId(i), new Location(world, n.x(), n.y(), n.z(), n.yaw(), 0f), plugin.msg("npc.floor"), plugin.msg("npc.floor-sub"),
                    null, p -> plugin.menus().floorFromHand(p, this));
            }
        }
    }

    private String npcId(int i) {
        return "bb:" + world.getName() + ":" + i;
    }

    int players() {
        return everyone.size();
    }

    boolean joinable() {
        return (state == State.WAITING || state == State.STARTING) && players() < arena.maxPlayers();
    }

    boolean building() {
        return state == State.BUILD || state == State.GTB_BUILD || state == State.THEME_VOTE;
    }

    List<Player> online() {
        List<Player> list = new ArrayList<>();
        for (UUID u : everyone) {
            Player p = Bukkit.getPlayer(u);
            if (p != null) list.add(p);
        }
        return list;
    }

    void broadcast(Component c) {
        for (Player p : online()) p.sendMessage(c);
    }

    String timersKey() {
        return arena.type();
    }

    private Content.ClassicTimers classicTimers() {
        return arena.type().equals("team") ? plugin.content().settings.timers().team() : plugin.content().settings.timers().classic();
    }

    private Content.GtbTimers gtbTimers() {
        return plugin.content().settings.timers().gtb();
    }

    private int lobbyTime() {
        return arena.gtb() ? gtbTimers().lobby() : classicTimers().lobby();
    }

    // ---- joining and leaving ------------------------------------------------------------------------

    boolean join(Player p) {
        if (!joinable()) return false;
        everyone.add(p.getUniqueId());
        joinOrder.add(p.getUniqueId());
        plugin.games().track(p, this);
        reset(p);
        p.setGameMode(GameMode.ADVENTURE);
        p.teleport(arena.waiting().at(world));
        p.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.leave"), "leave"));
        p.showBossBar(bar);
        broadcast(plugin.msg("game.joined", Messages.arg("name", p.getName()), Messages.arg("count", players()), Messages.arg("max", arena.maxPlayers())));
        Sounds.queueJoin(p);
        return true;
    }

    void leave(Player p) {
        UUID u = p.getUniqueId();
        if (!everyone.remove(u)) return;
        joinOrder.remove(u);
        plugin.games().untrack(u);
        p.hideBossBar(bar);
        p.resetPlayerTime();
        p.resetPlayerWeather();
        p.setCollidable(true);
        Plot plot = plotOf.remove(u);
        if (plot != null) plot.members.remove(u);
        Content.Theme votedTheme = themeVoteOf.remove(u);
        if (votedTheme != null) themeVotes.merge(votedTheme, -1, Integer::sum);
        voteOf.remove(u);
        broadcast(plugin.msg("game.left", Messages.arg("name", p.getName()), Messages.arg("count", players()), Messages.arg("max", arena.maxPlayers())));
        if (everyone.isEmpty()) {
            close();
            return;
        }
        if (state == State.WAITING || state == State.STARTING || state == State.ENDING) return;
        if (arena.gtb() && u.equals(builder) && state == State.GTB_BUILD) timer = 1;
        builders.remove(u);
        // BuildBattle: alone in a match = the end.
        if (players() < 2) {
            broadcast(plugin.msg("game.only-you"));
            end();
        }
    }

    static void reset(Player p) {
        p.getInventory().clear();
        p.getEquipment().clear();
        p.clearActivePotionEffects();
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(20.0);
        p.setHealth(20.0);
        p.setFoodLevel(20);
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setLevel(0);
        p.setExp(0);
        p.setAllowFlight(false);
        p.setFlying(false);
    }

    // ---- the clock ----------------------------------------------------------------------------------

    private void tick() {
        switch (state) {
            case WAITING -> {
                bar.name(plugin.msg("bar.waiting")).progress(1f);
                if (players() >= arena.minPlayers()) {
                    state = State.STARTING;
                    timer = lobbyTime();
                    broadcast(plugin.msg("game.enough"));
                } else if (!everyone.isEmpty() && waitingNotice-- <= 0) {
                    waitingNotice = 30;
                    broadcast(plugin.msg("game.waiting", Messages.arg("min", arena.minPlayers())));
                }
            }
            case STARTING -> {
                if (players() < arena.minPlayers()) {
                    state = State.WAITING;
                    waitingNotice = 0;
                    for (Player p : online()) {
                        p.setLevel(0);
                        p.setExp(0);
                    }
                    break;
                }
                bar.name(plugin.msg("bar.starting", Messages.arg("seconds", timer))).progress(clamp(timer / (float) lobbyTime()));
                for (Player p : online()) {
                    p.setLevel(timer);
                    p.setExp(clamp(timer / (float) lobbyTime()));
                    if (timer <= 5 && timer > 0) Sounds.countdown(p, timer);
                }
                if (timer <= 0) start();
                else timer--;
            }
            case THEME_VOTE -> {
                bar.name(plugin.msg("bar.theme-vote", Messages.arg("seconds", timer))).progress(clamp(timer / (float) classicTimers().themeVote()));
                if (timer <= 0) startBuild();
                else timer--;
            }
            case BUILD -> buildTick();
            case PLOT_VOTE -> {
                bar.name(plugin.msg("bar.vote", Messages.arg("seconds", timer))).progress(clamp(timer / (float) classicTimers().plotVote()));
                if (timer <= 0) nextPlot();
                else timer--;
            }
            case GTB_SELECT -> {
                bar.name(plugin.msg("bar.gtb-select", Messages.arg("seconds", timer))).progress(1f);
                if (timer <= 0) chooseTheme(ThreadLocalRandom.current().nextInt(1, 4), null);
                else timer--;
            }
            case GTB_BUILD -> gtbTick();
            case GTB_DELAY -> {
                if (timer <= 0) nextBuilder();
                else timer--;
            }
            case ENDING -> {
                if (plugin.content().settings.fireworks() && timer % 2 == 0) {
                    for (Player p : online()) p.getWorld().spawn(p.getLocation(), Firework.class);
                }
                if (timer <= 0) close();
                else timer--;
            }
        }
    }

    private static float clamp(float f) {
        return Math.max(0f, Math.min(1f, f));
    }

    private void start() {
        started = Instant.now();
        if (!arena.gtb()) distributePlots();
        particlesTask = Bukkit.getScheduler().runTaskTimer(plugin, this::particles, 20L, plugin.content().settings.particleRefreshTicks());
        if (arena.gtb()) {
            for (UUID u : everyone) gtbPoints.put(u, 0);
            builders.addAll(joinOrder);
            round = 0;
            state = State.GTB_DELAY;
            timer = gtbTimers().delay();
            for (Player p : online()) {
                p.getInventory().clear();
                p.setGameMode(GameMode.ADVENTURE);
                p.setAllowFlight(true);
                p.setFlying(true);
                p.setCollidable(false);
            }
            return;
        }
        // Five random themes (BuildBattle's vote menu), no blacklisted one.
        List<Content.Theme> pool = new ArrayList<>(plugin.content().classicThemes(arena.type()));
        pool.removeIf(t -> plugin.content().themes.blacklist().contains(t.en().toLowerCase(Locale.ROOT)));
        Collections.shuffle(pool);
        for (Content.Theme t : pool.subList(0, Math.min(5, pool.size()))) themeVotes.put(t, 0);
        state = State.THEME_VOTE;
        timer = classicTimers().themeVote();
        for (Player p : online()) {
            p.getInventory().clear();
            p.setGameMode(GameMode.CREATIVE);
            p.setAllowFlight(true);
            p.setFlying(true);
            p.getInventory().setItem(4, Items.named(Material.PAPER, plugin.msg("item.theme-vote"), "theme"));
            p.getInventory().setItem(8, Items.named(Material.NETHER_STAR, plugin.msg("item.options"), "options"));
            plugin.menus().themeVote(p, this);
        }
    }

    /** One plot each in join order; teams: two per plot, party members together. */
    private void distributePlots() {
        List<UUID> order = new ArrayList<>(joinOrder);
        if (arena.teamSize() > 1) {
            List<UUID> paired = new ArrayList<>();
            for (UUID u : order) {
                if (paired.contains(u)) continue;
                paired.add(u);
                var party = MeteusCore.get().parties().of(u).orElse(null);
                if (party != null) {
                    for (UUID m : party.members()) {
                        if (!m.equals(u) && order.contains(m) && !paired.contains(m)) {
                            paired.add(m);
                            break;
                        }
                    }
                }
            }
            order = paired;
        }
        int i = 0;
        for (UUID u : order) {
            Plot plot = plots.get(Math.min(i / arena.teamSize(), plots.size() - 1));
            plot.members.add(u);
            plotOf.put(u, plot);
            i++;
        }
        for (Player p : online()) {
            Plot plot = plotOf.get(p.getUniqueId());
            if (plot != null && !arena.gtb()) p.teleport(plot.teleport(world));
        }
    }

    // ---- solo / teams: theme vote, build, plot vote ----------------------------------------------

    void voteTheme(Player p, Content.Theme t) {
        if (state != State.THEME_VOTE || !themeVotes.containsKey(t)) return;
        Content.Theme before = themeVoteOf.put(p.getUniqueId(), t);
        if (t.equals(before)) return;
        if (before != null) themeVotes.merge(before, -1, Integer::sum);
        themeVotes.merge(t, 1, Integer::sum);
        p.sendMessage(plugin.msg("theme.voted", Messages.arg("theme", t.ko())));
        Sounds.click(p);
    }

    private void startBuild() {
        int most = themeVotes.values().stream().max(Integer::compare).orElse(0);
        List<Content.Theme> best = themeVotes.entrySet().stream().filter(e -> e.getValue() == most).map(Map.Entry::getKey).toList();
        theme = best.isEmpty() ? plugin.content().classicThemes(arena.type()).getFirst() : best.get(ThreadLocalRandom.current().nextInt(best.size()));
        state = State.BUILD;
        timer = classicTimers().build();
        for (Player p : online()) {
            p.closeInventory();
            p.getInventory().remove(Material.PAPER);
            Plot plot = plotOf.get(p.getUniqueId());
            if (plot != null) p.teleport(plot.teleport(world));
            p.showTitle(Title.title(plugin.msg("title.theme", Messages.arg("theme", theme.ko())), plugin.msg("title.theme-sub")));
            p.sendMessage(plugin.msg("game.started", Messages.arg("theme", theme.ko())));
            Sounds.fightStart(p);
        }
    }

    private void buildTick() {
        bar.name(plugin.msg("bar.build", Messages.arg("theme", theme.ko()), Messages.arg("time", clock(timer)))).progress(clamp(timer / (float) classicTimers().build()));
        if (plugin.content().settings.buildTimeNotices().contains(timer)) broadcast(plugin.msg("game.time-left", Messages.arg("time", clock(timer))));
        keepInPlots();
        if (timer <= 0) {
            state = State.PLOT_VOTE;
            for (Plot plot : plots) if (!plot.members.isEmpty()) voteQueue.add(plot);
            for (Player p : online()) {
                p.getInventory().clear();
                p.setGameMode(GameMode.ADVENTURE);
                p.setAllowFlight(true);
                p.setFlying(true);
                giveVoteItems(p);
            }
            broadcast(plugin.msg("game.build-over"));
            nextPlot();
            return;
        }
        timer--;
    }

    /** BuildBattle: no flying more than five blocks out of your plot. */
    private void keepInPlots() {
        for (Player p : online()) {
            Plot plot = plotOf.get(p.getUniqueId());
            if (plot != null && !plot.containsWithMargin(p.getLocation(), 5)) {
                p.teleport(plot.teleport(world));
                p.sendMessage(plugin.msg("game.stay-in-plot"));
            }
        }
    }

    private void giveVoteItems(Player p) {
        List<Content.Vote> votes = plugin.content().options.votes();
        for (int i = 0; i < votes.size() && i < 8; i++) {
            Content.Vote v = votes.get(i);
            Material m = Material.matchMaterial(v.icon());
            p.getInventory().setItem(i, Items.named(m == null ? Material.TERRACOTTA : m, plugin.msg("vote.item." + v.points()), "vote:" + v.points()));
        }
        p.getInventory().setItem(8, Items.named(Material.BOOK, plugin.msg("vote.report"), "report"));
    }

    void vote(Player p, int points) {
        if (state != State.PLOT_VOTE || votingPlot == null) return;
        if (votingPlot.member(p)) {
            p.sendMessage(plugin.msg("vote.own"));
            return;
        }
        voteOf.put(p.getUniqueId(), points);
        p.sendMessage(plugin.msg("vote.cast", Messages.arg("vote", plugin.msg("vote.item." + points))));
        p.playSound(p.getLocation(), org.bukkit.Sound.ENTITY_CAT_PURREOW, 1f, 1f);
    }

    /** The visited plot gets every voter's points (3 when they did not vote); then the next plot, or the results. */
    private void nextPlot() {
        if (votingPlot != null) {
            for (Player p : online()) if (!votingPlot.member(p)) votingPlot.points += voteOf.getOrDefault(p.getUniqueId(), 3);
            broadcast(plugin.msg("vote.was", Messages.arg("names", names(votingPlot))));
            voteOf.clear();
        }
        if (voteQueue.isEmpty()) {
            results();
            return;
        }
        votingPlot = voteQueue.removeFirst();
        timer = classicTimers().plotVote();
        Location at = votingPlot.teleport(world);
        for (Player p : online()) {
            p.teleport(at);
            votingPlot.show(p);
            p.showTitle(Title.title(plugin.msg("title.vote"), plugin.msg("title.vote-sub")));
        }
        broadcast(plugin.msg("vote.next"));
    }

    String names(Plot plot) {
        List<String> n = new ArrayList<>();
        for (UUID u : plot.members) {
            Player p = Bukkit.getPlayer(u);
            n.add(p == null ? "?" : p.getName());
        }
        return String.join(", ", n);
    }

    private void results() {
        List<Plot> ranked = new ArrayList<>(plots.stream().filter(p -> !p.members.isEmpty()).toList());
        ranked.sort(Comparator.comparingInt((Plot p) -> p.points).reversed());
        List<Component> lines = new ArrayList<>();
        lines.add(plugin.msg("results.header", Messages.arg("theme", theme.ko())));
        for (int i = 0; i < Math.min(3, ranked.size()); i++) {
            lines.add(plugin.msg("results.place", Messages.arg("place", i + 1), Messages.arg("names", names(ranked.get(i))),
                Messages.arg("points", ranked.get(i).points)));
        }
        for (Player p : online()) {
            lines.forEach(p::sendMessage);
            Plot mine = plotOf.get(p.getUniqueId());
            if (mine != null) p.sendMessage(plugin.msg("results.you", Messages.arg("place", ranked.indexOf(mine) + 1), Messages.arg("points", mine.points)));
        }
        if (!ranked.isEmpty()) {
            Plot win = ranked.getFirst();
            Location at = win.teleport(world);
            for (Player p : online()) {
                p.teleport(at);
                win.show(p);
                if (win.member(p)) {
                    Effects.victory(p, win.points + "점");
                    MeteusCore.get().cosmetics().celebrate(p);
                } else Effects.defeat(p, null);
                p.showTitle(Title.title(plugin.msg("title.winner", Messages.arg("names", names(win))), plugin.msg("title.winner-sub",
                    Messages.arg("points", win.points))));
            }
        }
        recordClassic(ranked);
        end();
    }

    // ---- Guess The Build --------------------------------------------------------------------------

    private void nextBuilder() {
        builder = null;
        while (round < builders.size()) {
            UUID next = builders.get(round);
            if (everyone.contains(next) && Bukkit.getPlayer(next) != null) {
                builder = next;
                break;
            }
            round++;
        }
        if (builder == null) {
            gtbResults();
            return;
        }
        round++;
        guessed.clear();
        revealed.clear();
        theme = null;
        // Guess The Build: the rounds use the plots in turn (more players than plots: a used plot is cleared first).
        Plot plot = plots.get((round - 1) % plots.size());
        if (round > plots.size()) plot.reset(world, floorMaterial());
        plot.members.clear();
        plot.members.add(builder);
        plotOf.put(builder, plot);
        Location at = plot.teleport(world);
        Player b = Bukkit.getPlayer(builder);
        for (Player p : online()) {
            p.teleport(at);
            plot.show(p);
            p.setGameMode(p.getUniqueId().equals(builder) ? GameMode.CREATIVE : GameMode.ADVENTURE);
            p.setAllowFlight(true);
            p.setFlying(true);
            p.getInventory().clear();
            if (!p.getUniqueId().equals(builder)) p.showTitle(Title.title(Component.empty(), plugin.msg("gtb.selecting", Messages.arg("name", b.getName()))));
        }
        b.getInventory().setItem(8, Items.named(Material.NETHER_STAR, plugin.msg("item.options"), "options"));
        // Three themes to choose from, one of each difficulty.
        List<Content.Theme> choice = new ArrayList<>();
        for (int d = 1; d <= 3; d++) {
            List<Content.Theme> list = plugin.content().themes.gtb().of(d);
            choice.add(list.get(ThreadLocalRandom.current().nextInt(list.size())));
        }
        offered = choice;
        state = State.GTB_SELECT;
        timer = gtbTimers().themeSelect();
        plugin.menus().gtbThemes(b, this);
    }

    /** The builder's choice (difficulty 1-3), or a random theme of a random difficulty when time ran out. */
    void chooseTheme(int difficulty, Player who) {
        if (state != State.GTB_SELECT) return;
        if (who != null && !who.getUniqueId().equals(builder)) return;
        this.difficulty = difficulty;
        theme = offered.size() >= difficulty ? offered.get(difficulty - 1)
            : plugin.content().themes.gtb().of(difficulty).get(ThreadLocalRandom.current().nextInt(plugin.content().themes.gtb().of(difficulty).size()));
        state = State.GTB_BUILD;
        timer = gtbTimers().build();
        Player b = Bukkit.getPlayer(builder);
        if (b != null) {
            b.closeInventory();
            b.sendActionBar(plugin.msg("gtb.your-theme", Messages.arg("theme", theme.ko())));
            b.sendMessage(plugin.msg("gtb.your-theme-chat", Messages.arg("theme", theme.ko()), Messages.arg("points", difficulty)));
        }
        for (Player p : online()) {
            p.showTitle(Title.title(plugin.msg("gtb.start-guessing"), Component.empty()));
            p.sendMessage(plugin.msg("gtb.round", Messages.arg("round", round), Messages.arg("rounds", builders.size())));
        }
    }

    private void gtbTick() {
        Player b = builder == null ? null : Bukkit.getPlayer(builder);
        bar.name(plugin.msg("bar.gtb-build", Messages.arg("name", b == null ? "?" : b.getName()), Messages.arg("time", clock(timer))))
            .progress(clamp(timer / (float) gtbTimers().build()));
        if (b == null) timer = Math.min(timer, 0);
        String t = theme.ko();
        if (timer == 90) broadcast(plugin.msg("gtb.length", Messages.arg("n", t.replace(" ", "").length())));
        if (timer <= 70 && timer % 10 == 0 && t.length() - revealed.size() > 2) {
            List<Integer> hidden = new ArrayList<>();
            for (int i = 0; i < t.length(); i++) if (!Character.isWhitespace(t.charAt(i)) && !revealed.contains(i)) hidden.add(i);
            if (hidden.size() > 2) revealed.add(hidden.get(ThreadLocalRandom.current().nextInt(hidden.size())));
        }
        for (Player p : online()) {
            if (p.getUniqueId().equals(builder)) {
                p.sendActionBar(plugin.msg("gtb.your-theme", Messages.arg("theme", t)));
            } else if (guessed.contains(p.getUniqueId())) {
                p.sendActionBar(Component.text(t));
            } else if (timer <= 90) {
                p.sendActionBar(Component.text(mask(t)));
            }
        }
        if (plugin.content().settings.buildTimeNotices().contains(timer)) broadcast(plugin.msg("game.time-left", Messages.arg("time", clock(timer))));
        if (b != null) {
            Plot plot = plotOf.get(builder);
            for (Player p : online()) {
                if (!plot.containsWithMargin(p.getLocation(), 5)) {
                    p.teleport(plot.teleport(world));
                    p.sendMessage(plugin.msg("game.stay-in-plot"));
                }
            }
        }
        if (timer <= 0) {
            broadcast(plugin.msg("gtb.was", Messages.arg("theme", t)));
            for (Player p : online()) p.showTitle(Title.title(plugin.msg("gtb.was-title"), plugin.msg("gtb.was-sub", Messages.arg("theme", t))));
            if (b != null) {
                b.setGameMode(GameMode.ADVENTURE);
                b.getInventory().clear();
            }
            if (round >= builders.size()) {
                gtbResults();
                return;
            }
            state = State.GTB_DELAY;
            timer = gtbTimers().delay();
            return;
        }
        timer--;
    }

    private String mask(String t) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < t.length(); i++) {
            char c = t.charAt(i);
            if (Character.isWhitespace(c)) sb.append("  ");
            else if (revealed.contains(i)) sb.append(c).append(' ');
            else sb.append("_ ");
        }
        return sb.toString().strip();
    }

    static String normalize(String s) {
        return s.toLowerCase(Locale.ROOT).replace(" ", "").replace("-", "").replace("'", "");
    }

    /** A chat line during a GTB round: true when it was a correct guess (the line is not shown then). */
    boolean guess(Player p, String message) {
        if (state != State.GTB_BUILD || theme == null) return false;
        if (p.getUniqueId().equals(builder) || guessed.contains(p.getUniqueId())) return false;
        String m = normalize(message);
        if (!m.equals(normalize(theme.ko())) && !m.equals(normalize(theme.en()))) return false;
        int place = guessed.size();
        guessed.add(p.getUniqueId());
        gtbPoints.merge(p.getUniqueId(), difficulty, Integer::sum);
        List<Integer> bonus = plugin.content().settings.guessingPoints();
        if (place < bonus.size()) gtbPoints.merge(p.getUniqueId(), Math.max(0, bonus.get(place)), Integer::sum);
        // BuildBattle meant the builder to earn the theme's points for the first correct guess (its code set the
        // builder's total to the guesser's; fixed here).
        if (place == 0 && builder != null) gtbPoints.merge(builder, difficulty, Integer::sum);
        broadcast(plugin.msg("gtb.guessed", Messages.arg("name", p.getName())));
        p.sendMessage(plugin.msg("gtb.plus", Messages.arg("points", difficulty)));
        Sounds.success(p);
        if (timer >= 15) timer -= gtbTimers().shortener();
        if (guessed.size() >= players() - 1) {
            timer = Math.min(timer, gtbTimers().allGuessed());
            broadcast(plugin.msg("gtb.all-guessed"));
        }
        return true;
    }

    /** Who hears a chat line during a GTB round: those who guessed and the builder talk among themselves. */
    boolean hears(Player sender, Player viewer) {
        if (state != State.GTB_BUILD) return true;
        boolean insider = sender.getUniqueId().equals(builder) || guessed.contains(sender.getUniqueId());
        if (!insider) return true;
        return viewer.getUniqueId().equals(builder) || guessed.contains(viewer.getUniqueId());
    }

    List<Map.Entry<UUID, Integer>> gtbRanking() {
        List<Map.Entry<UUID, Integer>> list = new ArrayList<>(gtbPoints.entrySet());
        list.sort(Map.Entry.<UUID, Integer>comparingByValue().reversed());
        return list;
    }

    private void gtbResults() {
        List<Map.Entry<UUID, Integer>> ranking = gtbRanking();
        broadcast(plugin.msg("results.gtb-header"));
        for (int i = 0; i < Math.min(3, ranking.size()); i++) {
            Player p = Bukkit.getPlayer(ranking.get(i).getKey());
            broadcast(plugin.msg("results.place", Messages.arg("place", i + 1), Messages.arg("names", p == null ? "?" : p.getName()),
                Messages.arg("points", ranking.get(i).getValue())));
        }
        UUID winner = ranking.isEmpty() ? null : ranking.getFirst().getKey();
        for (Player p : online()) {
            p.setGameMode(GameMode.ADVENTURE);
            if (p.getUniqueId().equals(winner)) {
                Effects.victory(p, null);
                MeteusCore.get().cosmetics().celebrate(p);
            } else Effects.defeat(p, null);
        }
        recordGtb(ranking);
        end();
        timer = plugin.content().settings.gtbEndTime();
    }

    // ---- particles, the end, records --------------------------------------------------------------

    private void particles() {
        int amount = plugin.content().settings.particleAmount();
        for (Plot plot : plots) {
            for (Plot.PlacedParticle pp : plot.particles) {
                try {
                    world.spawnParticle(pp.particle(), pp.at(), amount, 0.5, 0.5, 0.5, 0, Menus.data(pp.particle()));
                } catch (IllegalArgumentException ignored) {
                    // a particle that needs data we cannot give: skipped
                }
            }
        }
    }

    private void end() {
        if (state == State.ENDING) return;
        state = State.ENDING;
        timer = plugin.content().settings.endTime();
        bar.name(plugin.msg("bar.ended")).progress(1f);
        for (Player p : online()) {
            p.getInventory().clear();
            p.setGameMode(GameMode.ADVENTURE);
            p.setAllowFlight(true);
            p.setFlying(true);
        }
    }

    private void recordClassic(List<Plot> ranked) {
        Map<UUID, Integer> places = new HashMap<>();
        Map<UUID, Integer> points = new HashMap<>();
        for (int i = 0; i < ranked.size(); i++) {
            for (UUID u : ranked.get(i).members) {
                places.put(u, i + 1);
                points.put(u, ranked.get(i).points);
            }
        }
        record(places, points, "buildbattle:" + arena.type());
    }

    private void recordGtb(List<Map.Entry<UUID, Integer>> ranking) {
        Map<UUID, Integer> places = new HashMap<>();
        Map<UUID, Integer> points = new HashMap<>();
        for (int i = 0; i < ranking.size(); i++) {
            places.put(ranking.get(i).getKey(), i + 1);
            points.put(ranking.get(i).getKey(), ranking.get(i).getValue());
        }
        record(places, points, "buildbattle:gtb");
    }

    /** One record: places (tied points share a place), a rating by place per mode, totals. */
    private void record(Map<UUID, Integer> places, Map<UUID, Integer> points, String mode) {
        if (places.size() < 2) return;
        List<UUID> order = new ArrayList<>(places.keySet());
        order.sort(Comparator.comparingInt(places::get));
        StatsRepository stats = MeteusCore.get().stats();
        Map<UUID, CompletableFuture<Map<String, StatsRepository.Rating>>> loads = new HashMap<>();
        for (UUID u : order) loads.put(u, stats.ratings(u, mode).exceptionally(e -> Map.of()));
        CompletableFuture.allOf(loads.values().toArray(CompletableFuture[]::new)).thenAccept(v -> {
            int[] ratings = new int[order.size()];
            int[] placeArr = new int[order.size()];
            for (int i = 0; i < order.size(); i++) {
                ratings[i] = loads.get(order.get(i)).join().getOrDefault(mode, StatsRepository.Rating.fresh(mode)).elo();
                // equal points = the same place
                int p = places.get(order.get(i));
                for (int j = 0; j < i; j++) if (points.get(order.get(j)).equals(points.get(order.get(i)))) p = Math.min(p, placeArr[j]);
                placeArr[i] = p;
            }
            int[] changes = Elo.placementChanges(ratings, placeArr);
            List<StatsRepository.Participant> participants = new ArrayList<>();
            for (int i = 0; i < order.size(); i++) {
                UUID u = order.get(i);
                boolean won = placeArr[i] == 1;
                int pts = points.getOrDefault(u, 0);
                Plot plot = plotOf.get(u);
                participants.add(new StatsRepository.Participant(u, plot == null ? "-" : String.valueOf(plot.index), placeArr[i], mode, ratings[i],
                    Elo.apply(ratings[i], changes[i]), won, List.of(
                        new StatsRepository.Counter("buildbattle", "games", StatsRepository.Op.ADD, 1),
                        new StatsRepository.Counter("buildbattle", won ? "wins" : "losses", StatsRepository.Op.ADD, 1),
                        new StatsRepository.Counter("buildbattle", "points", StatsRepository.Op.ADD, pts),
                        new StatsRepository.Counter("buildbattle", "highest_points", StatsRepository.Op.MAX, pts)), 0));
            }
            String data = "{\"arena\":\"" + arena.id() + "\",\"theme\":\"" + (theme == null ? "" : theme.en().replace("\"", "")) + "\"}";
            MeteusCore.get().matches().record(new StatsRepository.Match(id, "buildbattle", arena.id(), Meteus.instance(),
                started == null ? Instant.now() : started, Instant.now(), data, participants));
        }).exceptionally(error -> {
            plugin.getLogger().warning("Build Battle match " + id + " not recorded: " + error);
            return null;
        });
    }

    void close() {
        if (!closed.compareAndSet(false, true)) return;
        if (task != null) task.cancel();
        if (particlesTask != null) particlesTask.cancel();
        if (arena.floorNpcs() != null) for (int i = 0; i < arena.floorNpcs().size(); i++) MeteusCore.get().npcs().remove(npcId(i));
        plugin.games().closed(this);
        for (UUID u : new ArrayList<>(everyone)) {
            Player p = Bukkit.getPlayer(u);
            plugin.games().untrack(u);
            if (p == null) continue;
            p.hideBossBar(bar);
            p.resetPlayerTime();
            p.resetPlayerWeather();
            p.setCollidable(true);
            p.sendMessage(plugin.msg("game.to-lobby"));
            plugin.lobby().send(p);
        }
        everyone.clear();
        for (Player p : world.getPlayers()) plugin.lobby().send(p);
        try {
            MeteusCore.get().worlds().releaseQuietly(world);
        } catch (Throwable t) {
            plugin.getLogger().warning("Failed to release world " + world.getName() + ": " + t);
        }
    }

    Material floorMaterial() {
        Material m = Material.matchMaterial(plugin.content().settings.defaultFloor());
        return m == null ? Material.OAK_LOG : m;
    }

    static String clock(int seconds) {
        return String.format("%d:%02d", Math.max(0, seconds) / 60, Math.max(0, seconds) % 60);
    }

    Duration elapsed() {
        return started == null ? Duration.ZERO : Duration.between(started, Instant.now());
    }
}
