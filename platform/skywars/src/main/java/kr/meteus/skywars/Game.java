package kr.meteus.skywars;

import java.time.Instant;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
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
import kr.meteus.core.cosmetic.Cosmetics;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.block.Block;
import org.bukkit.block.Chest;
import org.bukkit.block.DoubleChest;
import org.bukkit.entity.Player;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;
import org.bukkit.scheduler.BukkitTask;

/**
 * One SkyWars match on a fresh clone of a map (SkyWarsReloaded's flow): players wait in glass cages
 * and vote; when enough are there a countdown starts; at the start the votes apply, the voted kit is
 * given, chests are filled from the voted loot table, the cages open and damage stays off for the
 * PvP timer. A player dies once and then watches; the last team standing wins. Rewards: coins and
 * experience per kill and for the win (times the rank multiplier); the places give a rating.
 */
final class Game {
    enum State { WAITING, STARTING, PLAYING, ENDING }

    enum Vote {
        CHEST("chest", List.of("basic", "normal", "op")),
        HEALTH("health", List.of("5", "10", "15", "20")),
        TIME("time", List.of("dawn", "noon", "dusk", "midnight")),
        WEATHER("weather", List.of("sun", "rain", "storm", "snow")),
        MODIFIER("modifier", List.of("speed", "jump", "strength", "wind", "glow", "none")),
        KIT("kit", List.of());

        final String key;
        final List<String> options;

        Vote(String key, List<String> options) {
            this.key = key;
            this.options = options;
        }
    }

    final UUID id = UUID.randomUUID();
    final MeteusSkyWars plugin;
    final Content.MapDef map;
    final World world;
    final List<List<UUID>> teams = new ArrayList<>();
    final Set<UUID> alive = ConcurrentHashMap.newKeySet();
    final Set<UUID> spectators = ConcurrentHashMap.newKeySet();
    final Map<UUID, Map<Vote, String>> votes = new ConcurrentHashMap<>();
    final Map<UUID, Integer> kills = new ConcurrentHashMap<>();
    /** Teams in the order they were knocked out (indexes). */
    final List<Integer> eliminated = new ArrayList<>();
    final Map<Vote, String> result = new HashMap<>();
    final Set<UUID> everyone = ConcurrentHashMap.newKeySet();
    /** Each waiting player's cage (spawn point). */
    private final Map<UUID, Location> cages = new ConcurrentHashMap<>();
    private final java.util.concurrent.atomic.AtomicBoolean closed = new java.util.concurrent.atomic.AtomicBoolean();
    volatile State state = State.WAITING;
    volatile int timer;
    volatile boolean damageOff = true;
    volatile boolean regenOff;
    Instant started;
    private BukkitTask task;
    private final Map<String, Integer> eventStart = new HashMap<>();
    private final Set<String> eventsFired = new HashSet<>();

