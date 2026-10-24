package kr.meteus.bridge;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ThreadLocalRandom;
import java.util.concurrent.atomic.AtomicInteger;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.entity.Player;

/**
 * Running Bridge matches (a fresh clone per match), joining by size (1v1/2v2/4v4) or arena, the kit and
 * base choices. A party leader brings the party members waiting in the Bridge lobby.
 */
final class Games {
    static final List<String> GROUPS = List.of("1v1", "2v2", "4v4");

    private final MeteusBridge plugin;
    private final List<Game> games = new CopyOnWriteArrayList<>();
    private final Map<UUID, Game> byPlayer = new ConcurrentHashMap<>();
    private final AtomicInteger counter = new AtomicInteger();

    Games(MeteusBridge plugin) {
        this.plugin = plugin;
    }

    List<Game> all() {
        return games;
    }

    Optional<Game> of(Player p) {
        return Optional.ofNullable(byPlayer.get(p.getUniqueId()));
    }

    void track(Player p, Game g) {
        byPlayer.put(p.getUniqueId(), g);
    }

    void untrack(UUID u) {
        byPlayer.remove(u);
    }

    void closed(Game g) {
        games.remove(g);
        byPlayer.values().removeIf(x -> x == g);
    }

    int players(String group) {
        return games.stream().filter(g -> g.arena.group().equals(group)).mapToInt(Game::players).sum();
    }

    int players() {
        return games.stream().mapToInt(Game::players).sum();
    }

    private static boolean open(Game g) {
        return (g.state == Game.State.WAITING || g.state == Game.State.STARTING) && !g.full();
    }

    boolean joinGroup(Player p, String group) {
        if (busy(p)) return false;
        Game game = games.stream().filter(g -> g.arena.group().equals(group) && open(g)).max(Comparator.comparingInt(Game::players)).orElse(null);
        if (game == null) {
            List<Content.Arena> arenas = plugin.content().arenas(group);
            if (arenas.isEmpty()) {
                p.sendMessage(plugin.msg("join.no-arena"));
                return false;
            }
            game = create(arenas.get(ThreadLocalRandom.current().nextInt(arenas.size())));
        }
        return join(p, game);
    }

    boolean joinArena(Player p, String id) {
        if (busy(p)) return false;
        Content.Arena arena = plugin.content().arenas.get(id);
        if (arena == null) {
            p.sendMessage(plugin.msg("join.no-arena"));
            return false;
        }
        Game game = games.stream().filter(g -> g.arena == arena && open(g)).findFirst().orElse(null);
        return join(p, game == null ? create(arena) : game);
    }

    private boolean busy(Player p) {
        if (of(p).isEmpty()) return false;
        p.sendMessage(plugin.msg("join.already"));
        Sounds.deny(p);
        return true;
    }

    private Game create(Content.Arena arena) {
        World world;
        try {
            world = MeteusCore.get().worlds().lease(arena.world(), "tb_" + arena.id().toLowerCase() + "_" + counter.incrementAndGet());
        } catch (RuntimeException e) {
            plugin.getLogger().warning("Bridge map " + arena.world() + " could not be loaded: " + e);
            return null;
        }
        Game g = new Game(plugin, arena, world);
        games.add(g);
        return g;
    }

    private boolean join(Player p, Game game) {
        if (game == null) {
            p.sendMessage(plugin.msg("join.failed"));
            return false;
        }
        MeteusCore.get().leaveActiveGames(p);
        if (!game.join(p)) {
            p.sendMessage(plugin.msg("join.full"));
            return false;
        }
        var party = MeteusCore.get().parties().of(p.getUniqueId()).orElse(null);
        if (party != null && party.isLeader(p.getUniqueId())) {
            for (UUID member : party.members()) {
                Player m = Bukkit.getPlayer(member);
                if (m == null || m.equals(p) || of(m).isPresent() || !plugin.inLobby(m)) continue;
                MeteusCore.get().leaveActiveGames(m);
                if (!game.join(m)) m.sendMessage(plugin.msg("join.party-full"));
            }
        }
        return true;
    }

    void leave(Player p) {
        Game g = byPlayer.get(p.getUniqueId());
        if (g == null) {
            p.sendMessage(plugin.msg("leave.none"));
            return;
        }
        g.leave(p);
        plugin.lobby().send(p);
    }

    // ---- screens ------------------------------------------------------------------------------------

