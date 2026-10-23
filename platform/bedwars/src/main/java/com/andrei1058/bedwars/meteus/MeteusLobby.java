package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.arena.Arena;
import com.google.gson.Gson;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.stats.Leaderboards;
import kr.meteus.core.world.Npcs;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;

/**
 * METEUS: the BedWars lobby (the pack's bwlobby) from content/bedwars/lobby.json: the mode NPCs open a
 * map choice built from the loaded arenas (so the menu always matches the arenas: D17), the quests
 * NPC the quest screen, one NPC goes back to the main lobby; the three top-10 holograms show the
 * network's BedWars boards, refreshed every minute.
 */
public final class MeteusLobby {
    record Npc(String id, double x, double y, double z, float yaw, String title, String subtitle, Map<String, String> action, Npcs.Skin skin) {}

    record Board(String id, String board, double x, double y, double z, String title) {}

    private record Json(String world, List<Npc> npcs, List<Board> boards) {}

    private static final int TOP = 10;

    private final Plugin plugin;
    private final MeteusCore core = MeteusCore.get();
    private Json content;

    public MeteusLobby(Plugin plugin) {
        this.plugin = plugin;
    }

    public void start() {
        Path file = Path.of(System.getProperty("meteus.content", "content"), "bedwars", "lobby.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            content = new Gson().fromJson(reader, Json.class);
        } catch (Exception e) {
            plugin.getLogger().warning("No BedWars lobby content: " + e);
            return;
        }
        World world = Bukkit.getWorld(content.world());
        if (world == null) {
            plugin.getLogger().warning("BedWars lobby world " + content.world() + " is not loaded");
            return;
        }
        var text = core.text();
        core.parkours().decorate(world);
        core.parkours().afterLeave(p -> {
            if (p.getWorld().equals(world) && Arena.getArenaByPlayer(p) == null) Arena.sendLobbyCommandItems(p);
        });
        for (Npc npc : content.npcs()) {
            Location at = new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), 0f);
            core.npcs().spawn("bw:" + npc.id(), at, text.parse(npc.title()), text.parse(npc.subtitle()), npc.skin(), p -> act(p, npc.action()));
        }
        Bukkit.getScheduler().runTaskTimer(plugin, () -> refresh(world), 20L, 20L * 60);
        Bukkit.getScheduler().runTaskTimer(plugin, this::npcCounts, 40L, 40L);
    }

    private void act(Player player, Map<String, String> action) {
        switch (action.get("type")) {
            case "group" -> maps(player, action.get("group"));
            case "quests" -> core.quests().open(player, "bedwars");
            case "lobby" -> core.link().transfer(player, "lobby");
            default -> { }
        }
    }

    /** Live player count under each mode NPC. */
    private void npcCounts() {
        var text = core.text();
        for (Npc npc : content.npcs()) {
            if (!"group".equals(npc.action().get("type"))) continue;
            String group = npc.action().get("group");
            int players = Arena.getArenas().stream().filter(a -> a.getGroup().equalsIgnoreCase(group)).mapToInt(a -> a.getPlayers().size()).sum();
            core.npcs().title("bw:" + npc.id(), text.parse(npc.title()).append(Meteus.msg("lobby.npc-count", Messages.arg("count", players))));
        }
    }

    private void refresh(World world) {
        for (Board board : content.boards()) {
            Leaderboards.Board def = core.leaderboards().boards("bedwars").stream().filter(b -> b.id().equals(board.board())).findFirst().orElse(null);
            if (def == null) continue;
            core.leaderboards().top(def).thenAccept(top -> Bukkit.getScheduler().runTask(plugin, () -> {
                List<Component> lines = new ArrayList<>();
                lines.add(core.text().parse(board.title()));
                lines.add(Component.empty());
                for (int i = 0; i < TOP; i++) {
                    if (i < top.size()) {
                        lines.add(Meteus.msg("lobby.board-line", Messages.arg("place", i + 1), Messages.arg("name", top.get(i).name()),
                            Messages.arg("value", String.format("%,d", top.get(i).value()))));
                    } else {
                        lines.add(Meteus.msg("lobby.board-empty", Messages.arg("place", i + 1)));
                    }
                }
                core.holograms().spawn("bw:" + board.id(), new Location(world, board.x(), board.y(), board.z()), lines);
            }));
        }
    }

    /** Map choice of a mode: every arena of the group with its state; quick join takes the fullest open one. */
    public void maps(Player player, String group) {
        List<IArena> arenas = new ArrayList<>(Arena.getArenas().stream().filter(a -> a.getGroup().equalsIgnoreCase(group)).toList());
        arenas.sort(Comparator.comparing(IArena::getDisplayName));
        var dialog = core.menus().dialog(Meteus.msg("lobby.maps.title", Messages.arg("mode", group)))
            .text(Meteus.msg("lobby.maps.body")).columns(2);
        dialog.button(Meteus.msg("lobby.maps.quick"), Meteus.msg("lobby.maps.quick.tip"), 150, (p, r) -> {
            if (!Arena.joinRandomFromGroup(p, group)) p.sendMessage(Meteus.msg("lobby.maps.none"));
        });
        for (IArena arena : arenas) {
            String state = switch (arena.getStatus()) {
                case waiting -> "waiting";
                case starting -> "starting";
                default -> "playing";
            };
            dialog.button(Meteus.msg("lobby.maps.entry." + state, Messages.arg("map", arena.getDisplayName()),
                    Messages.arg("count", arena.getPlayers().size()), Messages.arg("max", arena.getMaxPlayers())),
                null, 150, (p, r) -> {
                    if (arena.getStatus() == GameState.waiting || arena.getStatus() == GameState.starting) arena.addPlayer(p, false);
                    else if (arena.isAllowSpectate()) arena.addSpectator(p, false, null);
                    else p.sendMessage(Meteus.msg("lobby.maps.running"));
                });
        }
        dialog.exit(Meteus.msg("lobby.close")).open(player);
    }
}
