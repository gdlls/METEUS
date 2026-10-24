package kr.meteus.tntrun;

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
import java.util.concurrent.ThreadLocalRandom;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.rating.Elo;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import kr.meteus.engine.MeteusEngineBukkit;
import net.kyori.adventure.bossbar.BossBar;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.FireworkEffect;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.block.Block;
import org.bukkit.block.data.BlockData;
import org.bukkit.entity.FallingBlock;
import org.bukkit.entity.Firework;
import org.bukkit.entity.Player;
import org.bukkit.scheduler.BukkitTask;
import org.bukkit.util.Vector;

/**
 * One TNT Run match on a fresh clone (ajTNTRun 1.3.3 flow): players wait, a 30 s countdown starts at
 * the minimum, everyone goes to the start point and spreads out while the pressure plates are off for
 * 10 s. Then every plate a player steps on falls half a second later with the sand and TNT under it.
 * Leaving the arena box or staying above air for 10 s eliminates (spectator); the last runner wins.
 */
final class Game {
    enum State { WAITING, STARTING, PREGAME, PLAYING, ENDING }

    final UUID id = UUID.randomUUID();
    final MeteusTntRun plugin;
    final Content.Arena arena;
    final World world;
    final Set<UUID> everyone = ConcurrentHashMap.newKeySet();
    final Set<UUID> alive = ConcurrentHashMap.newKeySet();
    final List<UUID> out = new ArrayList<>();
    final Set<UUID> runners = ConcurrentHashMap.newKeySet();
    private final Map<UUID, Integer> air = new ConcurrentHashMap<>();
    private final Set<Long> falling = ConcurrentHashMap.newKeySet();
    volatile State state = State.WAITING;
    volatile int timer;
    int seconds;
    UUID winner;
    Instant started;
    private final BossBar bar;
    private final BukkitTask task;
    // The plates that are on their way down, keyed by the plate's block key. One entry per stepped
    // block instead of one scheduler task per stepped block: a player running over a field makes
    // several plates a second, so the old runTaskLater-per-plate storm allocated (and kept alive)
    // hundreds of tasks a match. The queue is drained on the tick after a plate is due.
    private final it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap<Plate> decay = new it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap<>();
    private final List<Plate> duePlates = new ArrayList<>();
    private final BukkitTask decayTask;
    private final java.util.concurrent.atomic.AtomicBoolean closed = new java.util.concurrent.atomic.AtomicBoolean();

    /** A plate, the sand under it and the TNT under that, all scheduled to fall at {@code dueTick}. */
    private record Plate(long dueTick, Block plate, Block sand, Block tnt, long plateKey, long sandKey, long tntKey,
                         BlockData data, Location drop) {
    }

