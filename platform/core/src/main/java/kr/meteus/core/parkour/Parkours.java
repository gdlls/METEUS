package kr.meteus.core.parkour;

import com.google.gson.Gson;
import com.mojang.brigadier.Command;
import io.papermc.paper.command.brigadier.Commands;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Consumer;
import kr.meteus.common.data.ParkourRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.stats.Leaderboards;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerTeleportEvent;
import org.bukkit.event.player.PlayerToggleFlightEvent;
import org.bukkit.event.world.WorldLoadEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.potion.PotionEffect;

/**
 * Course parkour (HubParkour) in the game lobbies, content/parkour.json: step on the start plate,
 * pass the checkpoints in order, reach the end plate. Timer on the action bar, falling more than three
 * blocks below the last checkpoint (or into water/lava) puts the player back on it, flying or being
 * teleported fails the run. Items: last checkpoint, restart, quit (each needs a second click). Best
 * times are kept per course and shown on the leaderboards.
 */
public final class Parkours implements Listener {
    record Point(int x, int y, int z, float yaw, float pitch) {
        Location at(World world) {
            return new Location(world, x + 0.5, y, z + 0.5, yaw, pitch);
        }

        boolean is(Block b) {
            return b.getX() == x && b.getY() == y && b.getZ() == z;
        }
    }

    record Course(String id, String name, String world, Point start, Point end, Point restart, List<Point> checkpoints) {}

    private record Json(List<Course> courses) {}

    private static final class Run {
        final Course course;
        long started = System.nanoTime();
        int checkpoint; // reached so far (0 = none)

        Run(Course course) {
            this.course = course;
        }

        long millis() {
            return (System.nanoTime() - started) / 1_000_000;
        }
    }

    private static final double FALL = 3.0;
    private static final long CONFIRM_MS = 3_000;
    private static final int SLOT_CHECKPOINT = 4, SLOT_RESET = 5, SLOT_QUIT = 6;

    private final MeteusCore core;
    private final ParkourRepository repository;
    private final List<Course> courses;
    private final NamespacedKey itemKey;
    private final Map<UUID, Run> runs = new ConcurrentHashMap<>();
    private final Map<UUID, Long> notice = new ConcurrentHashMap<>();
    private final Map<UUID, Map<String, Long>> confirm = new ConcurrentHashMap<>();
    private final Set<UUID> moving = ConcurrentHashMap.newKeySet();
    /** Left a run while standing on a start plate: that plate starts nothing until they step off. */
    private final Map<UUID, Block> steppedOff = new ConcurrentHashMap<>();
    private final List<Consumer<Player>> afterLeave = new java.util.concurrent.CopyOnWriteArrayList<>();

    public Parkours(MeteusCore core, ParkourRepository repository) throws java.io.IOException {
        this.core = core;
        this.repository = repository;
        this.itemKey = new NamespacedKey(core, "parkour_item");
        Path file = Path.of(System.getProperty("meteus.content", "content"), "parkour.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            courses = List.copyOf(new Gson().fromJson(reader, Json.class).courses());
        }
        for (Course c : courses) {
            core.leaderboards().register(new Leaderboards.Board("parkour:" + c.id(), "parkour", c.name() + " 기록", "parkour:" + c.id(), null, ""));
        }
        Bukkit.getScheduler().runTaskTimer(core, this::actionBars, 2L, 2L);
        endless = new Endless(core);
    }

    private final Endless endless;

    /** The infinite parkour (ajParkour). */
    public Endless endless() {
        return endless;
    }

    /** Starts the infinite parkour in an area (null = the area of the player's world). */
    public void startEndless(Player player, String area) {
        if (active(player)) {
            player.sendMessage(core.text().get("endless.busy"));
            return;
        }
        endless.start(player, area);
    }

    ParkourRepository repository() {
        return repository;
    }

    /** Called after a player leaves a run (the lobby gives its hotbar back). */
    public void afterLeave(Consumer<Player> afterLeave) {
        this.afterLeave.add(afterLeave);
    }

    public boolean active(Player player) {
        return runs.containsKey(player.getUniqueId()) || endless != null && endless.active(player);
    }

    // ---- world setup ----------------------------------------------------------------------------------

    @EventHandler
    public void onWorldLoad(WorldLoadEvent event) {
        decorate(event.getWorld());
    }

