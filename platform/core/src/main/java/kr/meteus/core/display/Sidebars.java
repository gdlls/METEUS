package kr.meteus.core.display;

import io.papermc.paper.adventure.PaperAdventure;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Function;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.ProfileChangeEvent;
import net.kyori.adventure.text.Component;
import net.minecraft.network.chat.numbers.BlankFormat;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ClientboundResetScorePacket;
import net.minecraft.network.protocol.game.ClientboundSetDisplayObjectivePacket;
import net.minecraft.network.protocol.game.ClientboundSetObjectivePacket;
import net.minecraft.network.protocol.game.ClientboundSetScorePacket;
import net.minecraft.world.scores.DisplaySlot;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.Scoreboard;
import net.minecraft.world.scores.criteria.ObjectiveCriteria;
import org.bukkit.Bukkit;
import org.bukkit.craftbukkit.entity.CraftPlayer;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;

/**
 * Per-player sidebars sent as packets (no per-player Bukkit scoreboard, so the shared scoreboard keeps
 * the name tag teams for everyone). Lines are numbered entries with a blank number format; only
 * changed lines are resent, at most 4 times a second.
 *
 * <p>Modules supply the content: {@link #provider(Function)} sets what every player sees (the
 * highest-priority module wins by registering last); the core shows a default PvP-style board.</p>
 */
public final class Sidebars implements Listener {
    /** A sidebar's title and lines (at most 15). */
    public record Board(Component title, List<Component> lines) {}

    private static final String OBJECTIVE = "meteus";
    private static final Scoreboard DETACHED = new Scoreboard();

    private final MeteusCore core;
    private final Map<UUID, Board> shown = new ConcurrentHashMap<>();
    private volatile Function<Player, Board> provider;
    /** Providers of games sharing a server (arcade): the first whose owner test accepts the player. */
    private final List<Map.Entry<java.util.function.Predicate<Player>, Function<Player, Board>>> owned =
        new java.util.concurrent.CopyOnWriteArrayList<>();

    public Sidebars(MeteusCore core) {
        this.core = core;
        this.provider = new DefaultBoard(core);
        task = Bukkit.getScheduler().runTaskTimer(core, this::refreshAll, 5L, 5L);
    }

    private org.bukkit.scheduler.BukkitTask task;

    /**
     * Turns the network sidebar off on this server for good: a game module that draws its own
     * scoreboard (the PvP plugin) calls this, so two sidebars do not fight over the display slot.
     */
    public void disable() {
        if (task == null) return;
        task.cancel();
        task = null;
        for (Player player : Bukkit.getOnlinePlayers()) hide(player);
    }

    /** Replaces the content provider (a game module registers its own on enable). */
    public void provider(Function<Player, Board> provider) {
        this.provider = Objects.requireNonNull(provider);
    }

    /** A provider for the players {@code owner} accepts (several games on one server); others get the main one. */
    public void provider(java.util.function.Predicate<Player> owner, Function<Player, Board> provider) {
        owned.add(Map.entry(Objects.requireNonNull(owner), Objects.requireNonNull(provider)));
    }

    private Function<Player, Board> providerFor(Player player) {
        for (var e : owned) if (e.getKey().test(player)) return e.getValue();
        return provider;
    }

    private void refreshAll() {
        var online = Bukkit.getOnlinePlayers();
        if (online.isEmpty()) return;
        for (Player player : online) {
            boolean wants = core.profiles().find(player.getUniqueId())
                .map(p -> p.settings().flag(PlayerSettings.Key.SCOREBOARD)).orElse(false);
            if (!wants) {
                hide(player);
                continue;
            }
            Board board;
            try {
                board = providerFor(player).apply(player);
            } catch (RuntimeException e) {
                core.getLogger().warning("sidebar provider failed for " + player.getName() + ": " + e);
                continue;
            }
            if (board == null) hide(player);
            else show(player, board);
        }
    }

    private void show(Player player, Board board) {
        Board previous = shown.get(player.getUniqueId());
        List<Packet<?>> packets = new ArrayList<>();
        List<Component> lines = board.lines().size() > 15 ? board.lines().subList(0, 15) : board.lines();
        if (previous == null) {
            Objective objective = objective(board.title());
            packets.add(new ClientboundSetObjectivePacket(objective, ClientboundSetObjectivePacket.METHOD_ADD));
            packets.add(new ClientboundSetDisplayObjectivePacket(DisplaySlot.SIDEBAR, objective));
        } else if (!previous.title().equals(board.title())) {
            packets.add(new ClientboundSetObjectivePacket(objective(board.title()), ClientboundSetObjectivePacket.METHOD_CHANGE));
        }
        int count = lines.size();
        for (int i = 0; i < count; i++) {
            Component line = lines.get(i);
            boolean same = previous != null && previous.lines().size() == count && previous.lines().get(i).equals(line);
            if (same) continue;
            // Higher score = higher line; the entry names are invisible ids.
            packets.add(new ClientboundSetScorePacket("l" + i, OBJECTIVE, count - i,
                Optional.of(PaperAdventure.asVanilla(line)), Optional.empty()));
        }
        if (previous != null) {
            for (int i = count; i < Math.min(previous.lines().size(), 15); i++) packets.add(new ClientboundResetScorePacket("l" + i, OBJECTIVE));
        }
        if (packets.isEmpty()) return;
        var connection = ((CraftPlayer) player).getHandle().connection;
        packets.forEach(connection::send);
        shown.put(player.getUniqueId(), new Board(board.title(), List.copyOf(lines)));
    }

    /** Removes the sidebar from the player's screen. */
    public void hide(Player player) {
        if (shown.remove(player.getUniqueId()) == null) return;
        ((CraftPlayer) player).getHandle().connection.send(
            new ClientboundSetObjectivePacket(objective(Component.empty()), ClientboundSetObjectivePacket.METHOD_REMOVE));
    }

    private static Objective objective(Component title) {
        return new Objective(DETACHED, OBJECTIVE, ObjectiveCriteria.DUMMY, PaperAdventure.asVanilla(title),
            ObjectiveCriteria.RenderType.INTEGER, false, BlankFormat.INSTANCE);
    }

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (event.join()) shown.remove(event.player().getUniqueId()); // a fresh client has no objective yet
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        shown.remove(event.getPlayer().getUniqueId());
    }
}
