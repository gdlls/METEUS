package kr.meteus.core.parkour;

import com.google.gson.Gson;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ThreadLocalRandom;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.stats.Leaderboards;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Particle;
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
import org.bukkit.event.player.PlayerToggleFlightEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.potion.PotionEffectType;

/**
 * The infinite parkour (ajParkour 2.12.10): in an area of a lobby, one block appears after another;
 * each jump onto the next block scores one. The gap grows with the score (balanced difficulty), the
 * next block is picked like ajParkour does (in front of the player, away from the walls and from other
 * players' jumps, with air around it). Falling below the current block, flying or standing still for
 * the AFK time ends the run; the best score (overall and per area) is kept with a leaderboard.
 */
public final class Endless implements Listener {
    record Area(String id, String name, String world, String difficulty, int max, int[] from, int[] to, Map<String, Double> fall) {
        int minX() { return Math.min(from[0], to[0]); }
        int maxX() { return Math.max(from[0], to[0]); }
        int minY() { return Math.min(from[1], to[1]); }
        int maxY() { return Math.max(from[1], to[1]); }
        int minZ() { return Math.min(from[2], to[2]); }
        int maxZ() { return Math.max(from[2], to[2]); }

        boolean contains(int x, int y, int z) {
            return x >= minX() && x <= maxX() && y >= minY() && y <= maxY() && z >= minZ() && z <= maxZ();
        }

        double wallDistance(int x, int y, int z) {
            return Math.min(Math.min(Math.min(x - minX(), maxX() - x), Math.min(y - minY(), maxY() - y)), Math.min(z - minZ(), maxZ() - z));
        }
    }

    record PaletteEntry(String id, List<String> blocks) {}

    private record Json(List<Area> areas, Map<String, Integer> balancedStart, Map<String, int[]> jumps, List<PaletteEntry> palette,
                        int rewardEvery, int kickTime, int jumpsAhead, String jumpSound, String particle, int particleCount) {}

    private static final class Run {
        final Area area;
        final World world;
        final List<Block> jumps = new ArrayList<>();
        final List<Integer> ys = new ArrayList<>();
        final ItemStack[] inventory;
        int score;
        int best;
        String palette;
        long lastMove = System.currentTimeMillis();
        boolean teleporting;

        Run(Area area, World world, ItemStack[] inventory) {
            this.area = area;
            this.world = world;
            this.inventory = inventory;
        }
    }

    private final MeteusCore core;
    private final Json content;
    private final Map<UUID, Run> runs = new ConcurrentHashMap<>();
    private final Map<UUID, String> chosenPalette = new ConcurrentHashMap<>();
    private final NamespacedKey itemKey;
    private volatile int serverBest;

    Endless(MeteusCore core) throws java.io.IOException {
        this.core = core;
        this.itemKey = new NamespacedKey(core, "endless_item");
        Path file = Path.of(System.getProperty("meteus.content", "content"), "parkour-endless.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            content = new Gson().fromJson(reader, Json.class);
        }
        core.leaderboards().register(new Leaderboards.Board("parkour:endless", "parkour", "무한 파쿠르 최고 점수", "parkour", "endless", "점"));
        Bukkit.getScheduler().runTaskTimer(core, this::afkCheck, 20L, 20L);
        refreshServerBest();
    }

    boolean active(Player p) {
        return runs.containsKey(p.getUniqueId());
    }

    List<Area> areas() {
        return content.areas();
    }

    private void refreshServerBest() {
        core.stats().topCounters("parkour", "endless", 1).thenAccept(top -> serverBest = top.isEmpty() ? 0 : (int) top.getFirst().value());
    }

