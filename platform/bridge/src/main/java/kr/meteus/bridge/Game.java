package kr.meteus.bridge;

import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.rank.Rank;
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
import org.bukkit.block.Block;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.LeatherArmorMeta;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;
import org.bukkit.scheduler.BukkitTask;
import kr.meteus.engine.MeteusEngineBukkit;

/**
 * One The Bridge match on a fresh clone (TheBridge 1.1.4-dev6 flow): players wait on the map, choose a
 * kit and a base; at the start everyone gets the kit and drops from their base's cage. Jumping into
 * another base's portal scores a point and resets the round: everyone back into the cages, healed and
 * re-equipped, the cages open after the reset seconds; every N rounds the placed blocks are cleared.
 * The first base to the goal wins; when the time runs out the base with the most points wins.
 */
final class Game {
    enum State { WAITING, STARTING, PLAYING, ENDING }

    final UUID id = UUID.randomUUID();
    final MeteusBridge plugin;
    final Content.Arena arena;
    final World world;
    final Content.Box border;
    final List<Content.Box> areas = new ArrayList<>();
    final List<Content.Box> portals = new ArrayList<>();
    final List<Content.Box> cages = new ArrayList<>();
    final List<Material> cageFloors = new ArrayList<>();
    final List<List<UUID>> bases = new ArrayList<>();
    final int[] points;
    final Set<UUID> everyone = ConcurrentHashMap.newKeySet();
    final Map<UUID, String> kits = new ConcurrentHashMap<>();
    final Map<UUID, Integer> wanted = new ConcurrentHashMap<>();
    final Map<UUID, Integer> kills = new ConcurrentHashMap<>();
    final Map<UUID, Integer> deaths = new ConcurrentHashMap<>();
    final Map<UUID, Integer> scored = new ConcurrentHashMap<>();
    final Map<UUID, Integer> xp = new ConcurrentHashMap<>();
    /** Everyone who was in a base when the match started (also those who left), for the record. */
    final Map<UUID, Integer> played = new ConcurrentHashMap<>();
    final Map<UUID, UUID> hits = new ConcurrentHashMap<>();
    final Set<Long> placed = ConcurrentHashMap.newKeySet();
    final long[] noFallUntil;
    volatile State state = State.WAITING;
    volatile int timer;
    volatile int resetCountdown;
    int round;
    int winner = -2;
    Instant started;
    private final BossBar bar;
    private final BukkitTask task;
    private int waitingNotice;
    private final java.util.concurrent.atomic.AtomicBoolean closed = new java.util.concurrent.atomic.AtomicBoolean();