    /** Holograms over the plates of every course in this world. */
    public void decorate(World world) {
        var text = core.text();
        for (Course c : courses) {
            if (!c.world().equals(world.getName())) continue;
            var name = text.parse("<blue><bold><underlined><n>", Messages.arg("n", c.name()));
            core.holograms().spawn("parkour:" + c.id() + ":start", c.start().at(world).add(0, 2.2, 0), List.of(name, text.get("parkour.holo.start")));
            core.holograms().spawn("parkour:" + c.id() + ":end", c.end().at(world).add(0, 2.2, 0), List.of(name, text.get("parkour.holo.end")));
            for (int i = 0; i < c.checkpoints().size(); i++) {
                core.holograms().spawn("parkour:" + c.id() + ":cp" + (i + 1), c.checkpoints().get(i).at(world).add(0, 2.2, 0),
                    List.of(name, text.get("parkour.holo.checkpoint", Messages.arg("n", i + 1))));
            }
        }
    }

    // ---- plates --------------------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOW)
    public void onPlate(PlayerInteractEvent event) {
        if (event.getAction() != Action.PHYSICAL || event.getClickedBlock() == null) return;
        Player player = event.getPlayer();
        Block block = event.getClickedBlock();
        String world = block.getWorld().getName();
        for (Course c : courses) {
            if (!c.world().equals(world)) continue;
            if (c.start().is(block)) start(player, c);
            else if (c.end().is(block)) end(player, c);
            else for (int i = 0; i < c.checkpoints().size(); i++) if (c.checkpoints().get(i).is(block)) checkpoint(player, c, i + 1);
        }
    }

    private void start(Player player, Course course) {
        Block waiting = steppedOff.get(player.getUniqueId());
        if (waiting != null && course.start().is(waiting)) return;
        Run run = runs.get(player.getUniqueId());
        if (run != null && run.course != course) {
            once(player, "parkour.already");
            return;
        }
        if (run != null) {
            if (run.millis() < 1_000) return; // still standing on the plate
            run.started = System.nanoTime();
            run.checkpoint = 0;
            player.sendMessage(core.text().get("parkour.restarted"));
            Sounds.click(player);
            return;
        }
        if (player.getGameMode() != GameMode.ADVENTURE && player.getGameMode() != GameMode.SURVIVAL) return;
        runs.put(player.getUniqueId(), new Run(course));
        player.setFlying(false);
        player.setAllowFlight(false);
        player.getActivePotionEffects().stream().map(PotionEffect::getType).forEach(player::removePotionEffect);
        var inv = player.getInventory();
        for (int slot = 0; slot < 8; slot++) inv.setItem(slot, null);
        inv.setItem(SLOT_CHECKPOINT, item(Material.LIGHT_WEIGHTED_PRESSURE_PLATE, "checkpoint"));
        inv.setItem(SLOT_RESET, item(Material.OAK_DOOR, "reset"));
        inv.setItem(SLOT_QUIT, item(Material.RED_BED, "quit"));
        player.sendMessage(core.text().get("parkour.started", Messages.arg("name", course.name())));
        Sounds.success(player);
    }

    private void checkpoint(Player player, Course course, int number) {
        Run run = runs.get(player.getUniqueId());
        if (run == null || run.course != course) {
            once(player, "parkour.not-started");
            return;
        }
        if (number <= run.checkpoint) return;
        if (number != run.checkpoint + 1) {
            once(player, "parkour.skipped");
            return;
        }
        run.checkpoint = number;
        player.sendMessage(core.text().get("parkour.checkpoint", Messages.arg("n", number), Messages.arg("time", seconds(run.millis()))));
        Sounds.roundScore(player);
    }

    private void end(Player player, Course course) {
        Run run = runs.get(player.getUniqueId());
        if (run == null || run.course != course) {
            once(player, "parkour.not-started");
            return;
        }
        if (run.checkpoint < course.checkpoints().size()) {
            fail(player, "parkour.fail.checkpoints");
            return;
        }
        int millis = (int) Math.max(1, run.millis());
        leave(player);
        repository.submit(player.getUniqueId(), course.id(), millis).whenComplete((result, error) -> Bukkit.getScheduler().runTask(core, () -> {
            if (!player.isOnline()) return;
            String time = seconds(millis);
            if (error != null) {
                player.sendMessage(core.text().get("parkour.finished", Messages.arg("name", course.name()), Messages.arg("time", time)));
                player.sendMessage(core.text().get("common.storage-unavailable"));
            } else if (result.previous() == null) {
                player.sendMessage(core.text().get("parkour.first", Messages.arg("name", course.name()), Messages.arg("time", time)));
            } else if (result.improved()) {
                player.sendMessage(core.text().get("parkour.record", Messages.arg("name", course.name()), Messages.arg("time", time),
                    Messages.arg("old", seconds(result.previous()))));
            } else {
                player.sendMessage(core.text().get("parkour.finished-slower", Messages.arg("name", course.name()), Messages.arg("time", time),
                    Messages.arg("best", seconds(result.previous()))));
            }
            player.showTitle(net.kyori.adventure.title.Title.title(core.text().get("parkour.title"),
                core.text().get("parkour.subtitle", Messages.arg("time", time))));
            Sounds.win(player);
        }));
    }

