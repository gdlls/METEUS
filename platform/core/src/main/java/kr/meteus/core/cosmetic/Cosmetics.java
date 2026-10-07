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
        KILL_MESSAGE("킬 메시지", "<yellow>", Material.NAME_TAG);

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
    public record Cosmetic(String id, Type type, String name, int price, Rank rank, Material icon, Particle particle, Object data, String format) {
        /** Free entries (kill message styles) belong to everyone of the rank. */
        public boolean free() {
            return price <= 0;
        }

        public int price(Rank buyer) {
            return price * (100 - buyer.shopDiscount()) / 100;
        }
    }

    private record Json(List<Entry> cosmetics) {
        private record Entry(String id, String type, String name, int price, String rank, String icon, String particle, String color, String format) {}
    }

    private static final class State {
        final Set<String> owned = ConcurrentHashMap.newKeySet();
        final Map<Type, Cosmetic> equipped = new ConcurrentHashMap<>();
    }

    private final MeteusCore core;
    private final CosmeticRepository repository;
    private final Map<String, Cosmetic> byId = new LinkedHashMap<>();
    private final Map<UUID, State> states = new ConcurrentHashMap<>();
    private volatile Predicate<Player> trailFilter = p -> true;

    public Cosmetics(MeteusCore core, CosmeticRepository repository) throws Exception {
        this.core = core;
        this.repository = repository;
        Path file = Path.of(System.getProperty("meteus.content", "content"), "cosmetics.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            for (Json.Entry e : new Gson().fromJson(reader, Json.class).cosmetics()) {
                Type type = Type.valueOf(e.type().toUpperCase(Locale.ROOT));
                Particle particle = e.particle() == null ? null : Particle.valueOf(e.particle());
                Object data = particle == null ? null : data(particle, e.color());
                byId.put(e.id(), new Cosmetic(e.id(), type, e.name(), e.price(), Rank.valueOf(e.rank()), Material.valueOf(e.icon()), particle, data, e.format()));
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
        throw new IllegalArgumentException("particle " + particle + " needs " + type.getSimpleName());
    }

    public List<Cosmetic> of(Type type) {
        return byId.values().stream().filter(c -> c.type() == type).toList();
    }

    public int size() {
        return byId.size();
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
            if (Bukkit.getPlayer(uuid) != null) states.put(uuid, state);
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
        return c.free() ? rank(player).isAtLeast(c.rank()) : s != null && s.owned.contains(c.id());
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
            player.sendMessage(core.text().get("cosmetic.unequipped", Messages.arg("name", c.name())));
            Sounds.click(player);
            after.run();
            return;
        }
        if (owns(player, c)) {
            s.equipped.put(c.type(), c);
            repository.equip(player.getUniqueId(), c.type().key(), c.id());
            player.sendMessage(core.text().get("cosmetic.equipped", Messages.arg("name", c.name())));
            Sounds.click(player);
            after.run();
            return;
        }
        Rank rank = rank(player);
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

    // ---- effects ----------------------------------------------------------------------------------

    private void pulseTrails() {
        for (Map.Entry<UUID, State> e : states.entrySet()) {
            Cosmetic trail = e.getValue().equipped.get(Type.TRAIL);
            if (trail == null) continue;
            Player p = Bukkit.getPlayer(e.getKey());
            if (p == null || p.isDead() || p.getGameMode() == GameMode.SPECTATOR || !trailFilter.test(p)) continue;
            spawn(trail, p.getLocation().add(0, 0.2, 0), 2, 0.1, 0.1, 0.1, 0.02);
        }
    }

    private static void spawn(Cosmetic c, Location at, int count, double dx, double dy, double dz, double speed) {
        if (c.particle() == null || at.getWorld() == null) return;
        at.getWorld().spawnParticle(c.particle(), at, count, dx, dy, dz, speed, c.data());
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
        if (name.endsWith("_AXE")) return "⚒";
        if (name.contains("BOW")) return "➶";
        if (name.equals("TRIDENT")) return "♆";
        if (name.equals("MACE")) return "⚒";
        return "✦";
    }

    /** The winner's celebration (a firework when none is equipped is not given: celebrations are bought). */
    public void celebrate(Player winner) {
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