    Game(MeteusSkyWars plugin, Content.MapDef map, World world) {
        this.plugin = plugin;
        this.map = map;
        this.world = world;
        for (int i = 0; i < map.teams().size(); i++) teams.add(new ArrayList<>());
        timer = plugin.content().settings.waitTimer();
        map.events().forEach((name, e) -> {
            if (ThreadLocalRandom.current().nextInt(100) < e.chance()) eventStart.put(name, ThreadLocalRandom.current().nextInt(e.minStart(), e.maxStart() + 1));
        });
        eventStart.putIfAbsent("BreezeSupplyEvent", 270);
        world.setDifficulty(org.bukkit.Difficulty.NORMAL);
        task = Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 20L);
    }

    Location cageOf(UUID uuid) {
        return cages.get(uuid);
    }

    int players() {
        return (int) teams.stream().mapToLong(List::size).sum();
    }

    boolean full() {
        return players() >= map.slots();
    }

    int teamOf(UUID uuid) {
        for (int i = 0; i < teams.size(); i++) if (teams.get(i).contains(uuid)) return i;
        return -1;
    }

    Location spawn(int team, int member) {
        int[] p = map.teams().get(team).get(Math.min(member, map.teams().get(team).size() - 1));
        Location at = new Location(world, p[0] + 0.5, p[1], p[2] + 0.5);
        Location center = spectateLocation();
        at.setDirection(center.toVector().subtract(at.toVector()).setY(0));
        return at;
    }

    Location spectateLocation() {
        int[] s = map.spectate();
        return new Location(world, s[0] + 0.5, s[1], s[2] + 0.5);
    }

    // ---- joining and leaving ------------------------------------------------------------------------

    /**
     * Puts a player in the first team with room (SkyWarsReloaded fills the spawns in order); on team
     * maps a party member already in a team with room is joined instead. False when full or running.
     */
    boolean join(Player player) {
        if (state != State.WAITING && state != State.STARTING) return false;
        int best = -1;
        for (int i = 0; i < teams.size() && best == -1; i++) if (teams.get(i).size() < map.teamSize()) best = i;
        if (map.teamSize() > 1) {
            var party = MeteusCore.get().parties().of(player.getUniqueId()).orElse(null);
            if (party != null) {
                for (int i = 0; i < teams.size(); i++) {
                    if (teams.get(i).size() < map.teamSize() && teams.get(i).stream().anyMatch(party.members()::contains)) {
                        best = i;
                        break;
                    }
                }
            }
        }
        if (best == -1) return false;
        Location at = freeSpawn(best);
        teams.get(best).add(player.getUniqueId());
        alive.add(player.getUniqueId());
        everyone.add(player.getUniqueId());
        cages.put(player.getUniqueId(), at);
        plugin.games().track(player, this);
        cage(at, cageBlock(player, best));
        player.teleport(at);
        prepare(player);
        player.setGameMode(GameMode.ADVENTURE);
        giveWaitingItems(player);
        broadcast(plugin.msg("game.joined", Messages.arg("name", player.getName()), Messages.arg("count", players()),
            Messages.arg("max", map.slots())));
        Sounds.queueJoin(player);
        if (map.teamSize() > 1) MeteusCore.get().nameTags().gameTag(player, Teams.tag(best));
        return true;
    }

    /** A waiting player's cage (where they go back to after a death before the start), or null. */
    Location cageOf(Player player) {
        return cages.get(player.getUniqueId());
    }

    /** A spawn of the team no waiting player stands in. */
    private Location freeSpawn(int team) {
        for (int i = 0; i < map.teams().get(team).size(); i++) {
            Location at = spawn(team, i);
            if (cages.values().stream().noneMatch(c -> c.getBlockX() == at.getBlockX() && c.getBlockY() == at.getBlockY()
                && c.getBlockZ() == at.getBlockZ())) return at;
        }
        return spawn(team, 0);
    }

    /** Leaving (quit, /leave, lobby): out of the match. */
    void leave(Player player) {
        UUID uuid = player.getUniqueId();
        plugin.games().untrack(uuid);
        MeteusCore.get().nameTags().clearGameTag(player);
        votes.remove(uuid);
        spectators.remove(uuid);
        if (state == State.WAITING || state == State.STARTING) {
            int team = teamOf(uuid);
            if (team >= 0) teams.get(team).remove(uuid);
            Location cage = cages.remove(uuid);
            if (cage != null) uncage(cage);
            alive.remove(uuid);
            everyone.remove(uuid);
            broadcast(plugin.msg("game.left", Messages.arg("name", player.getName()), Messages.arg("count", players()),
                Messages.arg("max", map.slots())));
            if (everyone.isEmpty()) {
                close();
            }
            return;
        }
        if (alive.contains(uuid)) out(player, null, true);
    }

    private void prepare(Player p) {
        p.getInventory().clear();
        p.getEquipment().clear();
        p.clearActivePotionEffects();
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(20.0);
        p.setHealth(20.0);
        p.setFoodLevel(20);
        p.setSaturation(5f);
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setLevel(0);
        p.setExp(0);
    }

    private void giveWaitingItems(Player p) {
        p.getInventory().setItem(4, Items.named(Material.COMPASS, plugin.msg("item.vote"), "vote"));
        if (plugin.content().settings.kitVoting()) p.getInventory().setItem(0, Items.named(Material.ENDER_EYE, plugin.msg("item.kit"), "kit"));
        p.getInventory().setItem(8, Items.named(Material.IRON_DOOR, plugin.msg("item.leave"), "leave"));
    }

    // ---- cages ----------------------------------------------------------------------------------------

    /** The player's glass colour (cosmetic) in solo, the team's wool in team games. */
    private Material cageBlock(Player player, int team) {
        if (map.teamSize() > 1) return Teams.wool(team);
        Cosmetics.Cosmetic glass = MeteusCore.get().cosmetics().equipped(player, Cosmetics.Type.GLASS_COLOR);
        return glass != null && glass.block() != null && MeteusCore.get().cosmetics().owns(player, glass) ? glass.block() : Material.GLASS;
    }

    /** SkyWarsReloaded's standard cage: floor, four walls three high, roof. */
    private static List<Block> cageBlocks(Location spawn) {
        Block b = spawn.getBlock();
        List<Block> list = new ArrayList<>();
        list.add(b.getRelative(0, -1, 0));
        for (int y = 0; y <= 2; y++) {
            list.add(b.getRelative(1, y, 0));
            list.add(b.getRelative(-1, y, 0));
            list.add(b.getRelative(0, y, 1));
            list.add(b.getRelative(0, y, -1));
        }
        list.add(b.getRelative(0, 3, 0));
        return list;
    }

    private static void cage(Location spawn, Material material) {
        for (Block b : cageBlocks(spawn)) b.setType(material, false);
    }

    private static void uncage(Location spawn) {
        for (Block b : cageBlocks(spawn)) b.setType(Material.AIR, false);
    }

    // ---- the clock ------------------------------------------------------------------------------------

    private void tick() {
        switch (state) {
            case WAITING, STARTING -> waitTick();
            case PLAYING -> playTick();
            case ENDING -> { }
        }
    }

    private void waitTick() {
        int needed = map.teamSize() > 1 ? Math.max(map.minPlayers(), map.teamSize() + 1) : map.minPlayers();
        if (players() < needed) {
            if (state == State.STARTING) broadcast(plugin.msg("game.countdown-stopped"));
            state = State.WAITING;
            timer = plugin.content().settings.waitTimer();
            return;
        }
        state = State.STARTING;
        if (timer <= 0) {
            start();
            return;
        }
        if (timer <= 5) {
            for (Player p : online()) {
                p.showTitle(Title.title(plugin.msg("title.countdown", Messages.arg("seconds", timer)), plugin.msg("title.countdown-sub"),
                    Title.Times.times(java.time.Duration.ofMillis(100), java.time.Duration.ofSeconds(1), java.time.Duration.ofMillis(100))));
                Sounds.countdown(p, timer);
            }
        }
        if (timer % 5 == 0 || timer <= 5) broadcast(plugin.msg("game.starting", Messages.arg("seconds", timer)));
        timer--;
    }

    private void start() {
        state = State.PLAYING;
        started = Instant.now();
        timer = 0;
        resolveVotes();
        applyWorldVotes();
        fillChests();
        Content.Kit kit = plugin.content().kits.get(result.get(Vote.KIT));
        for (Location cage : cages.values()) uncage(cage);
        cages.clear();
        for (List<UUID> team : teams) {
            for (UUID member : team) {
                Player p = Bukkit.getPlayer(member);
                if (p == null) continue;
                MeteusCore.get().anticheat().exemptForTicks(p, 80);
                p.closeInventory();
                prepare(p);
                p.setGameMode(GameMode.SURVIVAL);
                applyHealth(p);
                applyModifier(p);
                if (kit != null) Items.giveKit(p, kit);
                p.showTitle(Title.title(plugin.msg("title.start", Messages.arg("map", map.displayName())), plugin.msg("title.start-sub", Messages.arg("map", map.displayName()))));
                Sounds.fightStart(p);
                plugin.cosmeticLevel(p);
            }
        }
        broadcast(plugin.msg("game.votes", Messages.arg("chest", plugin.msg("vote.chest." + result.get(Vote.CHEST))),
            Messages.arg("health", plugin.msg("vote.health." + result.get(Vote.HEALTH))), Messages.arg("time", plugin.msg("vote.time." + result.get(Vote.TIME))),
            Messages.arg("weather", plugin.msg("vote.weather." + result.get(Vote.WEATHER))),
            Messages.arg("modifier", plugin.msg("vote.modifier." + result.get(Vote.MODIFIER))),
            Messages.arg("kit", kit == null ? Component.text("-") : Component.text(kit.name()))));
        int pvp = plugin.content().settings.pvpTimer();
        damageOff = pvp > 0;
        if (pvp > 0) {
            broadcast(plugin.msg("game.pvp-timer", Messages.arg("seconds", pvp)));
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (state != State.PLAYING) return;
                damageOff = false;
                for (Player p : online()) p.showTitle(Title.title(Component.empty(), plugin.msg("title.pvp-on")));
                broadcast(plugin.msg("game.pvp-on"));
            }, pvp * 20L);
        }
    }

    private void playTick() {
        timer++;
        eventStart.forEach((name, at) -> {
            if (!eventsFired.contains(name) && timer >= at) {
                eventsFired.add(name);
                fire(name, map.events().get(name));
            }
        });
    }

    record Upcoming(String key, int seconds) {}

    static String eventKey(String name) {
        return switch (name) {
            case "DisableRegenEvent" -> "no-regen";
            case "ShrinkingBorderEvent" -> "border";
            case "BreezeSupplyEvent" -> "breeze";
            default -> name;
        };
    }

    /** The next match event and the seconds until it, or null. */
    Upcoming nextEvent() {
        Upcoming best = null;
        for (var e : eventStart.entrySet()) {
            if (eventsFired.contains(e.getKey())) continue;
            int left = Math.max(0, e.getValue() - timer);
            if (best == null || left < best.seconds()) best = new Upcoming(eventKey(e.getKey()), left);
        }
        return best;
    }

    private void fire(String name, Content.Event e) {
        switch (name) {
            case "DisableRegenEvent" -> {
                regenOff = true;
                announce("event.no-regen");
            }
            case "ShrinkingBorderEvent" -> {
                var border = world.getWorldBorder();
                Location c = spectateLocation();
                border.setCenter(c.getX(), c.getZ());
                border.setSize(e.startingBorderSize() == null ? 300 : e.startingBorderSize());
                int delay = e.shrinkRepeatDelay() == null ? 1 : e.shrinkRepeatDelay();
                Bukkit.getScheduler().runTaskTimer(plugin, t -> {
                    if (state != State.PLAYING) {
                        t.cancel();
                        return;
                    }
                    if (alive.size() > 1 && border.getSize() > 2) border.setSize(border.getSize() - 1.0);
                }, delay * 20L, 20L);
                announce("event.border");
            }
            case "BreezeSupplyEvent" -> {
                for (UUID u : alive) {
                    Player p = Bukkit.getPlayer(u);
                    if (p == null) continue;
                    p.getInventory().addItem(new ItemStack(Material.WIND_CHARGE, 4));
                    p.addPotionEffect(new PotionEffect(PotionEffectType.SLOW_FALLING, 15 * 20, 0, false, false));
                }
                announce("event.breeze");
            }
            default -> { }
        }
    }

    private void announce(String key) {
        for (Player p : online()) p.showTitle(Title.title(plugin.msg(key + ".title"), plugin.msg(key + ".subtitle")));
        broadcast(plugin.msg(key + ".message"));
    }

    // ---- votes --------------------------------------------------------------------------------------

    void vote(Player player, Vote vote, String option) {
        votes.computeIfAbsent(player.getUniqueId(), k -> new ConcurrentHashMap<>()).put(vote, option);
        player.sendMessage(plugin.msg("vote.cast", Messages.arg("vote", plugin.msg("vote." + vote.key)),
            Messages.arg("option", vote == Vote.KIT ? Component.text(kitName(option)) : plugin.msg("vote." + vote.key + "." + option))));
        Sounds.click(player);
    }

    int count(Vote vote, String option) {
        return (int) votes.values().stream().filter(m -> option.equals(m.get(vote))).count();
    }

    private String kitName(String id) {
        if (id.equals("random")) return "무작위";
        Content.Kit k = plugin.content().kits.get(id);
        return k == null ? id : k.name();
    }

    /** Most votes wins; a tie goes to the first option voted most; "random" picks one; no votes = the map's default. */
    private void resolveVotes() {
        Map<String, String> defaults = map.defaults();
        for (Vote v : Vote.values()) {
            List<String> options = v == Vote.KIT ? new ArrayList<>(plugin.content().kits.keySet()) : v.options;
            Map<String, Integer> counts = new LinkedHashMap<>();
            for (String o : options) counts.put(o, count(v, o));
            counts.put("random", count(v, "random"));
            String best = null;
            int most = 0;
            for (var e : counts.entrySet()) {
                if (e.getValue() > most) {
                    most = e.getValue();
                    best = e.getKey();
                }
            }
            if (best == null) best = v == Vote.KIT ? "random" : defaultOf(v, defaults);
            if (best.equals("random")) best = options.get(new Random().nextInt(options.size()));
            result.put(v, best);
        }
    }

    private static String defaultOf(Vote v, Map<String, String> d) {
        return switch (v) {
            case CHEST -> switch (d.getOrDefault("chest", "CHESTNORMAL")) {
                case "CHESTBASIC" -> "basic";
                case "CHESTOP" -> "op";
                default -> "normal";
            };
            case HEALTH -> switch (d.getOrDefault("health", "HEALTHTEN")) {
                case "HEALTHFIVE" -> "5";
                case "HEALTHFIFTEEN" -> "15";
                case "HEALTHTWENTY" -> "20";
                default -> "10";
            };
            case TIME -> switch (d.getOrDefault("time", "TIMENOON")) {
                case "TIMEDAWN" -> "dawn";
                case "TIMEDUSK" -> "dusk";
                case "TIMEMIDNIGHT" -> "midnight";
                default -> "noon";
            };
            case WEATHER -> switch (d.getOrDefault("weather", "WEATHERSUN")) {
                case "WEATHERRAIN" -> "rain";
                case "WEATHERTHUNDER", "WEATHERSTORM" -> "storm";
                case "WEATHERSNOW" -> "snow";
                default -> "sun";
            };
            case MODIFIER -> switch (d.getOrDefault("modifier", "MODIFIERNONE")) {
                case "MODIFIERSPEED" -> "speed";
                case "MODIFIERJUMP" -> "jump";
                case "MODIFIERSTRENGTH" -> "strength";
                default -> "none";
            };
            case KIT -> "random";
        };
    }

    private void applyWorldVotes() {
        world.setTime(switch (result.get(Vote.TIME)) {
            case "dawn" -> 0L;
            case "dusk" -> 12000L;
            case "midnight" -> 18000L;
            default -> 6000L;
        });
        String weather = result.get(Vote.WEATHER);
        world.setStorm(!weather.equals("sun"));
        world.setThundering(weather.equals("storm"));
        if (weather.equals("snow")) {
            // SkyWarsReloaded made it snow by turning the map's biome cold: the clone's chunks get a snowy
            // biome (every 4x4x4 biome cell) and are sent again so clients see snow instead of rain.
            for (var chunk : world.getLoadedChunks()) {
                int cx = chunk.getX() << 4;
                int cz = chunk.getZ() << 4;
                for (int x = 0; x < 16; x += 4) for (int z = 0; z < 16; z += 4) for (int y = world.getMinHeight(); y < world.getMaxHeight(); y += 4) {
                    world.setBiome(cx + x, y, cz + z, org.bukkit.block.Biome.SNOWY_PLAINS);
                }
                world.refreshChunk(chunk.getX(), chunk.getZ());
            }
        }
    }

    private void applyHealth(Player p) {
        double hearts = Double.parseDouble(result.get(Vote.HEALTH));
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(hearts * 2);
        p.setHealth(hearts * 2);
    }

    private void applyModifier(Player p) {
        Map<String, Integer> levels = plugin.content().settings.modifiers();
        switch (result.get(Vote.MODIFIER)) {
            case "speed" -> p.addPotionEffect(new PotionEffect(PotionEffectType.SPEED, PotionEffect.INFINITE_DURATION, levels.get("speed") - 1, false, false));
            case "jump" -> p.addPotionEffect(new PotionEffect(PotionEffectType.JUMP_BOOST, PotionEffect.INFINITE_DURATION, levels.get("jump") - 1, false, false));
            case "strength" -> p.addPotionEffect(new PotionEffect(PotionEffectType.STRENGTH, PotionEffect.INFINITE_DURATION, levels.get("strength") - 1, false, false));
            case "wind" -> {
                p.addPotionEffect(new PotionEffect(PotionEffectType.SLOW_FALLING, PotionEffect.INFINITE_DURATION, 0, false, false));
                p.getInventory().addItem(new ItemStack(Material.WIND_CHARGE, 8));
            }
            case "glow" -> {
                p.addPotionEffect(new PotionEffect(PotionEffectType.GLOWING, PotionEffect.INFINITE_DURATION, 0, false, false));
                p.addPotionEffect(new PotionEffect(PotionEffectType.SPEED, PotionEffect.INFINITE_DURATION, 0, false, false));
            }
            default -> { }
        }
    }

    // ---- chests -------------------------------------------------------------------------------------

    private void fillChests() {
        String type = result.get(Vote.CHEST);
        Content.Loot normal = plugin.content().loot.get(type);
        Content.Loot center = plugin.content().loot.get(type + "_center");
        Set<Inventory> done = new HashSet<>();
        for (int[] c : map.chests()) fill(world.getBlockAt(c[0], c[1], c[2]), normal, done);
        for (int[] c : map.centerChests()) fill(world.getBlockAt(c[0], c[1], c[2]), center, done);
    }

    /** SkyWarsReloaded's roll: every item of every chance group is put in a random slot with that chance, up to the maximum. */
    private void fill(Block block, Content.Loot loot, Set<Inventory> done) {
        if (loot == null || !(block.getState() instanceof Chest chest)) return;
        InventoryHolder holder = chest.getInventory().getHolder();
        Inventory inventory = holder instanceof DoubleChest dc ? dc.getInventory() : chest.getBlockInventory();
        if (!done.add(inventory)) return;
        boolean dbl = holder instanceof DoubleChest;
        int max = dbl ? plugin.content().settings.maxDoubleChestItems() : plugin.content().settings.maxChestItems();
        inventory.clear();
        List<Integer> slots = new ArrayList<>();
        for (int i = 0; i < inventory.getSize(); i++) slots.add(i);
        Collections.shuffle(slots);
        int added = 0;
        Random random = ThreadLocalRandom.current();
        for (Content.Roll roll : loot.rolls()) {
            for (Content.Item item : roll.items()) {
                if (random.nextInt(100) + 1 > roll.chance()) continue;
                inventory.setItem(slots.get(added), item.stack());
                added++;
                if (added >= inventory.getSize() - 1 || added >= max) return;
            }
        }
    }

    // ---- deaths and the end -------------------------------------------------------------------------

    /** A player is out (death, void, leaving); {@code killer} gets the kill. */
    void out(Player player, Player killer, boolean left) {
        UUID uuid = player.getUniqueId();
        if (!alive.remove(uuid)) return;
        if (killer != null && !killer.equals(player)) kills.merge(killer.getUniqueId(), 1, Integer::sum);
        MeteusCore.get().cosmetics().kill(killer, player, online());
        int team = teamOf(uuid);
        if (team >= 0 && teams.get(team).stream().noneMatch(alive::contains)) eliminated.add(team);
        if (!left) spectators.add(uuid); // set up when they respawn (spectate) or sent to the lobby
        checkWin();
    }

    /** After respawning: watch the rest of the match, or back to the lobby when spectating is off. */
    void spectate(Player player) {
        if (!plugin.content().settings.spectate()) {
            plugin.games().leave(player);
            return;
        }
        player.getInventory().clear();
        player.setGameMode(GameMode.SPECTATOR);
        player.teleport(spectateLocation());
        player.showTitle(Title.title(plugin.msg("title.died"), plugin.msg("title.died-sub")));
        player.sendMessage(plugin.msg("game.spectating"));
    }

    private void checkWin() {
        if (state != State.PLAYING) return;
        List<Integer> standing = new ArrayList<>();
        for (int i = 0; i < teams.size(); i++) if (teams.get(i).stream().anyMatch(alive::contains)) standing.add(i);
        if (standing.size() > 1) return;
        end(standing.isEmpty() ? -1 : standing.getFirst());
    }

    private void end(int winner) {
        state = State.ENDING;
        damageOff = true;
        List<Player> winners = new ArrayList<>();
        if (winner >= 0) for (UUID u : teams.get(winner)) {
            Player p = Bukkit.getPlayer(u);
            if (p != null) winners.add(p);
        }
        String names = String.join(", ", winners.stream().map(Player::getName).toList());
        broadcast(plugin.msg("game.won", Messages.arg("names", names.isEmpty() ? "-" : names), Messages.arg("map", map.displayName())));
        for (Player p : online()) {
            if (winners.contains(p)) {
                Effects.victory(p, map.displayName());
                MeteusCore.get().cosmetics().celebrate(p);
            } else {
                Effects.defeat(p, map.displayName());
            }
        }
        if (plugin.content().settings.fireworks()) {
            for (Player w : winners) {
                int[] shots = {0};
                Bukkit.getScheduler().runTaskTimer(plugin, t -> {
                    if (!w.isOnline() || state != State.ENDING || !w.getWorld().equals(world) || ++shots[0] > 10) {
                        t.cancel();
                        return;
                    }
                    w.getWorld().spawn(w.getLocation(), org.bukkit.entity.Firework.class, fw -> {
                        var meta = fw.getFireworkMeta();
                        meta.addEffect(org.bukkit.FireworkEffect.builder().with(org.bukkit.FireworkEffect.Type.BALL_LARGE)
                            .withColor(org.bukkit.Color.fromRGB(ThreadLocalRandom.current().nextInt(0xFFFFFF))).flicker(true).build());
                        meta.setPower(1);
                        fw.setFireworkMeta(meta);
                    });
                }, 10L, 20L);
            }
        }
        record(winner);
        Bukkit.getScheduler().runTaskLater(plugin, this::close, plugin.content().settings.timeAfterMatch() * 20L);
    }

    /** One record per match: places (winner 1, then the last team out ...), coins, experience, totals. */
    private void record(int winner) {
        Map<Integer, Integer> place = new HashMap<>();
        int next = 1;
        if (winner >= 0) place.put(winner, next++);
        for (int i = eliminated.size() - 1; i >= 0; i--) if (!place.containsKey(eliminated.get(i))) place.put(eliminated.get(i), next++);
        for (int i = 0; i < teams.size(); i++) if (!teams.get(i).isEmpty()) place.putIfAbsent(i, next);
        String mode = "skywars:" + map.mode();
        Content.Settings s = plugin.content().settings;
        List<Integer> playing = new ArrayList<>();
        for (int i = 0; i < teams.size(); i++) if (!teams.get(i).isEmpty()) playing.add(i);
        if (playing.size() < 2) return;
        StatsRepository stats = MeteusCore.get().stats();
        Map<UUID, CompletableFuture<Map<String, StatsRepository.Rating>>> loads = new HashMap<>();
        for (int t : playing) for (UUID u : teams.get(t)) loads.put(u, stats.ratings(u, mode).exceptionally(e -> Map.of()));
        CompletableFuture.allOf(loads.values().toArray(CompletableFuture[]::new)).thenAccept(v -> {
            int[] ratings = new int[playing.size()];
            int[] places = new int[playing.size()];
            Map<UUID, Integer> before = new HashMap<>();
            for (int i = 0; i < playing.size(); i++) {
                int sum = 0;
                for (UUID u : teams.get(playing.get(i))) {
                    int elo = loads.get(u).join().getOrDefault(mode, StatsRepository.Rating.fresh(mode)).elo();
                    before.put(u, elo);
                    sum += elo;
                }
                ratings[i] = sum / teams.get(playing.get(i)).size();
                places[i] = place.get(playing.get(i));
            }
            int[] changes = Elo.placementChanges(ratings, places);
            List<StatsRepository.Participant> participants = new ArrayList<>();
            for (int i = 0; i < playing.size(); i++) {
                for (UUID u : teams.get(playing.get(i))) {
                    boolean won = places[i] == 1 && winner >= 0;
                    int k = kills.getOrDefault(u, 0);
                    int multiplier = MeteusCore.get().profiles().find(u).map(p -> p.rank().coinMultiplier()).orElse(1);
                    long coins = (long) (k * s.coinsForKill() + (won ? s.coinsForWin() : 0)) * multiplier;
                    long xp = (long) k * s.xpForKill() + (won ? s.xpForWin() : 0);
                    List<StatsRepository.Counter> counters = new ArrayList<>(List.of(
                        new StatsRepository.Counter("skywars", "games", StatsRepository.Op.ADD, 1),
                        new StatsRepository.Counter("skywars", won ? "wins" : "losses", StatsRepository.Op.ADD, 1),
                        new StatsRepository.Counter("skywars", "kills", StatsRepository.Op.ADD, k),
                        new StatsRepository.Counter("skywars", "xp", StatsRepository.Op.ADD, xp)));
                    if (!alive.contains(u)) counters.add(new StatsRepository.Counter("skywars", "deaths", StatsRepository.Op.ADD, 1));
                    participants.add(new StatsRepository.Participant(u, String.valueOf(playing.get(i)), places[i], mode, before.get(u),
                        Elo.apply(before.get(u), changes[i]), won, counters, coins));
                }
            }
            MeteusCore.get().matches().record(new StatsRepository.Match(id, "skywars", map.id(), Meteus.instance(), started == null ? Instant.now() : started,
                Instant.now(), "{\"map\":\"" + map.id() + "\",\"chest\":\"" + result.get(Vote.CHEST) + "\"}", participants));
            Bukkit.getScheduler().runTaskLater(plugin, () -> participants.forEach(p -> {
                Player player = Bukkit.getPlayer(p.uuid());
                if (player != null) plugin.cosmeticLevel(player);
            }), 40L);
            Bukkit.getScheduler().runTask(plugin, () -> {
                for (StatsRepository.Participant p : participants) {
                    Player player = Bukkit.getPlayer(p.uuid());
                    if (player != null && p.coins() > 0) player.sendMessage(plugin.msg("game.reward", Messages.arg("coins", p.coins()),
                        Messages.arg("kills", kills.getOrDefault(p.uuid(), 0))));
                }
            });
        }).exceptionally(error -> {
            plugin.getLogger().warning("SkyWars match " + id + " not recorded: " + error);
            return null;
        });
    }

    /** Everyone back to the SkyWars lobby; the clone is thrown away. */
    void close() {
        if (!closed.compareAndSet(false, true)) return;
        if (task != null) task.cancel();
        plugin.games().closed(this);
        for (UUID u : new ArrayList<>(everyone)) {
            Player p = Bukkit.getPlayer(u);
            plugin.games().untrack(u);
            if (p == null) continue;
            MeteusCore.get().nameTags().clearGameTag(p);
            plugin.lobby().send(p);
        }
        for (Player p : world.getPlayers()) plugin.lobby().send(p);
        try {
            MeteusCore.get().worlds().releaseQuietly(world);
        } catch (Throwable t) {
            plugin.getLogger().warning("Failed to release world " + world.getName() + ": " + t);
        }
    }

    // ---- helpers ------------------------------------------------------------------------------------

    List<Player> online() {
        List<Player> list = new ArrayList<>();
        for (UUID u : everyone) {
            Player p = Bukkit.getPlayer(u);
            if (p != null && p.getWorld().equals(world)) list.add(p);
        }
        return list;
    }

    void broadcast(Component message) {
        for (Player p : online()) p.sendMessage(message);
    }

    boolean isAlive(Player p) {
        return alive.contains(p.getUniqueId());
    }

    boolean spectating(Player p) {
        return spectators.contains(p.getUniqueId());
    }

    boolean sameTeam(Player a, Player b) {
        int ta = teamOf(a.getUniqueId());
        return ta >= 0 && ta == teamOf(b.getUniqueId());
    }
}