    Game(MeteusBridge plugin, Content.Arena arena, World world) {
        this.plugin = plugin;
        this.arena = arena;
        this.world = world;
        this.border = Content.Box.of(arena.border());
        for (Content.Base b : arena.bases()) {
            areas.add(Content.Box.of(b.area()));
            portals.add(Content.Box.of(b.portal()));
            Content.Box cage = b.cage() == null ? null : Content.Box.of(b.cage());
            cages.add(cage);
            cageFloors.add(cage == null ? null : cage.center(world));
            bases.add(new ArrayList<>());
        }
        points = new int[arena.bases().size()];
        noFallUntil = new long[arena.bases().size()];
        timer = 0;
        bar = BossBar.bossBar(plugin.msg("bar.waiting"), 1f, BossBar.Color.BLUE, BossBar.Overlay.PROGRESS);
        task = Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 20L);
    }

    int players() {
        return everyone.size();
    }

    boolean full() {
        return players() >= arena.slots();
    }

    int baseOf(UUID uuid) {
        for (int i = 0; i < bases.size(); i++) if (bases.get(i).contains(uuid)) return i;
        return -1;
    }

    boolean teammates(Player a, Player b) {
        int ba = baseOf(a.getUniqueId());
        return ba >= 0 && ba == baseOf(b.getUniqueId());
    }

    Content.Base base(int i) {
        return arena.bases().get(i);
    }

    List<Player> online() {
        List<Player> list = new ArrayList<>();
        for (UUID u : everyone) {
            Player p = Bukkit.getPlayer(u);
            if (p != null) list.add(p);
        }
        return list;
    }

    void broadcast(Component message) {
        for (Player p : online()) p.sendMessage(message);
    }

    // ---- joining and leaving ------------------------------------------------------------------------

    boolean join(Player player) {
        if (state != State.WAITING && state != State.STARTING || full()) return false;
        everyone.add(player.getUniqueId());
        kits.putIfAbsent(player.getUniqueId(), plugin.content().defaultKit().id());
        plugin.games().track(player, this);
        prepare(player, 20);
        player.setGameMode(GameMode.ADVENTURE);
        player.teleport(arena.waiting().at(world));
        player.getInventory().setItem(0, Items.named(Material.NETHER_STAR, plugin.msg("item.kit"), "kit"));
        player.getInventory().setItem(1, Items.named(Material.WHITE_WOOL, plugin.msg("item.base"), "base"));
        player.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.leave"), "leave"));
        if (plugin.content().settings.bossbar()) player.showBossBar(bar);
        broadcast(plugin.msg("game.joined", Messages.arg("name", player.getName()), Messages.arg("count", players()),
            Messages.arg("max", arena.slots())));
        Sounds.queueJoin(player);
        return true;
    }

    void leave(Player player) {
        UUID uuid = player.getUniqueId();
        if (!everyone.remove(uuid)) return;
        plugin.games().untrack(uuid);
        player.hideBossBar(bar);
        MeteusCore.get().nameTags().clearGameTag(player);
        int base = baseOf(uuid);
        if (base >= 0) bases.get(base).remove(uuid);
        wanted.remove(uuid);
        hits.remove(uuid);
        hits.values().removeIf(uuid::equals);
        broadcast(plugin.msg("game.left", Messages.arg("name", player.getName()), Messages.arg("count", players()),
            Messages.arg("max", arena.slots())));
        if (everyone.isEmpty()) {
            close();
            return;
        }
        if (state == State.PLAYING) {
            // A base nobody is left in cannot be scored on: the other base wins by forfeit.
            List<Integer> withPlayers = new ArrayList<>();
            for (int i = 0; i < bases.size(); i++) if (!bases.get(i).isEmpty()) withPlayers.add(i);
            if (withPlayers.size() == 1) end(withPlayers.getFirst());
            else if (withPlayers.isEmpty()) end(-1);
        }
    }

    private void prepare(Player p, double health) {
        p.getInventory().clear();
        p.getEquipment().clear();
        p.clearActivePotionEffects();
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(health);
        p.setHealth(health);
        p.setFoodLevel(20);
        p.setSaturation(20f);
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setLevel(0);
        p.setExp(0);
    }

    // ---- the clock ----------------------------------------------------------------------------------

    private void tick() {
        Content.Settings s = plugin.content().settings;
        switch (state) {
            case WAITING -> {
                if (players() >= arena.minPlayers()) {
                    state = State.STARTING;
                    timer = s.waitingTime();
                    broadcast(plugin.msg("game.enough"));
                    break;
                }
                bar.name(plugin.msg("bar.waiting")).progress(1f);
                if (!everyone.isEmpty() && waitingNotice-- <= 0) {
                    waitingNotice = 45;
                    broadcast(plugin.msg("game.waiting", Messages.arg("min", arena.minPlayers())));
                }
            }
            case STARTING -> {
                if (players() < arena.minPlayers()) {
                    state = State.WAITING;
                    waitingNotice = 0;
                    broadcast(plugin.msg("game.waiting", Messages.arg("min", arena.minPlayers())));
                    for (Player p : online()) {
                        p.setLevel(0);
                        p.setExp(0);
                    }
                    break;
                }
                if (full() && timer > s.startOnFull()) {
                    timer = s.startOnFull();
                    broadcast(plugin.msg("game.start-in", Messages.arg("seconds", timer)));
                }
                bar.name(plugin.msg("bar.starting", Messages.arg("seconds", timer))).progress(Math.max(0f, Math.min(1f, timer / (float) s.waitingTime())));
                for (Player p : online()) {
                    p.setLevel(timer);
                    p.setExp(Math.max(0f, Math.min(1f, timer / (float) s.waitingTime())));
                    if (timer <= 5 && timer > 0) {
                        p.showTitle(Title.title(plugin.msg("title.countdown", Messages.arg("seconds", timer)), Component.empty(),
                            Title.Times.times(Duration.ZERO, Duration.ofMillis(1100), Duration.ZERO)));
                        Sounds.countdown(p, timer);
                    }
                }
                if (timer <= 0) start();
                else timer--;
            }
            case PLAYING -> playTick();
            case ENDING -> {
                if (timer <= 0) close();
                else timer--;
            }
        }
    }

    private void start() {
        state = State.PLAYING;
        started = Instant.now();
        timer = plugin.content().settings.gameplayTime();
        // Bases: the chosen one when it has room, otherwise the emptiest; never everyone in one base.
        List<UUID> order = new ArrayList<>(everyone);
        for (UUID u : order) {
            Integer want = wanted.get(u);
            if (want != null && bases.get(want).size() < arena.teamSize()) bases.get(want).add(u);
        }
        for (UUID u : order) {
            if (baseOf(u) >= 0) continue;
            int min = 0;
            for (int i = 1; i < bases.size(); i++) if (bases.get(i).size() < bases.get(min).size()) min = i;
            bases.get(min).add(u);
        }
        int max = 0, min = 0;
        for (int i = 1; i < bases.size(); i++) {
            if (bases.get(i).size() > bases.get(max).size()) max = i;
            if (bases.get(i).size() < bases.get(min).size()) min = i;
        }
        if (bases.get(max).size() == players() && players() > 1) {
            for (int i = 0, n = bases.get(max).size() / 2; i < n; i++) bases.get(min).add(bases.get(max).removeFirst());
        }
        for (Player p : online()) {
            int b = baseOf(p.getUniqueId());
            played.put(p.getUniqueId(), b);
            p.closeInventory();
            p.setGameMode(GameMode.SURVIVAL);
            equip(p);
            p.teleport(base(b).spawn().at(world));
            MeteusCore.get().nameTags().gameTag(p, Colors.tag(base(b).color()));
            gainXp(p, 10);
            p.sendMessage(plugin.msg("game.started"));
            Sounds.fightStart(p);
        }
        for (int i = 0; i < bases.size(); i++) openCage(i);
        bar.name(plugin.msg("bar.playing")).progress(1f);
    }

    private void playTick() {
        if (timer == 120 || timer == 60 || timer == 30) {
            for (Player p : online()) p.showTitle(Title.title(plugin.msg("title.time-left"), plugin.msg("title.time-left-sub", Messages.arg("seconds", timer))));
        }
        if (resetCountdown > 0) {
            for (Player p : online()) {
                p.showTitle(Title.title(plugin.msg("title.reset"), plugin.msg("title.reset-sub", Messages.arg("seconds", resetCountdown)),
                    Title.Times.times(Duration.ZERO, Duration.ofMillis(1100), Duration.ofMillis(200))));
                if (resetCountdown == 1) p.sendMessage(plugin.msg("game.reset-run"));
            }
            if (resetCountdown == 1) for (int i = 0; i < bases.size(); i++) openCage(i);
            resetCountdown--;
        }
        if (everyone.isEmpty()) {
            end(-1);
            return;
        }
        for (int i = 0; i < points.length; i++) {
            if (points[i] >= arena.goal()) {
                end(i);
                return;
            }
        }
        if (timer <= 0) {
            int best = 0;
            boolean tie = false;
            for (int i = 1; i < points.length; i++) {
                if (points[i] > points[best]) {
                    best = i;
                    tie = false;
                } else if (points[i] == points[best]) tie = true;
            }
            end(tie ? -1 : best);
            return;
        }
        timer--;
    }

    // ---- kits, cages, rounds ------------------------------------------------------------------------

    Content.Kit kit(Player p) {
        Content.Kit k = plugin.content().kits.get(kits.get(p.getUniqueId()));
        return k == null ? plugin.content().defaultKit() : k;
    }

    /** The kit (TheBridge kits: weapon, tools, food; team leather or iron armour; health) and the team's blocks in slot 8. */
    void equip(Player p) {
        Content.Kit k = kit(p);
        int b = baseOf(p.getUniqueId());
        prepare(p, k.maxHealth() == null ? 20 : k.maxHealth());
        for (Content.Item item : k.items()) {
            if (item.slot() != null) p.getInventory().setItem(item.slot(), item.stack());
            else p.getInventory().addItem(item.stack());
        }
        if ("team".equals(k.armor()) && b >= 0) {
            Material[] pieces = {Material.LEATHER_BOOTS, Material.LEATHER_LEGGINGS, Material.LEATHER_CHESTPLATE, Material.LEATHER_HELMET};
            ItemStack[] armor = new ItemStack[4];
            for (int i = 0; i < 4; i++) {
                armor[i] = new ItemStack(pieces[i]);
                armor[i].editMeta(LeatherArmorMeta.class, m -> {
                    m.setColor(Colors.leather(base(b).color()));
                    m.setUnbreakable(true);
                });
            }
            p.getInventory().setArmorContents(armor);
        } else if ("iron".equals(k.armor())) {
            p.getInventory().setArmorContents(new ItemStack[] {new ItemStack(Material.IRON_BOOTS), new ItemStack(Material.IRON_LEGGINGS),
                new ItemStack(Material.IRON_CHESTPLATE), new ItemStack(Material.IRON_HELMET)});
        }
        if (b >= 0) {
            ItemStack blocks = new ItemStack(Colors.block(base(b).color(), plugin.content().settings.blockMaterial()), 64);
            if (p.getInventory().getItem(8) == null) p.getInventory().setItem(8, blocks);
            else p.getInventory().addItem(blocks);
        }
    }

    private void openCage(int i) {
        Content.Box cage = cages.get(i);
        if (cage == null || cageFloors.get(i) == null || cageFloors.get(i) == Material.AIR) return;
        cage.fill(world, Material.AIR);
        noFallUntil[i] = System.currentTimeMillis() + 4000;
        for (UUID u : bases.get(i)) {
            Player p = Bukkit.getPlayer(u);
            if (p != null) MeteusCore.get().anticheat().exemptForTicks(p, 80);
        }
    }

    private void closeCage(int i) {
        Content.Box cage = cages.get(i);
        if (cage == null || cageFloors.get(i) == null || cageFloors.get(i) == Material.AIR) return;
        cage.fill(world, cageFloors.get(i));
    }

    boolean resetting() {
        return resetCountdown > 0;
    }

    /** A point for {@code scorer}'s base after jumping into {@code into}'s portal. */
    void score(Player scorer, int into) {
        int own = baseOf(scorer.getUniqueId());
        if (own < 0 || into == own || bases.get(into).isEmpty()) return;
        points[own]++;
        scored.merge(scorer.getUniqueId(), 1, Integer::sum);
        gainXp(scorer, 10);
        Component title = plugin.msg("title.scored", Messages.arg("base", Colors.name(base(own).color())), Messages.arg("player", scorer.getName()));
        Component subtitle = plugin.msg("title.scored-sub", Messages.arg("into", Colors.name(base(into).color())));
        for (Player p : online()) p.showTitle(Title.title(title, subtitle, Title.Times.times(Duration.ofMillis(250), Duration.ofSeconds(4), Duration.ofMillis(250))));
        broadcast(plugin.msg("game.scored", Messages.arg("base", Colors.name(base(own).color())), Messages.arg("player", scorer.getName()),
            Messages.arg("into", Colors.name(base(into).color())), Messages.arg("points", points[own]), Messages.arg("goal", arena.goal())));
        for (Player p : online()) Sounds.roundScore(p);
        if (points[own] >= arena.goal()) {
            end(own);
            return;
        }
        resetRound();
    }

    /**
     * Every block the players placed goes back to air. One engine call writes all of them and sends
     * one section update per section, instead of a block lookup and a block write per placed block
     * (The Bridge keeps every placed block until the arena's reset round).
     */
    private void clearPlaced() {
        if (placed.isEmpty()) return;
        if (MeteusEngineBukkit.supported()) {
            long[] positions = new long[placed.size()];
            int i = 0;
            for (long key : placed) positions[i++] = key;
            MeteusEngineBukkit.setBlocksFast(world, positions, Material.AIR.createBlockData(), true);
        } else {
            for (long key : placed) {
                int x = (int) (key >> 38);
                int y = (int) (key << 52 >> 52);
                int z = (int) (key << 26 >> 38);
                world.getBlockAt(x, y, z).setType(Material.AIR, false);
            }
        }
        placed.clear();
    }

    private void resetRound() {
        for (int i = 0; i < bases.size(); i++) closeCage(i);
        resetCountdown = arena.resetTime();
        round++;
        if (arena.resetBlocks() != 0 && round >= arena.resetBlocks()) {
            clearPlaced();
            round = 0;
            broadcast(plugin.msg("game.blocks-reset"));
        }
        hits.clear();
        for (Player p : online()) {
            int b = baseOf(p.getUniqueId());
            if (b < 0) continue;
            plugin.listener().clearCooldowns(p.getUniqueId());
            p.teleport(base(b).spawn().at(world));
            equip(p);
            p.sendMessage(plugin.msg("game.reset"));
            gainXp(p, 2);
        }
    }

    /** Back to the base after a death, re-equipped; the last hitter gets the kill. */
    void died(Player p) {
        UUID uuid = p.getUniqueId();
        plugin.listener().clearCooldowns(uuid);
        deaths.merge(uuid, 1, Integer::sum);
        UUID by = hits.remove(uuid);
        Player killer = by == null ? null : Bukkit.getPlayer(by);
        if (killer != null && everyone.contains(by)) {
            kills.merge(by, 1, Integer::sum);
            gainXp(killer, 2);
            killer.sendMessage(plugin.msg("game.you-killed", Messages.arg("victim", p.getName())));
            broadcast(plugin.msg("game.killed", Messages.arg("victim", p.getName()), Messages.arg("killer", killer.getName())));
            Sounds.kill(killer);
        } else {
            broadcast(plugin.msg("game.died", Messages.arg("victim", p.getName())));
        }
        MeteusCore.get().cosmetics().kill(killer, p, online());
    }

    Location respawn(Player p) {
        int b = baseOf(p.getUniqueId());
        return b < 0 ? arena.spectator().at(world) : base(b).respawn().at(world);
    }

    void respawned(Player p) {
        if (baseOf(p.getUniqueId()) < 0) return;
        p.setGameMode(GameMode.SURVIVAL);
        equip(p);
        p.addPotionEffect(new PotionEffect(PotionEffectType.BLINDNESS, 60, 0, false, false));
    }

    boolean noFall(Player p) {
        int b = baseOf(p.getUniqueId());
        return b >= 0 && System.currentTimeMillis() < noFallUntil[b];
    }

    /** TheBridge: blocks only inside the arena border and outside every base. */
    boolean canBuild(Location at) {
        if (!border.contains(at)) return false;
        for (Content.Box a : areas) if (a.contains(at)) return false;
        return true;
    }

    private void gainXp(Player p, int amount) {
        boolean vip = MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isAtLeast(Rank.VIP)).orElse(false);
        // TheBridge: players with every kit (VIP and up here) earn half as much again.
        xp.merge(p.getUniqueId(), amount + (vip ? (int) Math.ceil(amount / 2.0) : 0), Integer::sum);
    }

    // ---- the end ------------------------------------------------------------------------------------

    void end(int base) {
        if (state == State.ENDING) return;
        state = State.ENDING;
        winner = base;
        timer = plugin.content().settings.endingTime();
        resetCountdown = 0;
        bar.name(plugin.msg("bar.ended")).progress(1f);
        String score = scoreLine();
        for (Player p : online()) {
            int b = baseOf(p.getUniqueId());
            if (base < 0) Effects.draw(p, score);
            else if (b == base) {
                Effects.victory(p, score);
                MeteusCore.get().cosmetics().celebrate(p);
            } else Effects.defeat(p, score);
            p.getInventory().clear();
            p.setGameMode(GameMode.ADVENTURE);
            p.setAllowFlight(true);
        }
        broadcast(base < 0 ? plugin.msg("game.draw", Messages.arg("score", score))
            : plugin.msg("game.won", Messages.arg("base", Colors.name(base(base).color())), Messages.arg("score", score),
                Messages.arg("names", String.join(", ", bases.get(base).stream().map(u -> {
                    Player p = Bukkit.getPlayer(u);
                    return p == null ? "?" : p.getName();
                }).toList()))));
        if (plugin.content().settings.fireworks()) {
            for (Player p : online()) p.getWorld().spawn(p.getLocation(), org.bukkit.entity.Firework.class);
        }
        record();
    }

    String scoreLine() {
        List<String> parts = new ArrayList<>();
        for (int p : points) parts.add(String.valueOf(p));
        return String.join(" - ", parts);
    }

    /** One record: places (winner 1, the other 2; a draw shares 1), team rating per size, totals, experience. */
    private void record() {
        if (played.isEmpty()) return;
        List<Integer> teams = new ArrayList<>();
        for (int i = 0; i < bases.size(); i++) {
            final int b = i;
            if (played.values().stream().anyMatch(v -> v == b)) teams.add(i);
        }
        if (teams.size() < 2) return;
        String mode = "bridge:" + arena.group();
        StatsRepository stats = MeteusCore.get().stats();
        Map<UUID, CompletableFuture<Map<String, StatsRepository.Rating>>> loads = new HashMap<>();
        for (UUID u : played.keySet()) loads.put(u, stats.ratings(u, mode).exceptionally(e -> Map.of()));
        CompletableFuture.allOf(loads.values().toArray(CompletableFuture[]::new)).thenAccept(v -> {
            int[] ratings = new int[teams.size()];
            int[] places = new int[teams.size()];
            Map<UUID, Integer> before = new HashMap<>();
            for (int i = 0; i < teams.size(); i++) {
                int sum = 0, n = 0;
                for (var e : played.entrySet()) {
                    if (e.getValue() != teams.get(i)) continue;
                    int elo = loads.get(e.getKey()).join().getOrDefault(mode, StatsRepository.Rating.fresh(mode)).elo();
                    before.put(e.getKey(), elo);
                    sum += elo;
                    n++;
                }
                ratings[i] = sum / Math.max(1, n);
                places[i] = winner < 0 || teams.get(i) == winner ? 1 : 2;
            }
            int[] changes = Elo.placementChanges(ratings, places);
            List<StatsRepository.Participant> participants = new ArrayList<>();
            for (var e : played.entrySet()) {
                int i = teams.indexOf(e.getValue());
                UUID u = e.getKey();
                boolean won = winner >= 0 && e.getValue() == winner;
                List<StatsRepository.Counter> counters = List.of(
                    new StatsRepository.Counter("bridge", "games", StatsRepository.Op.ADD, 1),
                    new StatsRepository.Counter("bridge", won ? "wins" : "losses", StatsRepository.Op.ADD, 1),
                    new StatsRepository.Counter("bridge", "kills", StatsRepository.Op.ADD, kills.getOrDefault(u, 0)),
                    new StatsRepository.Counter("bridge", "deaths", StatsRepository.Op.ADD, deaths.getOrDefault(u, 0)),
                    new StatsRepository.Counter("bridge", "scored", StatsRepository.Op.ADD, scored.getOrDefault(u, 0)),
                    new StatsRepository.Counter("bridge", "xp", StatsRepository.Op.ADD, xp.getOrDefault(u, 0)));
                participants.add(new StatsRepository.Participant(u, base(e.getValue()).color(), places[i], mode, before.get(u),
                    Elo.apply(before.get(u), changes[i]), won, counters, 0));
            }
            MeteusCore.get().matches().record(new StatsRepository.Match(id, "bridge", arena.id(), Meteus.instance(),
                started == null ? Instant.now() : started, Instant.now(), "{\"arena\":\"" + arena.id() + "\",\"score\":\"" + scoreLine() + "\"}",
                participants));
            Bukkit.getScheduler().runTaskLater(plugin, () -> participants.forEach(p -> {
                Player player = Bukkit.getPlayer(p.uuid());
                if (player != null) plugin.refreshStats(player, true);
            }), 40L);
        }).exceptionally(error -> {
            plugin.getLogger().warning("Bridge match " + id + " not recorded: " + error);
            return null;
        });
    }

    void close() {
        if (!closed.compareAndSet(false, true)) return;
        if (task != null) task.cancel();
        plugin.games().closed(this);
        for (UUID u : new ArrayList<>(everyone)) {
            Player p = Bukkit.getPlayer(u);
            plugin.games().untrack(u);
            if (p == null) continue;
            p.hideBossBar(bar);
            MeteusCore.get().nameTags().clearGameTag(p);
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
}
