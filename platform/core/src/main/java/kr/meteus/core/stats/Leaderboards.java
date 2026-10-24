package kr.meteus.core.stats;

import io.papermc.paper.registry.data.dialog.input.DialogInput;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.rank.Tier;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.object.ObjectContents;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/**
 * Leaderboards for every game (screenshots 3, 4, 7): the top 10 with heads, names, tiers and values,
 * the viewer's own place, a name search and ◀ ▶ between boards. Tops are cached for 60 seconds.
 * Modules register their boards; the lobby shows them all.
 */
public final class Leaderboards {
    /** {@code stat} null = the rating board of {@code mode} (shown with tiers). */
    public record Board(String id, String game, String title, String mode, String stat, String unit) {
        boolean rating() {
            return stat == null && !parkour();
        }

        /** Best course times (lower is better), mode "parkour:<course>". */
        boolean parkour() {
            return mode.startsWith("parkour:");
        }

        String course() {
            return mode.substring("parkour:".length());
        }
    }

    private record Cached(long at, List<StatsRepository.Entry> top) {}

    private static final long CACHE_MS = 60_000;
    private static final int SIZE = 10;

    private final MeteusCore core;
    private final Map<String, Board> boards = new LinkedHashMap<>();
    private final Map<String, Cached> cache = new ConcurrentHashMap<>();

    private record Json(List<Board> boards) {}

    /** Reads content/leaderboards.json (every server knows every game's boards; the lobby shows them all). */
    private final kr.meteus.common.data.ParkourRepository parkour;

    public Leaderboards(MeteusCore core, kr.meteus.common.data.ParkourRepository parkour) throws java.io.IOException {
        this.core = core;
        this.parkour = parkour;
        java.nio.file.Path file = java.nio.file.Path.of(System.getProperty("meteus.content", "content"), "leaderboards.json");
        try (var reader = java.nio.file.Files.newBufferedReader(file, java.nio.charset.StandardCharsets.UTF_8)) {
            for (Board b : new com.google.gson.Gson().fromJson(reader, Json.class).boards()) {
                register(new Board(b.id(), b.game(), b.title(), b.mode(), b.stat(), b.unit() == null ? "" : b.unit()));
            }
        }
    }

    private volatile String home = "";

    /** The game whose boards come first on this server (/ranking). */
    public void home(String game) {
        this.home = game;
    }

    /** Every board, this server's game first. */
    public synchronized List<Board> ordered() {
        List<Board> list = new ArrayList<>(boards(home));
        boards.values().stream().filter(b -> !b.game().equals(home)).forEach(list::add);
        return list;
    }

    public synchronized void register(Board board) {
        boards.put(board.id(), board);
    }

    public synchronized List<Board> boards() {
        return List.copyOf(boards.values());
    }

    public synchronized List<Board> boards(String game) {
        return boards.values().stream().filter(b -> b.game().equals(game)).toList();
    }

    public CompletableFuture<List<StatsRepository.Entry>> top(Board board) {
        Cached cached = cache.get(board.id());
        if (cached != null && System.currentTimeMillis() - cached.at() < CACHE_MS) return CompletableFuture.completedFuture(cached.top());
        var stats = core.stats();
        var query = board.parkour() ? parkour.top(board.course(), SIZE)
            : board.rating() ? stats.topRatings(board.mode(), SIZE) : stats.topCounters(board.mode(), board.stat(), SIZE);
        return query.thenApply(top -> {
            cache.put(board.id(), new Cached(System.currentTimeMillis(), top));
            return top;
        });
    }