    /** Starts a run in the area (by id, or the area of the player's world when null). */
    public void start(Player p, String areaId) {
        if (runs.containsKey(p.getUniqueId())) return;
        Area area = content.areas().stream().filter(a -> areaId == null ? a.world().equals(p.getWorld().getName()) : a.id().equals(areaId))
            .findFirst().orElse(null);
        World world = area == null ? null : Bukkit.getWorld(area.world());
        if (area == null || world == null) {
            p.sendMessage(core.text().get("endless.no-area"));
            return;
        }
        long inArea = runs.values().stream().filter(r -> r.area == area).count();
        if (inArea >= area.max()) {
            p.sendMessage(core.text().get("endless.full"));
            return;
        }
        Run run = new Run(area, world, p.getInventory().getContents());
        run.palette = chosenPalette.get(p.getUniqueId());
        runs.put(p.getUniqueId(), run);
        p.getInventory().clear();
        ItemStack selector = new ItemStack(Material.CHEST);
        selector.editMeta(m -> {
            m.itemName(core.text().get("endless.item.blocks"));
            m.getPersistentDataContainer().set(itemKey, PersistentDataType.STRING, "blocks");
        });
        p.getInventory().setItem(4, selector);
        ItemStack quit = new ItemStack(Material.RED_BED);
        quit.editMeta(m -> {
            m.itemName(core.text().get("endless.item.quit"));
            m.getPersistentDataContainer().set(itemKey, PersistentDataType.STRING, "quit");
        });
        p.getInventory().setItem(8, quit);
        // ajParkour: a first block at a random place in the area, the next ones from it.
        Block first = null;
        for (int tries = 0; tries < 30 && first == null; tries++) {
            ThreadLocalRandom r = ThreadLocalRandom.current();
            Block b = world.getBlockAt(r.nextInt(area.minX() + 2, area.maxX() - 1), r.nextInt(area.minY() + 1, Math.max(area.minY() + 2, area.maxY() - 3)),
                r.nextInt(area.minZ() + 2, area.maxZ() - 1));
            if (clear(b)) first = b;
        }
        if (first == null) {
            runs.remove(p.getUniqueId());
            restore(p, run);
            p.sendMessage(core.text().get("endless.no-room"));
            return;
        }
        place(run, p, first);
        for (int i = 0; i <= content.jumpsAhead(); i++) place(run, p, next(run, p));
        run.teleporting = true;
        p.teleport(new Location(world, first.getX() + 0.5, first.getY() + 1.1, first.getZ() + 0.5, p.getLocation().getYaw(), 0f));
        Bukkit.getScheduler().runTaskLater(core, () -> run.teleporting = false, 5L);
        for (PotionEffectType t : new PotionEffectType[] {PotionEffectType.SPEED, PotionEffectType.JUMP_BOOST, PotionEffectType.LEVITATION,
            PotionEffectType.SLOW_FALLING}) p.removePotionEffect(t);
        core.stats().counters(p.getUniqueId(), "parkour").thenAccept(c -> Bukkit.getScheduler().runTask(core, () -> {
            run.best = (int) (long) c.getOrDefault("endless", 0L);
            p.sendMessage(run.best > 0 ? core.text().get("endless.start.score", Messages.arg("score", run.best)) : core.text().get("endless.start.first"));
        }));
    }

    private static boolean clear(Block b) {
        for (int dy = -2; dy <= 3; dy++) if (!b.getRelative(0, dy, 0).getType().isAir()) return false;
        return true;
    }

    private void place(Run run, Player p, Block b) {
        Material m = material(run, p);
        b.setType(m, false);
        run.jumps.add(b);
        run.ys.add(b.getY());
    }

    private Material material(Run run, Player p) {
        PaletteEntry entry = null;
        if (run.palette != null) entry = content.palette().stream().filter(e -> e.id().equals(run.palette)).findFirst().orElse(null);
        if (entry == null) entry = content.palette().get(ThreadLocalRandom.current().nextInt(content.palette().size()));
        Material m = Material.matchMaterial(entry.blocks().get(ThreadLocalRandom.current().nextInt(entry.blocks().size())));
        return m == null ? Material.STONE : m;
    }

    /** ajParkour's PkJump: candidates at the difficulty's distance on both axes, the best score (ties at random). */
    private Block next(Run run, Player p) {
        Block from = run.jumps.getLast();
        String difficulty = run.area.difficulty().toLowerCase();
        if (difficulty.equals("balanced")) {
            difficulty = "easy";
            for (String d : List.of("medium", "hard", "expert")) if (run.score >= content.balancedStart().get(d)) difficulty = d;
        }
        int[] range = content.jumps().get(difficulty);
        int r = ThreadLocalRandom.current().nextInt(range[0], range[1] + 1);
        int maxY = r > 4 ? 0 : 1;
        r = Math.min(r, 5);
        int n = run.ys.size();
        if (n >= 2 && run.ys.get(n - 1) - run.ys.get(n - 2) > 0) maxY = 0;
        int x = from.getX(), y = from.getY(), z = from.getZ();
        int[][] offsets = {{r, 0, 0}, {-r, 0, 0}, {r, maxY, 0}, {-r, maxY, 0}, {r, -maxY, 0}, {-r, -maxY, 0}, {0, maxY, r}, {0, -maxY, r}, {0, maxY, -r},
            {0, -maxY, -r}, {0, 0, r}, {0, 0, -r}};
        List<Block> best = new ArrayList<>();
        double bestScore = Double.NEGATIVE_INFINITY;
        float yaw = p.getLocation().getYaw();
        for (int[] o : offsets) {
            Block c = run.world.getBlockAt(x + o[0], y + o[1], z + o[2]);
            double s = score(run, p, from, c, yaw);
            if (s > bestScore + 1e-4) {
                bestScore = s;
                best.clear();
                best.add(c);
            } else if (Math.abs(s - bestScore) < 1e-4) best.add(c);
        }
        return best.get(ThreadLocalRandom.current().nextInt(best.size()));
    }

