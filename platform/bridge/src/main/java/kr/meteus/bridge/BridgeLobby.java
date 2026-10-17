package kr.meteus.bridge;

import com.google.gson.Gson;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.stats.Leaderboards;
import kr.meteus.core.world.Npcs;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.entity.Player;

/**
 * The Bridge lobby (the pack's tblobby) from content/bridge/lobby.json: 1v1 / 2v2 / 4v4 NPCs open the
 * arena choice, one NPC goes back to the main lobby, one starts the infinite parkour; top-10 kills and
 * wins holograms refresh every minute.
 */
final class BridgeLobby {
    record Npc(String id, double x, double y, double z, float yaw, String title, String subtitle, Map<String, String> action, Npcs.Skin skin) {}

    record Board(String id, String board, double x, double y, double z, String title) {}

    private record Json(String world, List<Npc> npcs, List<Board> boards) {}

    private static final int TOP = 10;

    private final MeteusBridge plugin;
    private final MeteusCore core = MeteusCore.get();
    final World world;
    private Json content;

    BridgeLobby(MeteusBridge plugin, World world) {
        this.plugin = plugin;
        this.world = world;
    }

    void start() {
        Path file = Path.of(System.getProperty("meteus.content", "content"), "bridge", "lobby.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            content = new Gson().fromJson(reader, Json.class);
        } catch (Exception e) {
            plugin.getLogger().warning("No Bridge lobby content: " + e);
            return;
        }
        var text = core.text();
        for (Npc npc : content.npcs()) {
            Location at = new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), 0f);
            core.npcs().spawn("tb:" + npc.id(), at, text.parse(npc.title()), text.parse(npc.subtitle()), npc.skin(), p -> act(p, npc.action()));
        }
        Bukkit.getScheduler().runTaskTimer(plugin, this::refresh, 20L, 20L * 60);
        Bukkit.getScheduler().runTaskTimer(plugin, this::npcCounts, 40L, 40L);
    }

    private void act(Player p, Map<String, String> action) {
        switch (action.get("type")) {
            case "mode" -> plugin.games().openArenas(p, action.get("mode"));
            case "lobby" -> core.link().transfer(p, "lobby");
            case "parkour" -> core.parkours().startEndless(p, action.get("area"));
            default -> { }
        }
    }

    private void npcCounts() {
        for (Npc npc : content.npcs()) {
            if (!"mode".equals(npc.action().get("type"))) continue;
            core.npcs().title("tb:" + npc.id(), core.text().parse(npc.title())
                .append(plugin.msg("lobby.npc-count", Messages.arg("count", plugin.games().players(npc.action().get("mode"))))));
        }
    }

    private void refresh() {
        for (Board board : content.boards()) {
            Leaderboards.Board def = core.leaderboards().boards("bridge").stream().filter(b -> b.id().equals(board.board())).findFirst().orElse(null);
            if (def == null) continue;
            core.leaderboards().top(def).thenAccept(top -> Bukkit.getScheduler().runTask(plugin, () -> {
                List<Component> lines = new ArrayList<>();
                lines.add(core.text().parse(board.title()));
                lines.add(Component.empty());
                for (int i = 0; i < TOP; i++) {
                    lines.add(i < top.size()
                        ? plugin.msg("lobby.board-line", Messages.arg("place", i + 1), Messages.arg("name", top.get(i).name()),
                            Messages.arg("n", String.format("%,d", top.get(i).value())))
                        : plugin.msg("lobby.board-empty", Messages.arg("place", i + 1)));
                }
                core.holograms().spawn("tb:" + board.id(), new Location(world, board.x(), board.y(), board.z()), lines);
            }));
        }
    }

    Location spawn() {
        return plugin.content().settings.lobbySpawn().at(world);
    }

    void send(Player p) {
        p.setGameMode(GameMode.ADVENTURE);
        p.getInventory().clear();
        p.getEquipment().clear();
        p.clearActivePotionEffects();
        var max = p.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(20.0);
        p.setHealth(20.0);
        p.setFoodLevel(20);
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setLevel(0);
        p.setExp(0);
        p.setAllowFlight(false);
        p.teleport(spawn());
        p.getInventory().setItem(0, Items.named(Material.COMPASS, plugin.msg("item.play"), "play"));
        p.getInventory().setItem(4, Items.named(Material.CHEST, plugin.msg("item.cosmetics"), "cosmetics"));
        p.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.lobby"), "lobby"));
        p.getInventory().setHeldItemSlot(0);
    }
}