    /** Opens {@code list.get(index)}; {@code search} (a name or null) adds that player's line. */
    public void open(Player player, List<Board> list, int index, String search) {
        if (list.isEmpty()) return;
        Board board = list.get(Math.floorMod(index, list.size()));
        CompletableFuture<List<StatsRepository.Entry>> topFuture = top(board);
        CompletableFuture<Optional<StatsRepository.Standing>> mineFuture = standing(board, player.getUniqueId(), null);
        CompletableFuture<Optional<StatsRepository.Standing>> foundFuture = search == null || search.isBlank()
            ? CompletableFuture.completedFuture(Optional.empty()) : standing(board, null, search.strip());
        CompletableFuture.allOf(topFuture, mineFuture, foundFuture).thenAccept(v -> {
            List<StatsRepository.Entry> top = topFuture.join();
            Optional<StatsRepository.Standing> me = mineFuture.join();
            Optional<StatsRepository.Standing> other = foundFuture.join();
            Bukkit.getScheduler().runTask(core, () -> {
                if (player.isOnline()) show(player, list, Math.floorMod(index, list.size()), board, top, me, search, other);
            });
        }).exceptionally(error -> {
            core.getLogger().log(java.util.logging.Level.WARNING, "Failed to load leaderboard " + board.id() + " for " + player.getName(), error);
            player.sendMessage(core.text().get("common.storage-unavailable"));
            return null;
        });
    }

    private CompletableFuture<Optional<StatsRepository.Standing>> standing(Board board, java.util.UUID uuid, String name) {
        return board.parkour() ? parkour.standing(uuid, name, board.course()) : core.stats().standing(uuid, name, board.mode(), board.stat());
    }

    private void show(Player player, List<Board> list, int index, Board board, List<StatsRepository.Entry> top,
                      Optional<StatsRepository.Standing> me, String search, Optional<StatsRepository.Standing> found) {
        var text = core.text();
        var dialog = core.menus().dialog(text.get("leaderboard.title"))
            .text(text.get("leaderboard.board", Messages.arg("board", board.title()), Messages.arg("index", index + 1), Messages.arg("count", list.size())));
        if (top.isEmpty()) dialog.text(text.get("leaderboard.empty"));
        List<Component> lines = new ArrayList<>();
        for (int i = 0; i < top.size(); i++) lines.add(line(i + 1, top.get(i).uuid(), top.get(i).name(), top.get(i).value(), board));
        if (!lines.isEmpty()) dialog.text(Component.join(net.kyori.adventure.text.JoinConfiguration.newlines(), lines));
        dialog.text(me.map(s -> text.get("leaderboard.mine", Messages.arg("line", line(s.place(), s.uuid(), s.name(), s.value(), board))))
            .orElse(text.get("leaderboard.unranked")));
        if (search != null && !search.isBlank()) {
            dialog.text(found.map(s -> text.get("leaderboard.found", Messages.arg("line", line(s.place(), s.uuid(), s.name(), s.value(), board))))
                .orElse(text.get("leaderboard.not-found", Messages.arg("name", search.strip()))));
        }
        Board prev = list.get(Math.floorMod(index - 1, list.size()));
        Board next = list.get(Math.floorMod(index + 1, list.size()));
        dialog.input(DialogInput.text("search", text.get("leaderboard.search")).maxLength(16).build())
            .columns(3)
            .button(text.get("leaderboard.prev", Messages.arg("board", prev.title())), null, 100, (p, r) -> open(p, list, index - 1, null))
            .button(text.get("leaderboard.find"), null, 100, (p, r) -> open(p, list, index, r.getText("search")))
            .button(text.get("leaderboard.next", Messages.arg("board", next.title())), null, 100, (p, r) -> open(p, list, index + 1, null))
            .exit(text.get("leaderboard.close"))
            .open(player);
    }

    /** "[head] 1. name  TIER 1234" (the head shows on 1.21.9+ clients). */
    private Component line(int place, java.util.UUID uuid, String name, long value, Board board) {
        Component head = Component.object(ObjectContents.playerHead().id(uuid).name(name).build());
        String color = place == 1 ? "<gold>" : place == 2 ? "<white>" : place == 3 ? "<#CD7F32>" : "<gray>";
        String tier = board.rating() ? Tier.of((int) value).label() + " " : "";
        return head.append(core.text().parse(" " + color + "<bold>" + place + ".</bold> <white><name></white> " + tier + "<yellow><value></yellow><gray><unit>",
            Messages.arg("name", name), Messages.arg("value", board.parkour() ? String.format(java.util.Locale.ROOT, "%d.%03d", value / 1000, value % 1000)
                : String.format("%,d", value)), Messages.arg("unit", board.parkour() ? "초" : board.unit())));
    }
}