    private double score(Run run, Player p, Block from, Block c, float yaw) {
        int score = 10;
        if (!clear(c)) return score - 50;
        // Prefer the direction the player faces (ajParkour gives a random bonus to "ahead").
        int dx = c.getX() - from.getX(), dz = c.getZ() - from.getZ();
        double facing = Math.toDegrees(Math.atan2(-dx, dz));
        double diff = Math.abs(((facing - yaw) % 360 + 540) % 360 - 180);
        if (diff < 45) score += ThreadLocalRandom.current().nextInt(-10, 2);
        else if (diff < 100) score -= 3;
        else score -= 7;
        // Away from other players' jumps in the area.
        double nearest = Double.MAX_VALUE;
        for (var e : runs.entrySet()) {
            if (e.getKey().equals(p.getUniqueId()) || e.getValue().area != run.area) continue;
            for (Block j : e.getValue().jumps) nearest = Math.min(nearest, j.getLocation().distance(c.getLocation()));
        }
        if (nearest != Double.MAX_VALUE) score -= Math.max(0, 7 - Math.round(nearest));
        // Away from the walls; outside the area is out.
        if (!run.area.contains(c.getX(), c.getY(), c.getZ())) return -20;
        double d = run.area.wallDistance(c.getX(), c.getY(), c.getZ());
        if (d < 7) score -= (int) (7 - Math.round(d));
        return score;
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        Player p = event.getPlayer();
        Run run = runs.get(p.getUniqueId());
        if (run == null) return;
        if (event.getFrom().getX() != event.getTo().getX() || event.getFrom().getZ() != event.getTo().getZ()) run.lastMove = System.currentTimeMillis();
        if (run.teleporting || run.jumps.size() < 2) return;
        Location at = event.getTo();
        Block goal = run.jumps.get(1);
        if (Math.abs(at.getX() - (goal.getX() + 0.5)) < 0.8 && Math.abs(at.getZ() - (goal.getZ() + 0.5)) < 0.8 && at.getY() >= goal.getY() + 0.9
            && at.getY() < goal.getY() + 1.6) {
            jumped(p, run);
            return;
        }
        int lowest = run.jumps.getFirst().getY();
        int highest = run.jumps.stream().mapToInt(Block::getY).max().orElse(lowest);
        if (at.getBlockY() < lowest - 1 || at.getBlockY() > highest + 3) end(p, null);
    }

    private void jumped(Player p, Run run) {
        run.score++;
        run.jumps.removeFirst().setType(Material.AIR, false);
        run.ys.removeFirst();
        Block next = next(run, p);
        place(run, p, next);
        p.sendActionBar(core.text().get("endless.actionbar", Messages.arg("score", run.score), Messages.arg("best", Math.max(run.best, run.score))));
        if (run.score == run.best && run.best > 0) p.sendMessage(core.text().get("endless.beat-own-ingame", Messages.arg("score", run.best)));
        if (!content.particle().equalsIgnoreCase("none")) {
            try {
                p.spawnParticle(Particle.valueOf(content.particle()), next.getX() + 0.5, next.getY() + 0.5, next.getZ() + 0.5, content.particleCount(),
                    0.005, 0.001, 0.005);
            } catch (IllegalArgumentException ignored) {
                // an unknown particle name in content: no particle
            }
        }
        p.playSound(next.getLocation(), content.jumpSound(), 1f, 1f);
        if (run.score == 1 && run.best == 0) p.sendMessage(core.text().get("endless.first-jump"));
        if (content.rewardEvery() > 0 && run.score % content.rewardEvery() == 0) p.sendMessage(core.text().get("endless.every", Messages.arg("score", run.score)));
        if (run.score == serverBest + 1 && serverBest > 0) p.sendMessage(core.text().get("endless.server-record"));
    }

