package kr.meteus.core.cosmetic;

import com.google.gson.Gson;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Predicate;
import kr.meteus.common.data.CosmeticRepository;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.profile.ProfileChangeEvent;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.FireworkEffect;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Particle;
import org.bukkit.entity.Firework;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.inventory.ItemStack;

/**
 * The PvP cosmetics on every server (content/cosmetics.json): movement trails, kill and death
 * effects, the win celebration and kill message styles. Bought with coins (rank discount, rank
 * requirement), one equipped per type. Games call {@link #kill}, {@link #death} and
 * {@link #celebrate}; a game may stop trails while a player fights ({@link #trailFilter}).
 */
public final class Cosmetics implements Listener {
    public enum Type {
        TRAIL("이동 파티클", "<aqua>", Material.BLAZE_POWDER),
        KILL_EFFECT("처치 효과", "<red>", Material.REDSTONE),
        DEATH_EFFECT("사망 효과", "<gray>", Material.BONE),
        WIN_CELEBRATION("승리 축하", "<gold>", Material.FIREWORK_ROCKET),
        KILL_MESSAGE("킬 메시지", "<yellow>", Material.NAME_TAG),
        KILL_SOUND("킬 사운드", "<light_purple>", Material.NOTE_BLOCK),
        WIN_SOUND("승리 사운드", "<gold>", Material.JUKEBOX),
        PROJECTILE_TRAIL("투사체 궤적", "<aqua>", Material.ARROW),
        TAUNT("도발", "<red>", Material.FLINT_AND_STEEL),
        GLASS_COLOR("케이지 유리", "<white>", Material.GLASS),
        HAT("모자", "<green>", Material.CARVED_PUMPKIN),
        BANNER("배너", "<light_purple>", Material.WHITE_BANNER),
        SUIT("슈트", "<gold>", Material.LEATHER_CHESTPLATE),
        CLOAK("망토·오라", "<dark_purple>", Material.ELYTRA);

        public final String display;
        public final String color;
        public final Material icon;

        Type(String display, String color, Material icon) {
            this.display = display;
            this.color = color;
            this.icon = icon;
        }

        String key() {
            return name().toLowerCase(Locale.ROOT);
        }
    }

    /** One entry of content/cosmetics.json. */
    public record Cosmetic(String id, Type type, String name, int price, Rank rank, Material icon, Particle particle, Object data, String format,
                           List<Particle> particles, String sound, float volume, float pitch, String message, Material block,
                           String unlockGame, int unlockLevel, String hexColor) {
        /** Free entries (kill message styles) belong to everyone of the rank. */
        public boolean free() {
            return price <= 0;
        }

        public int price(Rank buyer) {
            return price * (100 - buyer.shopDiscount()) / 100;
        }
    }

    private record Json(List<Entry> cosmetics) {
        private record Entry(String id, String type, String name, int price, String rank, String icon, String particle, String color, String format,
                             List<String> particles, String sound, Float volume, Float pitch, String message, String block, Unlock unlock) {}

        private record Unlock(String game, int level) {}
    }

    private static final class State {
        final Set<String> owned = ConcurrentHashMap.newKeySet();
        final Map<Type, Cosmetic> equipped = new ConcurrentHashMap<>();
        /** Game levels for level-unlocked cosmetics (SkyWars level from its XP). */
        final Map<String, Integer> levels = new ConcurrentHashMap<>();
        volatile long lastSneak;
        volatile long lastTaunt;
    }

    private final MeteusCore core;
    private final CosmeticRepository repository;
    private final Map<String, Cosmetic> byId = new LinkedHashMap<>();
    private final Map<UUID, State> states = new ConcurrentHashMap<>();
    private volatile Predicate<Player> trailFilter = p -> true;
    /** Where taunts may be used (a game turns them on for players in a match); off by default. */
    private volatile Predicate<Player> tauntFilter = p -> false;
    private volatile long tauntCooldownMs = 10_000;