    Game(MeteusTntRun plugin, Content.Arena arena, World world) {
        this.plugin = plugin;
        this.arena = arena;
        this.world = world;
        bar = BossBar.bossBar(Component.empty(), 1f, BossBar.Color.BLUE, BossBar.Overlay.PROGRESS);
        task = Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 20L);
        decayTask = Bukkit.getScheduler().runTaskTimer(plugin, this::drainDecay, 1L, 1L);
    }

    int players() {
        return everyone.size();
    }

    boolean joinable() {
        return (state == State.WAITING || state == State.STARTING) && players() < arena.maxPlayers();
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

    boolean isAlive(Player p) {
        return alive.contains(p.getUniqueId());
    }

    // ---- joining and leaving ------------------------------------------------------------------------

    /** Waiting players join the run; while a run is on, players join as spectators (ajTNTRun). */
    boolean join(Player p) {
        if (players() >= arena.maxPlayers() && state != State.PLAYING) return false;
        everyone.add(p.getUniqueId());
        plugin.games().track(p, this);
        reset(p);
        if (state == State.WAITING || state == State.STARTING) {
            alive.add(p.getUniqueId());
            p.setGameMode(GameMode.ADVENTURE);
            p.teleport(arena.waiting().at(world));
            p.getInventory().setItem(0, Items.named(Material.BOOK, plugin.msg("item.stats"), "stats"));
            p.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.leave"), "leave"));
            broadcast(plugin.msg("game.joined", Messages.arg("name", p.getName()), Messages.arg("count", players()), Messages.arg("max", arena.maxPlayers())));
            if (state == State.STARTING) p.showBossBar(bar);
            needMore();
        } else {
            p.setGameMode(GameMode.SPECTATOR);
            p.teleport(arena.start().at(world));
            p.sendMessage(plugin.msg("game.spectating"));
        }
        Sounds.queueJoin(p);
        return true;
    }

    private void needMore() {
        int need = plugin.content().settings.minPlayers() - players();
        if (state == State.WAITING && need > 0) broadcast(plugin.msg("game.need-more", Messages.arg("n", need)));
    }

    void leave(Player p) {
        UUID u = p.getUniqueId();
        if (!everyone.remove(u)) return;
        plugin.games().untrack(u);
        p.hideBossBar(bar);
        air.remove(u);
        boolean wasAlive = alive.remove(u);
        broadcast(plugin.msg("game.left", Messages.arg("name", p.getName()), Messages.arg("count", players()), Messages.arg("max", arena.maxPlayers())));
        if (everyone.isEmpty()) {
            close();
            return;
        }
        if (state == State.PLAYING && wasAlive) {
            out.add(u);
            broadcast(plugin.msg("game.eliminated", Messages.arg("name", p.getName()), Messages.arg("left", alive.size())));
            if (alive.size() <= 1) end(alive.isEmpty() ? null : alive.iterator().next());
        } else if (state == State.PREGAME && wasAlive) {
            if (alive.size() <= 1) end(alive.isEmpty() ? null : alive.iterator().next());
        }
    }

    private static void reset(Player p) {
        p.getInventory().clear();
        p.getEquipment().clear();
        p.clearActivePotionEffects();
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(20.0);
        p.setHealth(20.0);
        p.setFoodLevel(20);
        p.setSaturation(20f);
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setAllowFlight(false);
        p.setFlying(false);
    }

    // ---- the clock ----------------------------------------------------------------------------------

    private void tick() {
        Content.Settings s = plugin.content().settings;
        switch (state) {
            case WAITING -> {
                if (players() >= s.minPlayers()) {
                    state = State.STARTING;
                    timer = s.lobbyCountdown();
                    for (Player p : online()) p.showBossBar(bar);
                }
            }
            case STARTING -> {
                if (players() < s.minPlayers()) {
                    state = State.WAITING;
                    broadcast(plugin.msg("game.countdown-canceled"));
                    for (Player p : online()) p.hideBossBar(bar);
                    return;
                }
                timer--;
                if (timer <= 0) {
                    pregame();
                    return;
                }
                bar.name(plugin.msg("bar.starting", Messages.arg("seconds", timer))).progress(Math.max(0f, Math.min(1f, timer / (float) s.lobbyCountdown())));
                if (timer <= 5) broadcast(plugin.msg("game.starting", Messages.arg("seconds", timer)));
            }
            case PREGAME -> {
                if (alive.size() <= 1) {
                    end(alive.isEmpty() ? null : alive.iterator().next());
                    return;
                }
                timer--;
                if (timer <= 0) {
                    play();
                    return;
                }
                if (timer <= 5) {
                    broadcast(plugin.msg("game.plates-in", Messages.arg("seconds", timer)));
                    for (Player p : online()) {
                        p.showTitle(Title.title(plugin.msg("title.plates", Messages.arg("seconds", timer)), Component.empty(),
                            Title.Times.times(Duration.ZERO, Duration.ofMillis(1100), Duration.ZERO)));
                        p.playSound(p.getLocation(), s.countdownSound().sound(), 1f, s.countdownSound().pitch());
                    }
                }
            }
            case PLAYING -> {
                seconds++;
                checkAir();
            }
            case ENDING -> { }
        }
    }

    private void pregame() {
        state = State.PREGAME;
        timer = plugin.content().settings.plateCountdown();
        for (Player p : online()) {
            p.hideBossBar(bar);
            p.getInventory().clear();
            p.setGameMode(GameMode.ADVENTURE);
            p.teleport(arena.start().at(world));
        }
        broadcast(plugin.msg("game.spread-out", Messages.arg("seconds", timer)));
    }

    private void play() {
        state = State.PLAYING;
        started = Instant.now();
        runners.addAll(alive);
        Content.Sound start = plugin.content().settings.startSound();
        for (Player p : online()) {
            org.bukkit.inventory.ItemStack jump = Items.named(Material.FEATHER, plugin.msg("item.double-jump"), "double-jump");
            jump.setAmount(3);
            p.getInventory().setItem(0, jump);
            p.playSound(p.getLocation(), start.sound(), 1f, start.pitch());
            p.showTitle(Title.title(plugin.msg("title.go"), plugin.msg("title.go-sub")));
        }
        // ajTNTRun: a second later the plate under anyone still standing on the start point falls too.
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            for (Player p : online()) if (isAlive(p)) walk(p.getLocation());
        }, 20L);
    }

    void doubleJump(Player p) {
        if (state != State.PLAYING || !isAlive(p)) return;
        org.bukkit.inventory.ItemStack hand = p.getInventory().getItemInMainHand();
        if (hand.getType() != Material.FEATHER || hand.getAmount() <= 0) return;
        hand.setAmount(hand.getAmount() - 1);
        air.put(p.getUniqueId(), 0);
        MeteusCore.get().anticheat().exemptForTicks(p, 50);
        p.setVelocity(p.getLocation().getDirection().multiply(0.55).setY(0.85));
        p.playSound(p.getLocation(), org.bukkit.Sound.ENTITY_ENDER_DRAGON_FLAP, 1f, 1.2f);
    }

    /** The plate at {@code at} (with sand or gravel and TNT under it) falls after the fall delay. */
    void walk(Location at) {
        if (state != State.PLAYING) return;
        Block plate = at.getBlock();
        long key = plate.getBlockKey();
        if (falling.contains(key)) return;
        Block sand = plate.getRelative(0, -1, 0);
        Block tnt = plate.getRelative(0, -2, 0);
        if (sand.getType().isAir() || tnt.getType() != Material.TNT) return;
        if (!falling.add(key)) return;
        decay.put(key, new Plate(Bukkit.getCurrentTick() + plugin.content().settings.blockFallDelay(),
            plate, sand, tnt, key, sand.getBlockKey(), tnt.getBlockKey(), sand.getBlockData(),
            sand.getLocation().add(0.5, 0, 0.5)));
    }

    /**
     * Removes every plate that is due this tick. The three blocks of each plate go at once in one
     * engine call (same states, same packets, no neighbour chains - they were already written with
     * physics off), so a field collapsing under several runners is one section update per section
     * instead of a task and three block writes per plate.
     */
    private void drainDecay() {
        if (decay.isEmpty()) return;
        if (state != State.PLAYING && state != State.ENDING) {
            // The match was closed before these fell: the plates stay as they are (same as before,
            // when every pending task simply found a game that was no longer running).
            decay.clear();
            return;
        }
        long now = Bukkit.getCurrentTick();
        duePlates.clear();
        var entries = decay.long2ObjectEntrySet().iterator();
        while (entries.hasNext()) {
            var entry = entries.next();
            Plate plate = entry.getValue();
            if (plate.dueTick() > now) continue;
            entries.remove();
            duePlates.add(plate);
        }
        if (duePlates.isEmpty()) return;
        boolean engine = MeteusEngineBukkit.supported();
        long[] positions = engine ? new long[duePlates.size() * 3] : null;
        for (int i = 0; i < duePlates.size(); i++) {
            Plate plate = duePlates.get(i);
            if (engine) {
                positions[i * 3] = plate.plateKey();
                positions[i * 3 + 1] = plate.sandKey();
                positions[i * 3 + 2] = plate.tntKey();
            }
            FallingBlock fb = world.spawn(plate.drop(), FallingBlock.class, f -> {
                f.setBlockData(plate.data());
                f.setDropItem(false);
                f.setCancelDrop(true);
                f.setHurtEntities(false);
            });
            Bukkit.getScheduler().runTaskLater(plugin, fb::remove, 10L);
        }
        if (engine) {
            MeteusEngineBukkit.setBlocksFast(world, positions, Material.AIR.createBlockData(), true);
        } else {
            for (Plate plate : duePlates) {
                plate.plate().setType(Material.AIR, false);
                plate.sand().setType(Material.AIR, false);
                plate.tnt().setType(Material.AIR, false);
            }
        }
    }

    /** ajTNTRun: over air (two blocks) a second at a time — warned at half the limit, out at the limit. */
    private void checkAir() {
        int limit = plugin.content().settings.airEliminateTime();
        if (limit < 0) return;
        for (Player p : online()) {
            p.setSaturation(20f);
            if (!isAlive(p)) continue;
            Block feet = p.getLocation().getBlock();
            boolean overAir = feet.getRelative(0, -1, 0).getType().isAir() && feet.getRelative(0, -2, 0).getType().isAir();
            int n = air.getOrDefault(p.getUniqueId(), -1);
            if (overAir) {
                n = n < 0 ? 0 : n + 1;
                if (n == limit / 2) p.sendMessage(plugin.msg("game.air-warn"));
                else if (n >= limit) {
                    p.sendMessage(plugin.msg("game.air-out"));
                    eliminate(p, true);
                    continue;
                }
            } else if (n >= 0) {
                n = Math.max(0, n - 2);
            }
            air.put(p.getUniqueId(), n);
        }
    }

    /** Out: a spectator above the start point; the last runner wins. */
    void eliminate(Player p, boolean watch) {
        UUID u = p.getUniqueId();
        if (state != State.PLAYING || !alive.remove(u)) return;
        out.add(u);
        broadcast(plugin.msg("game.eliminated", Messages.arg("name", p.getName()), Messages.arg("left", alive.size())));
        MeteusCore.get().cosmetics().death(p);
        if (watch) {
            p.setGameMode(GameMode.SPECTATOR);
            p.teleport(arena.start().at(world));
            p.setVelocity(new Vector(0, 0.5, 0));
        }
        if (alive.size() <= 1) end(alive.isEmpty() ? null : alive.iterator().next());
    }

    private void end(UUID winner) {
        state = State.ENDING;
        this.winner = winner;
        Player w = winner == null ? null : Bukkit.getPlayer(winner);
        broadcast(plugin.msg("game.winner", Messages.arg("name", w == null ? plugin.msg("game.nobody") : Component.text(w.getName()))));
        for (Player p : online()) {
            if (p.equals(w)) {
                Effects.victory(p, arena.name());
                MeteusCore.get().cosmetics().celebrate(p);
            } else Effects.defeat(p, arena.name());
            p.setGameMode(GameMode.ADVENTURE);
            p.setAllowFlight(true);
            p.setFlying(true);
        }
        // ajTNTRun: fireworks at random points of the arena for the end time, then everyone to the lobby.
        int end = plugin.content().settings.endDuration();
        BukkitTask fireworks = Bukkit.getScheduler().runTaskTimer(plugin, this::firework, 0L, 10L);
        Bukkit.getScheduler().runTaskLater(plugin, fireworks::cancel, Math.max(0, end - 2) * 20L);
        Bukkit.getScheduler().runTaskLater(plugin, this::close, end * 20L);
        record();
    }

    private void firework() {
        ThreadLocalRandom r = ThreadLocalRandom.current();
        Location at = new Location(world, r.nextInt(arena.minX(), arena.maxX() + 1), r.nextInt(arena.minY(), arena.maxY() + 1),
            r.nextInt(arena.minZ(), arena.maxZ() + 1));
        if (!at.getBlock().getType().isAir()) return;
        FireworkEffect.Type[] types = {FireworkEffect.Type.BALL, FireworkEffect.Type.BALL_LARGE, FireworkEffect.Type.STAR, FireworkEffect.Type.BURST};
        world.spawn(at, Firework.class, fw -> {
            var meta = fw.getFireworkMeta();
            meta.addEffect(FireworkEffect.builder().with(types[r.nextInt(types.length)]).withColor(Color.fromRGB(r.nextInt(0xFFFFFF)))
                .withFade(Color.fromRGB(r.nextInt(0xFFFFFF))).flicker(r.nextBoolean()).trail(r.nextBoolean()).build());
            meta.setPower(r.nextInt(2) + 1);
            fw.setFireworkMeta(meta);
        });
    }

    /** One record: the winner first, then in reverse order of elimination; a rating by place. */
    private void record() {
        List<UUID> order = new ArrayList<>();
        if (winner != null) order.add(winner);
        for (int i = out.size() - 1; i >= 0; i--) if (!order.contains(out.get(i))) order.add(out.get(i));
        for (UUID u : runners) if (!order.contains(u)) order.add(u);
        if (order.size() < 2) return;
        String mode = "tntrun";
        StatsRepository stats = MeteusCore.get().stats();
        Map<UUID, CompletableFuture<Map<String, StatsRepository.Rating>>> loads = new HashMap<>();
        for (UUID u : order) loads.put(u, stats.ratings(u, mode).exceptionally(e -> Map.of()));
        CompletableFuture.allOf(loads.values().toArray(CompletableFuture[]::new)).thenAccept(v -> {
            int[] ratings = new int[order.size()];
            int[] places = new int[order.size()];
            for (int i = 0; i < order.size(); i++) {
                ratings[i] = loads.get(order.get(i)).join().getOrDefault(mode, StatsRepository.Rating.fresh(mode)).elo();
                places[i] = i + 1;
            }
            int[] changes = Elo.placementChanges(ratings, places);
            List<StatsRepository.Participant> participants = new ArrayList<>();
            for (int i = 0; i < order.size(); i++) {
                UUID u = order.get(i);
                boolean won = u.equals(winner);
                participants.add(new StatsRepository.Participant(u, "solo", i + 1, mode, ratings[i], Elo.apply(ratings[i], changes[i]), won,
                    List.of(new StatsRepository.Counter("tntrun", "games", StatsRepository.Op.ADD, 1),
                        new StatsRepository.Counter("tntrun", won ? "wins" : "losses", StatsRepository.Op.ADD, 1)), 0));
            }
            MeteusCore.get().matches().record(new StatsRepository.Match(id, "tntrun", arena.id(), Meteus.instance(), started == null ? Instant.now() : started,
                Instant.now(), "{\"arena\":\"" + arena.id() + "\",\"seconds\":" + seconds + "}", participants));
        }).exceptionally(error -> {
            plugin.getLogger().warning("TNT Run match " + id + " not recorded: " + error);
            return null;
        });
    }

    void close() {
        if (!closed.compareAndSet(false, true)) return;
        if (task != null) task.cancel();
        if (decayTask != null) decayTask.cancel();
        decay.clear();
        plugin.games().closed(this);
        for (UUID u : new ArrayList<>(everyone)) {
            Player p = Bukkit.getPlayer(u);
            plugin.games().untrack(u);
            if (p == null) continue;
            p.hideBossBar(bar);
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
}