    // ---- staying on the course ---------------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        if (!event.hasChangedBlock()) return;
        steppedOff.remove(event.getPlayer().getUniqueId());
        Run run = runs.get(event.getPlayer().getUniqueId());
        if (run == null) return;
        Location to = event.getTo();
        Point last = run.checkpoint == 0 ? run.course.start() : run.course.checkpoints().get(run.checkpoint - 1);
        Material feet = to.getBlock().getType();
        if (to.getY() < last.y() - FALL || feet == Material.WATER || feet == Material.LAVA) {
            back(event.getPlayer(), run);
            move(event.getPlayer(), lastPoint(run, to.getWorld()));
        }
    }

    private Location lastPoint(Run run, World world) {
        return run.checkpoint == 0 ? run.course.restart().at(world) : run.course.checkpoints().get(run.checkpoint - 1).at(world);
    }

    private void back(Player player, Run run) {
        player.setFallDistance(0);
        player.sendMessage(core.text().get(run.checkpoint == 0 ? "parkour.back-start" : "parkour.back-checkpoint"));
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onTeleport(PlayerTeleportEvent event) {
        Player player = event.getPlayer();
        if (!runs.containsKey(player.getUniqueId()) || moving.contains(player.getUniqueId())) return;
        if (event.getFrom().getWorld() == event.getTo().getWorld() && event.getFrom().distanceSquared(event.getTo()) < 1) return;
        fail(player, "parkour.fail.teleport");
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onFly(PlayerToggleFlightEvent event) {
        if (!event.isFlying() || !runs.containsKey(event.getPlayer().getUniqueId())) return;
        event.setCancelled(true);
        fail(event.getPlayer(), "parkour.fail.fly");
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        UUID uuid = event.getPlayer().getUniqueId();
        runs.remove(uuid);
        steppedOff.remove(uuid);
        notice.remove(uuid);
        confirm.remove(uuid);
    }

    private void actionBars() {
        for (Map.Entry<UUID, Run> e : runs.entrySet()) {
            Player p = Bukkit.getPlayer(e.getKey());
            if (p == null) continue;
            Run run = e.getValue();
            p.sendActionBar(core.text().get("parkour.actionbar", Messages.arg("time", seconds(run.millis())), Messages.arg("name", run.course.name()),
                Messages.arg("n", run.checkpoint), Messages.arg("count", run.course.checkpoints().size())));
        }
    }

    // ---- items and commands ------------------------------------------------------------------------

    private ItemStack item(Material material, String id) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(m -> {
            m.itemName(core.text().get("parkour.item." + id));
            m.lore(List.of(core.text().get("parkour.item.lore")));
            m.getPersistentDataContainer().set(itemKey, PersistentDataType.STRING, id);
        });
        return stack;
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onItem(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL || event.getItem() == null) return;
        String id = event.getItem().getPersistentDataContainer().get(itemKey, PersistentDataType.STRING);
        if (id == null) return;
        event.setCancelled(true);
        if (event.getAction() != Action.RIGHT_CLICK_AIR && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        Player player = event.getPlayer();
        long now = System.currentTimeMillis();
        Long first = confirm.computeIfAbsent(player.getUniqueId(), k -> new ConcurrentHashMap<>()).get(id);
        if (first == null || now - first > CONFIRM_MS) {
            confirm.get(player.getUniqueId()).put(id, now);
            player.sendMessage(core.text().get("parkour.confirm"));
            return;
        }
        confirm.get(player.getUniqueId()).remove(id);
        switch (id) {
            case "checkpoint" -> toCheckpoint(player);
            case "reset" -> reset(player);
            case "quit" -> quit(player);
            default -> { }
        }
    }

    public void register(Commands commands) {
        var isPlayer = (java.util.function.Predicate<io.papermc.paper.command.brigadier.CommandSourceStack>) s -> s.getExecutor() instanceof Player;
        commands.register(Commands.literal("parkour").requires(isPlayer)
            .executes(ctx -> { ((Player) ctx.getSource().getExecutor()).sendMessage(core.text().get("parkour.help")); return Command.SINGLE_SUCCESS; })
            .then(Commands.literal("checkpoint").executes(ctx -> { toCheckpoint((Player) ctx.getSource().getExecutor()); return Command.SINGLE_SUCCESS; }))
            .then(Commands.literal("reset").executes(ctx -> { reset((Player) ctx.getSource().getExecutor()); return Command.SINGLE_SUCCESS; }))
            .then(Commands.literal("leave").executes(ctx -> { quit((Player) ctx.getSource().getExecutor()); return Command.SINGLE_SUCCESS; }))
            .then(Commands.literal("endless")
                .executes(ctx -> { startEndless((Player) ctx.getSource().getExecutor(), null); return Command.SINGLE_SUCCESS; })
                .then(Commands.argument("area", com.mojang.brigadier.arguments.StringArgumentType.word())
                    .suggests((ctx, b) -> { endless.areas().forEach(a -> b.suggest(a.id())); return b.buildFuture(); })
                    .executes(ctx -> {
                        startEndless((Player) ctx.getSource().getExecutor(), com.mojang.brigadier.arguments.StringArgumentType.getString(ctx, "area"));
                        return Command.SINGLE_SUCCESS;
                    })))
            .then(Commands.literal("leaderboard").executes(ctx -> {
                core.leaderboards().open((Player) ctx.getSource().getExecutor(), core.leaderboards().boards("parkour"), 0, null);
                return Command.SINGLE_SUCCESS;
            }))
            .build(), "파쿠르", List.of("파쿠르"));
    }

    private void toCheckpoint(Player player) {
        Run run = runs.get(player.getUniqueId());
        if (run == null) {
            player.sendMessage(core.text().get("parkour.not-in"));
            return;
        }
        move(player, lastPoint(run, player.getWorld()));
        player.sendMessage(core.text().get("parkour.to-checkpoint"));
    }

    private void reset(Player player) {
        Run run = runs.get(player.getUniqueId());
        if (run == null) {
            player.sendMessage(core.text().get("parkour.not-in"));
            return;
        }
        move(player, run.course.restart().at(player.getWorld()));
        run.started = System.nanoTime();
        run.checkpoint = 0;
        player.sendMessage(core.text().get("parkour.reset"));
    }

    private void quit(Player player) {
        if (runs.get(player.getUniqueId()) == null) {
            player.sendMessage(core.text().get("parkour.not-in"));
            return;
        }
        leave(player);
        player.sendMessage(core.text().get("parkour.left"));
    }

    private void move(Player player, Location to) {
        moving.add(player.getUniqueId());
        try {
            player.setFallDistance(0);
            player.teleport(to);
        } finally {
            moving.remove(player.getUniqueId());
        }
    }

    private void fail(Player player, String key) {
        if (runs.get(player.getUniqueId()) == null) return;
        leave(player);
        player.sendMessage(core.text().get(key));
        Sounds.deny(player);
    }

    public void leave(Player player) {
        if (endless != null && endless.active(player)) {
            endless.end(player, null, false);
        }
        if (runs.remove(player.getUniqueId()) == null) return;
        steppedOff.put(player.getUniqueId(), player.getLocation().getBlock());
        var inv = player.getInventory();
        for (int slot : new int[] {SLOT_CHECKPOINT, SLOT_RESET, SLOT_QUIT}) inv.setItem(slot, null);
        player.sendActionBar(net.kyori.adventure.text.Component.empty());
        for (Consumer<Player> cb : afterLeave) cb.accept(player);
    }

    /** A message that would repeat every tick while standing on a plate: once per 3 seconds. */
    private void once(Player player, String key) {
        long now = System.currentTimeMillis();
        Long last = notice.get(player.getUniqueId());
        if (last != null && now - last < 3_000) return;
        notice.put(player.getUniqueId(), now);
        player.sendMessage(core.text().get(key));
    }

    static String seconds(long millis) {
        return String.format(Locale.ROOT, "%d.%03d", millis / 1000, millis % 1000);
    }
}