    void openGroups(Player p) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.groups.title")).text(plugin.msg("menu.groups.body")).columns(3);
        for (String group : GROUPS) {
            dialog.button(plugin.msg("menu.groups.entry", Messages.arg("group", group), Messages.arg("count", players(group))), null, 100,
                (pl, r) -> openArenas(pl, group));
        }
        dialog.exit(plugin.msg("menu.close")).open(p);
    }

    void openArenas(Player p, String group) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.arenas.title", Messages.arg("group", group)))
            .text(plugin.msg("menu.arenas.body")).columns(2);
        dialog.button(plugin.msg("menu.arenas.quick"), plugin.msg("menu.arenas.quick.tip"), 150, (pl, r) -> joinGroup(pl, group));
        List<Content.Arena> arenas = new ArrayList<>(plugin.content().arenas(group));
        arenas.sort(Comparator.comparing(Content.Arena::name));
        for (Content.Arena a : arenas) {
            int waiting = games.stream().filter(g -> g.arena == a && open(g)).mapToInt(Game::players).max().orElse(0);
            dialog.button(plugin.msg("menu.arenas.entry", Messages.arg("map", a.name()), Messages.arg("count", waiting), Messages.arg("max", a.slots())),
                null, 150, (pl, r) -> joinArena(pl, a.id()));
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> openGroups(pl)).open(p);
    }

    /** TheBridge's kit menu: free kits, level kits (Bridge level), VIP kits. */
    void openKits(Player p, Game game) {
        int level = plugin.level(p);
        Rank rank = MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank()).orElse(Rank.DEFAULT);
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.kits.title"))
            .text(plugin.msg("menu.kits.body", Messages.arg("level", level))).columns(1);
        for (Content.Kit kit : plugin.content().kits.values()) {
            boolean unlocked = unlocked(kit, level, rank);
            boolean chosen = kit.id().equals(game.kits.get(p.getUniqueId()));
            Component lock = switch (kit.unlock().type()) {
                case "level" -> plugin.msg("menu.kits.need-level", Messages.arg("level", kit.unlock().level()));
                case "rank" -> plugin.msg("menu.kits.need-rank", Messages.styled("rank", Rank.valueOf(kit.unlock().rank()).prefix()));
                default -> Component.empty();
            };
            dialog.button(plugin.msg(chosen ? "menu.kits.chosen" : unlocked ? "menu.kits.entry" : "menu.kits.locked", Messages.arg("kit", kit.name()),
                Messages.arg("lock", lock)), Component.text(kit.description()), 250, (pl, r) -> {
                    if (!unlocked) {
                        pl.sendMessage(plugin.msg("kit.locked", Messages.arg("kit", kit.name()), Messages.arg("lock", lock)));
                        Sounds.deny(pl);
                        return;
                    }
                    if (game.state == Game.State.PLAYING || game.state == Game.State.ENDING) return;
                    game.kits.put(pl.getUniqueId(), kit.id());
                    pl.sendMessage(plugin.msg("kit.chosen", Messages.arg("kit", kit.name())));
                    Sounds.click(pl);
                });
        }
        dialog.exit(plugin.msg("menu.close")).open(p);
    }

    static boolean unlocked(Content.Kit kit, int level, Rank rank) {
        return switch (kit.unlock().type()) {
            case "level" -> level >= kit.unlock().level() || rank.isAtLeast(Rank.VIP);
            case "rank" -> rank.isAtLeast(Rank.valueOf(kit.unlock().rank()));
            default -> true;
        };
    }

    /** TheBridge's base menu: pick a base with room before the start. */
    void openBases(Player p, Game game) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.bases.title")).columns(2);
        for (int i = 0; i < game.arena.bases().size(); i++) {
            final int b = i;
            long count = game.wanted.values().stream().filter(v -> v == b).count();
            boolean mine = Integer.valueOf(b).equals(game.wanted.get(p.getUniqueId()));
            dialog.button(plugin.msg(mine ? "menu.bases.mine" : "menu.bases.entry", Messages.arg("base", Colors.name(game.base(b).color())),
                Messages.arg("count", count), Messages.arg("max", game.arena.teamSize())), null, 150, (pl, r) -> {
                    if (game.state != Game.State.WAITING && game.state != Game.State.STARTING) return;
                    long now = game.wanted.entrySet().stream().filter(e -> e.getValue() == b && !e.getKey().equals(pl.getUniqueId())).count();
                    if (now >= game.arena.teamSize()) {
                        pl.sendMessage(plugin.msg("base.full"));
                        Sounds.deny(pl);
                        return;
                    }
                    game.wanted.put(pl.getUniqueId(), b);
                    pl.sendMessage(plugin.msg("base.chosen", Messages.arg("base", Colors.name(game.base(b).color()))));
                    Sounds.click(pl);
                });
        }
        dialog.exit(plugin.msg("menu.close")).open(p);
    }

    void closeAll() {
        for (Game g : new ArrayList<>(games)) g.close();
    }
}