    private void afkCheck() {
        long now = System.currentTimeMillis();
        for (var e : runs.entrySet()) {
            Player p = Bukkit.getPlayer(e.getKey());
            if (p != null && content.kickTime() > 0 && now - e.getValue().lastMove > content.kickTime() * 1000L) end(p, "endless.afk");
        }
    }

    /** The run ends: blocks gone, score saved (best only), back to the fall point with the inventory. */
    public void end(Player p, String reasonKey) {
        end(p, reasonKey, true);
    }

    public void end(Player p, String reasonKey, boolean teleportToFall) {
        Run run = runs.remove(p.getUniqueId());
        if (run == null) return;
        for (Block b : run.jumps) b.setType(Material.AIR, false);
        if (reasonKey != null) p.sendMessage(core.text().get(reasonKey));
        p.sendMessage(core.text().get("endless.fell", Messages.arg("score", run.score)));
        if (run.score > run.best) {
            if (run.best > 0) p.sendMessage(core.text().get("endless.beat-own", Messages.arg("score", run.best)));
            Sounds.success(p);
        }
        if (run.score > 0) {
            core.stats().apply(p.getUniqueId(), List.of(new StatsRepository.Counter("parkour", "endless", StatsRepository.Op.MAX, run.score),
                new StatsRepository.Counter("parkour", "endless:" + run.area.id(), StatsRepository.Op.MAX, run.score),
                new StatsRepository.Counter("parkour", "endless_games", StatsRepository.Op.ADD, 1))).thenRun(this::refreshServerBest);
        }
        p.setFallDistance(0);
        if (teleportToFall && p.isOnline() && !p.isDead()) {
            Map<String, Double> f = run.area.fall();
            p.teleport(new Location(run.world, f.get("x") + 0.5, f.get("y"), f.get("z") + 0.5, f.get("yaw").floatValue(), f.get("pitch").floatValue()));
        }
        restore(p, run);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onWorldChange(org.bukkit.event.player.PlayerChangedWorldEvent event) {
        if (runs.containsKey(event.getPlayer().getUniqueId())) {
            end(event.getPlayer(), null, false);
        }
    }

    private static void restore(Player p, Run run) {
        p.getInventory().clear();
        p.getInventory().setContents(run.inventory);
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onItem(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL || event.getItem() == null) return;
        String id = event.getItem().getPersistentDataContainer().get(itemKey, PersistentDataType.STRING);
        if (id == null) return;
        event.setCancelled(true);
        Player p = event.getPlayer();
        if (id.equals("quit")) end(p, null);
        else if (id.equals("blocks")) blocks(p);
    }

    /** ajParkour's block selector: one block type for the run, or random. */
    private void blocks(Player p) {
        var dialog = core.menus().dialog(core.text().get("endless.blocks.title")).columns(2);
        dialog.button(core.text().get("endless.blocks.random"), null, 150, (pl, r) -> choose(pl, null));
        for (PaletteEntry e : content.palette()) {
            dialog.button(core.text().get("endless.blocks.entry", Messages.arg("block", core.text().get("endless.block." + e.id()))), null, 150,
                (pl, r) -> choose(pl, e.id()));
        }
        dialog.exit(core.text().get("endless.blocks.close")).open(p);
    }

    private void choose(Player p, String palette) {
        if (palette == null) chosenPalette.remove(p.getUniqueId());
        else chosenPalette.put(p.getUniqueId(), palette);
        Run run = runs.get(p.getUniqueId());
        if (run != null) run.palette = palette;
        p.sendMessage(core.text().get("endless.blocks.chosen"));
    }

    @EventHandler
    public void onFly(PlayerToggleFlightEvent event) {
        if (event.isFlying() && runs.containsKey(event.getPlayer().getUniqueId())) end(event.getPlayer(), null);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        end(event.getPlayer(), null);
        chosenPalette.remove(event.getPlayer().getUniqueId());
    }

    public void endAll() {
        for (UUID u : new ArrayList<>(runs.keySet())) {
            Player p = Bukkit.getPlayer(u);
            if (p != null) end(p, null);
        }
    }
}
