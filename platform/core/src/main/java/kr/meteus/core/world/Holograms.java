package kr.meteus.core.world;

import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Function;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.JoinConfiguration;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.Location;
import org.bukkit.entity.Display;
import org.bukkit.entity.Player;
import org.bukkit.entity.TextDisplay;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * Holograms as text displays. A shared hologram is one entity everyone sees; a per-player hologram
 * ("환영합니다, <player>님") is one entity per player, shown only to that player.
 */
public final class Holograms implements Listener {
    /** DecentHolograms spaced lines 0.3 blocks apart from the top; displays grow upwards from their base. */
    private static final double LINE_HEIGHT = 0.3;

    private record Shared(TextDisplay entity) {}

    private record PerPlayer(Location at, Function<Player, List<Component>> lines, Map<UUID, TextDisplay> shown) {}

    private final MeteusCore core;
    private final Map<String, Shared> shared = new ConcurrentHashMap<>();
    private final Map<String, PerPlayer> perPlayer = new ConcurrentHashMap<>();

    public Holograms(MeteusCore core) {
        this.core = core;
    }

    /** {@code top} is where the first line sits (DecentHolograms' location). */
    public void spawn(String id, Location top, List<Component> lines) {
        remove(id);
        TextDisplay display = create(base(top, lines.size()), lines);
        shared.put(id, new Shared(display));
    }

    public void update(String id, List<Component> lines) {
        Shared s = shared.get(id);
        if (s == null) return;
        Component text = join(lines);
        if (!text.equals(s.entity().text())) s.entity().text(text);
    }

    public void spawnPerPlayer(String id, Location top, int lineCount, Function<Player, List<Component>> lines) {
        remove(id);
        PerPlayer holo = new PerPlayer(base(top, lineCount), lines, new ConcurrentHashMap<>());
        perPlayer.put(id, holo);
        Bukkit.getOnlinePlayers().forEach(p -> show(holo, p));
    }

    private void show(PerPlayer holo, Player player) {
        if (!holo.at().getWorld().equals(player.getWorld())) return;
        TextDisplay display = create(holo.at(), holo.lines().apply(player));
        display.setVisibleByDefault(false);
        player.showEntity(core, display);
        TextDisplay old = holo.shown().put(player.getUniqueId(), display);
        if (old != null) old.remove();
    }

    public void remove(String id) {
        Shared s = shared.remove(id);
        if (s != null) s.entity().remove();
        PerPlayer p = perPlayer.remove(id);
        if (p != null) p.shown().values().forEach(TextDisplay::remove);
    }

    public void removeAll() {
        List.copyOf(shared.keySet()).forEach(this::remove);
        List.copyOf(perPlayer.keySet()).forEach(this::remove);
    }

    private Location base(Location top, int lines) {
        // Non-persistent entities vanish with their chunk; hologram chunks stay loaded.
        top.getChunk().addPluginChunkTicket(core);
        return top.clone().subtract(0, lines * LINE_HEIGHT, 0);
    }

    private static Component join(List<Component> lines) {
        return Component.join(JoinConfiguration.newlines(), lines);
    }

    private static TextDisplay create(Location at, List<Component> lines) {
        return at.getWorld().spawn(at, TextDisplay.class, d -> {
            d.text(join(lines));
            d.setBillboard(Display.Billboard.CENTER);
            d.setShadowed(true);
            d.setLineWidth(400);
            d.setBackgroundColor(Color.fromARGB(0, 0, 0, 0));
            d.setViewRange(0.75f); // about 48 blocks, as DecentHolograms' display-range
            d.setPersistent(false);
        });
    }

    @EventHandler
    public void onJoin(PlayerJoinEvent event) {
        // One tick later, after the lobby moved the player to its spawn world.
        Bukkit.getScheduler().runTask(core, () -> perPlayer.values().forEach(h -> show(h, event.getPlayer())));
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        for (PerPlayer holo : perPlayer.values()) {
            TextDisplay display = holo.shown().remove(event.getPlayer().getUniqueId());
            if (display != null) display.remove();
        }
    }
}