    public Cosmetics(MeteusCore core, CosmeticRepository repository) throws Exception {
        this.core = core;
        this.repository = repository;
        Path file = Path.of(System.getProperty("meteus.content", "content"), "cosmetics.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            for (Json.Entry e : new Gson().fromJson(reader, Json.class).cosmetics()) {
                Type type = Type.valueOf(e.type().toUpperCase(Locale.ROOT));
                Particle particle = e.particle() == null ? null : Particle.valueOf(e.particle());
                Object data = particle == null ? null : data(particle, e.color());
                List<Particle> particles = e.particles() == null ? (particle == null ? List.of() : List.of(particle))
                    : e.particles().stream().map(Particle::valueOf).toList();
                byId.put(e.id(), new Cosmetic(e.id(), type, e.name(), e.price(), Rank.valueOf(e.rank()), Material.valueOf(e.icon()), particle, data, e.format(),
                    particles, e.sound(), e.volume() == null ? 1f : e.volume(), e.pitch() == null ? 1f : e.pitch(), e.message(),
                    e.block() == null ? null : Material.valueOf(e.block()), e.unlock() == null ? null : e.unlock().game(),
                    e.unlock() == null ? 0 : e.unlock().level(), e.color()));
            }
        }
        Bukkit.getScheduler().runTaskTimer(core, this::pulseTrails, 5L, 5L);
    }

    /** Particles that need data get a default (dust colour from the file). */
    private static Object data(Particle particle, String color) {
        Class<?> type = particle.getDataType();
        if (type == Void.class) return null;
        Color c = color == null ? Color.RED : Color.fromRGB(Integer.parseInt(color.substring(1), 16));
        if (type == Particle.DustOptions.class) return new Particle.DustOptions(c, 1.2f);
        if (type == Float.class) return 1.0f;
        if (type == Integer.class) return 0;
        if (type == Color.class) return c;
        if (type == Particle.Spell.class) return new Particle.Spell(c, 1.0f);
        if (type == Particle.DustTransition.class) return new Particle.DustTransition(c, Color.WHITE, 1.2f);
        if (type == org.bukkit.block.data.BlockData.class) return org.bukkit.Material.REDSTONE_BLOCK.createBlockData();
        if (type == org.bukkit.inventory.ItemStack.class) return new org.bukkit.inventory.ItemStack(org.bukkit.Material.REDSTONE);
        throw new IllegalArgumentException("particle " + particle + " needs " + type.getSimpleName());
    }

    public List<Cosmetic> of(Type type) {
        return byId.values().stream().filter(c -> c.type() == type).toList();
    }

    public int size() {
        return byId.size();
    }

    /** Taunts (double sneak) are possible only where this says yes, with this cooldown. */
    public void taunts(Predicate<Player> filter, int cooldownSeconds) {
        this.tauntFilter = filter;
        this.tauntCooldownMs = cooldownSeconds * 1000L;
    }

    /** SkyWarsReloaded's level from experience points (the 1.8 experience-level curve). */
    public static int skyWarsLevel(long xp) {
        if (xp <= 352) return (int) Math.floor(root(1.0, 6.0, -xp));
        if (xp <= 1507) return (int) Math.floor(root(2.5, -40.5, 360 - xp));
        return (int) Math.floor(root(4.5, -162.5, 2220 - xp));
    }

    private static double root(double a, double b, double c) {
        return (-b + Math.sqrt(b * b - 4 * a * c)) / (2 * a);
    }

    /** A game's level for unlocks (refreshed by the game when it changes). */
    public void level(Player player, String game, int level) {
        State s = state(player);
        if (s != null) s.levels.put(game, level);
    }

    /** While this says no, a player leaves no trail (e.g. during a fight). */
    public void trailFilter(Predicate<Player> filter) {
        this.trailFilter = filter;
    }

    // ---- loading ----------------------------------------------------------------------------------

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (!event.join()) return;
        UUID uuid = event.player().getUniqueId();
        repository.load(uuid).thenAccept(loaded -> {
            State state = new State();
            state.owned.addAll(loaded.owned());
            loaded.equipped().forEach((type, id) -> {
                Cosmetic c = byId.get(id);
                if (c != null && c.type().key().equals(type)) state.equipped.put(c.type(), c);
            });
            // On the main thread, where quit runs: a player who left while this loaded gets no state
            // (it was put from the database thread before, and could outlive the quit).
            if (!core.isEnabled()) return;
            Bukkit.getScheduler().runTask(core, () -> {
                Player p = Bukkit.getPlayer(uuid);
                if (p == null) return;
                states.put(uuid, state);
                applyWearables(p);
            });
        }).thenCompose(v -> core.stats().counters(uuid, "skywars")).thenAccept(counters -> {
            int level = skyWarsLevel(counters.getOrDefault("xp", 0L));
            if (!core.isEnabled()) return;
            Bukkit.getScheduler().runTask(core, () -> {
                State state = states.get(uuid);
                if (state != null) state.levels.put("skywars", level);
            });
        }).exceptionally(error -> {
            core.getLogger().warning("Could not load cosmetics of " + uuid + ": " + error);
            return null;
        });
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        states.remove(event.getPlayer().getUniqueId());
    }

    private State state(Player player) {
        return states.get(player.getUniqueId());
    }

    public boolean owns(Player player, Cosmetic c) {
        State s = state(player);
        if (c.free()) return rank(player).isAtLeast(c.rank()) && levelMet(s, c);
        return s != null && s.owned.contains(c.id());
    }

    /** The cosmetic's level requirement (if any) is met. */
    public boolean levelMet(Player player, Cosmetic c) {
        return levelMet(state(player), c);
    }

    private static boolean levelMet(State s, Cosmetic c) {
        if (c.unlockGame() == null) return true;
        return s != null && s.levels.getOrDefault(c.unlockGame(), 0) >= c.unlockLevel();
    }

    public Cosmetic equipped(Player player, Type type) {
        State s = state(player);
        return s == null ? null : s.equipped.get(type);
    }

    private Rank rank(Player player) {
        return core.profiles().find(player.getUniqueId()).map(p -> p.rank()).orElse(Rank.DEFAULT);
    }

    // ---- buying and equipping ---------------------------------------------------------------------

    /** Click on a cosmetic: buy (and equip), equip, or take it off. */
    public void choose(Player player, Cosmetic c, Runnable after) {
        State s = state(player);
        if (s == null) {
            player.sendMessage(core.text().get("common.storage-unavailable"));
            return;
        }
        if (s.equipped.get(c.type()) == c) {
            s.equipped.remove(c.type());
            repository.equip(player.getUniqueId(), c.type().key(), null);
            applyWearables(player);
            player.sendMessage(core.text().get("cosmetic.unequipped", Messages.arg("name", c.name())));
            Sounds.click(player);
            after.run();
            return;
        }
        if (owns(player, c)) {
            s.equipped.put(c.type(), c);
            repository.equip(player.getUniqueId(), c.type().key(), c.id());
            applyWearables(player);
            player.sendMessage(core.text().get("cosmetic.equipped", Messages.arg("name", c.name())));
            Sounds.click(player);
            after.run();
            return;
        }
        Rank rank = rank(player);
        if (!levelMet(s, c)) {
            player.sendMessage(core.text().get("cosmetic.need-level", Messages.arg("level", c.unlockLevel())));
            Sounds.deny(player);
            return;
        }
        if (!rank.isAtLeast(c.rank())) {
            player.sendMessage(core.text().get("cosmetic.need-rank", Messages.styled("rank", c.rank().prefix())));
            Sounds.deny(player);
            return;
        }
        int price = c.price(rank);
        repository.buy(player.getUniqueId(), c.type().key(), c.id(), price).whenComplete((result, error) -> Bukkit.getScheduler().runTask(core, () -> {
            if (!player.isOnline()) return;
            if (error != null) {
                player.sendMessage(core.text().get("common.storage-unavailable"));
                return;
            }
            switch (result) {
                case NOT_ENOUGH_COINS -> {
                    player.sendMessage(core.text().get("cosmetic.no-coins", Messages.arg("price", price)));
                    Sounds.deny(player);
                }
                case ALREADY_OWNED, OK -> {
                    s.owned.add(c.id());
                    s.equipped.put(c.type(), c);
                    applyWearables(player);
                    if (result == CosmeticRepository.Purchase.OK) {
                        player.sendMessage(core.text().get("cosmetic.bought", Messages.arg("name", c.name()), Messages.arg("price", price)));
                        Sounds.success(player);
                        core.profiles().reload(player.getUniqueId());
                    }
                    after.run();
                }
            }
        }));
    }

    /** Wears equipped lobby cosmetics (hats, banners, suits from GadgetsMenu) on the lobby role. */
    public void applyWearables(Player player) {
        if (!kr.meteus.common.Meteus.role().equals("lobby")) return;
        State s = state(player);
        if (s == null) return;
        Cosmetic suit = s.equipped.get(Type.SUIT);
        if (suit != null && owns(player, suit)) {
            Color color = suit.hexColor() != null && suit.hexColor().startsWith("#")
                ? Color.fromRGB(Integer.parseInt(suit.hexColor().substring(1), 16)) : Color.ORANGE;
            player.getInventory().setHelmet(dyedLeather(Material.LEATHER_HELMET, color, suit.name()));
            player.getInventory().setChestplate(dyedLeather(Material.LEATHER_CHESTPLATE, color, suit.name()));
            player.getInventory().setLeggings(dyedLeather(Material.LEATHER_LEGGINGS, color, suit.name()));
            player.getInventory().setBoots(dyedLeather(Material.LEATHER_BOOTS, color, suit.name()));
        } else {
            player.getInventory().setHelmet(null);
            player.getInventory().setChestplate(null);
            player.getInventory().setLeggings(null);
            player.getInventory().setBoots(null);
        }
        Cosmetic banner = s.equipped.get(Type.BANNER);
        Cosmetic hat = s.equipped.get(Type.HAT);
        Cosmetic head = banner != null && owns(player, banner) ? banner : (hat != null && owns(player, hat) ? hat : null);
        if (head != null) {
            ItemStack stack = new ItemStack(head.icon());
            stack.editMeta(m -> m.itemName(Component.text(head.name())));
            player.getInventory().setHelmet(stack);
        }
    }

    private static ItemStack dyedLeather(Material material, Color color, String name) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(org.bukkit.inventory.meta.LeatherArmorMeta.class, m -> {
            m.setColor(color);
            m.setUnbreakable(true);
            m.itemName(Component.text(name));
        });
        return stack;
    }

    // ---- effects ----------------------------------------------------------------------------------

    private void pulseTrails() {
        for (Map.Entry<UUID, State> e : states.entrySet()) {
            Cosmetic trail = e.getValue().equipped.get(Type.TRAIL);
            Cosmetic cloak = e.getValue().equipped.get(Type.CLOAK);
            if (trail == null && cloak == null) continue;
            Player p = Bukkit.getPlayer(e.getKey());
            if (p == null || p.isDead() || p.getGameMode() == GameMode.SPECTATOR || !trailFilter.test(p)) continue;
            if (trail != null) spawn(trail, p.getLocation().add(0, 0.2, 0), 2, 0.1, 0.1, 0.1, 0.02);
            if (cloak != null) spawn(cloak, p.getLocation().add(0, 1.0, 0), 4, 0.35, 0.45, 0.35, 0.02);
        }
    }

    private static void play(Cosmetic c, Location at) {
        if (c == null || c.sound() == null || at.getWorld() == null) return;
        at.getWorld().playSound(at, c.sound(), org.bukkit.SoundCategory.PLAYERS, c.volume(), c.pitch());
    }

    // ---- projectile trails, taunts ------------------------------------------------------------------

    @EventHandler(ignoreCancelled = true)
    public void onLaunch(org.bukkit.event.entity.ProjectileLaunchEvent event) {
        if (!(event.getEntity().getShooter() instanceof Player shooter)) return;
        Cosmetic trail = equipped(shooter, Type.PROJECTILE_TRAIL);
        if (trail == null || !owns(shooter, trail)) return;
        var projectile = event.getEntity();
        Bukkit.getScheduler().runTaskTimer(core, task -> {
            if (!projectile.isValid() || projectile.isOnGround() || projectile.getTicksLived() > 200) {
                task.cancel();
                return;
            }
            spawn(trail, projectile.getLocation(), 2, 0, 0, 0, 0);
        }, 1L, 2L);
    }

    @EventHandler
    public void onSneak(org.bukkit.event.player.PlayerToggleSneakEvent event) {
        if (!event.isSneaking()) return;
        Player player = event.getPlayer();
        State s = state(player);
        if (s == null || !tauntFilter.test(player)) return;
        long now = System.currentTimeMillis();
        long previous = s.lastSneak;
        s.lastSneak = now;
        if (now - previous > 500) return; // a taunt is two quick sneaks
        s.lastSneak = 0;
        Cosmetic taunt = s.equipped.get(Type.TAUNT);
        if (taunt == null || !owns(player, taunt)) return;
        if (now - s.lastTaunt < tauntCooldownMs) {
            player.sendMessage(core.text().get("cosmetic.taunt-cooldown", Messages.arg("seconds", (tauntCooldownMs - (now - s.lastTaunt) + 999) / 1000)));
            return;
        }
        s.lastTaunt = now;
        play(taunt, player.getLocation());
        for (Particle particle : taunt.particles()) {
            player.getWorld().spawnParticle(particle, player.getLocation().add(0, 1, 0), 24, 1.0, 1.0, 1.0, 0, data(particle, null));
        }
        if (taunt.message() != null && !taunt.message().isEmpty()) {
            Component line = core.text().get("cosmetic.taunt", Messages.arg("player", player.getName()), Messages.arg("message", taunt.message()));
            double range = Math.max(15, taunt.volume() * 15);
            for (Player p : player.getWorld().getPlayers()) {
                if (p.getLocation().distanceSquared(player.getLocation()) < range * range) p.sendMessage(line);
            }
        }
    }

    private static void spawn(Cosmetic c, Location at, int count, double dx, double dy, double dz, double speed) {
        if (c.particle() == null || at.getWorld() == null) return;
        for (Particle particle : c.particles()) {
            at.getWorld().spawnParticle(particle, at, count, dx, dy, dz, speed, particle == c.particle() ? c.data() : data(particle, null));
        }
    }

    /**
     * A kill: the killer's kill effect, the victim's death effect, and the killer's kill message
     * style sent to {@code audience} (the server's players when null).
     */
    public void kill(Player killer, Player victim, Iterable<? extends Player> audience) {
        Location at = victim.getLocation();
        death(victim);
        if (killer == null) return;
        Cosmetic effect = equipped(killer, Type.KILL_EFFECT);
        if (effect != null) spawn(effect, at.clone().add(0, 1, 0), 20, 0.5, 0.5, 0.5, 0.1);
        Cosmetic sound = equipped(killer, Type.KILL_SOUND);
        if (sound != null && owns(killer, sound)) play(sound, at);
        Component message = killMessage(killer, victim);
        if (audience == null) Bukkit.getServer().sendMessage(message);
        else for (Player p : audience) p.sendMessage(message);
    }

    /** A death without a killer (falls, the void). */
    public void death(Player victim) {
        Cosmetic effect = equipped(victim, Type.DEATH_EFFECT);
        if (effect != null) spawn(effect, victim.getLocation().add(0, 1, 0), 25, 0.5, 0.8, 0.5, 0.08);
    }

    public Component killMessage(Player killer, Player victim) {
        Cosmetic style = equipped(killer, Type.KILL_MESSAGE);
        if (style == null || !owns(killer, style)) style = byId.get("kill_message_default");
        ItemStack weapon = killer.getInventory().getItemInMainHand();
        Component glyph = Component.text(glyph(weapon));
        if (!weapon.getType().isAir()) glyph = glyph.hoverEvent(weapon.asHoverEvent());
        Component line = core.text().parse(style.format(), Messages.arg("killer", killer.getName()), Messages.arg("victim", victim.getName()),
            Messages.arg("weapon", glyph));
        return line.append(core.text().get("cosmetic.kill-health",
            Messages.arg("health", String.format(Locale.ROOT, "%.1f", Math.max(0, killer.getHealth())))));
    }

    private static String glyph(ItemStack weapon) {
        String name = weapon.getType().name();
        if (name.endsWith("_SWORD")) return "⚔";
        if (name.endsWith("_SPEAR")) return "⇸";
        if (name.endsWith("_AXE")) return "⚒";
        if (name.contains("BOW")) return "➶";
        if (name.equals("TRIDENT")) return "♆";
        if (name.equals("MACE")) return "⚒";
        return "✦";
    }

    /** The winner's celebration (a firework when none is equipped is not given: celebrations are bought). */
    public void celebrate(Player winner) {
        Cosmetic sound = equipped(winner, Type.WIN_SOUND);
        if (sound != null && owns(winner, sound)) play(sound, winner.getLocation());
        Cosmetic c = equipped(winner, Type.WIN_CELEBRATION);
        if (c == null || !winner.isOnline()) return;
        Location at = winner.getLocation().add(0, 1, 0);
        at.getWorld().spawn(at, Firework.class, fw -> {
            var meta = fw.getFireworkMeta();
            meta.addEffect(FireworkEffect.builder().with(FireworkEffect.Type.BALL_LARGE).withColor(Color.YELLOW, Color.ORANGE, Color.RED)
                .withFade(Color.WHITE).withFlicker().withTrail().build());
            meta.setPower(1);
            fw.setFireworkMeta(meta);
        });
    }

    // ---- menus ------------------------------------------------------------------------------------

    public void open(Player player) {
        new CosmeticMenu(core, this).categories(player);
    }
}
