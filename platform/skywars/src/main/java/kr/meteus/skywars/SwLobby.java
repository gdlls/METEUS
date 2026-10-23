package kr.meteus.skywars;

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
 * The SkyWars lobby (the pack's swlobby7) from content/skywars/lobby.json: the solo and team NPCs open
 * the map choice, the cosmetics NPC the cosmetics, one NPC goes back to the main lobby; three top-10
 * holograms (kills, level, wins) refresh every minute. Players here get the lobby hotbar.
 */
final class SwLobby {
    record Npc(String id, double x, double y, double z, float yaw, String title, String subtitle, Map<String, String> action, Npcs.Skin skin) {}

    record Board(String id, String board, double x, double y, double z, String title) {}

    private record Json(String world, List<Npc> npcs, List<Board> boards) {}

    private static final int TOP = 10;

    private final MeteusSkyWars plugin;
    private final MeteusCore core = MeteusCore.get();
    final World world;
    private Json content;

    SwLobby(MeteusSkyWars plugin, World world) {
        this.plugin = plugin;
        this.world = world;
    }

    void start() {
        Path file = Path.of(System.getProperty("meteus.content", "content"), "skywars", "lobby.json");
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            content = new Gson().fromJson(reader, Json.class);
        } catch (Exception e) {
            plugin.getLogger().warning("No SkyWars lobby content: " + e);
            return;
        }
        var text = core.text();
        core.parkours().afterLeave(p -> {
            if (p.getWorld().equals(world) && plugin.games().of(p).isEmpty()) {
                p.getInventory().setItem(0, Items.named(Material.COMPASS, plugin.msg("item.play"), "play"));
                p.getInventory().setItem(4, Items.named(Material.CHEST, plugin.msg("item.cosmetics"), "cosmetics"));
                p.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.lobby"), "lobby"));
            }
        });
        for (Npc npc : content.npcs()) {
            Location at = new Location(world, npc.x(), npc.y(), npc.z(), npc.yaw(), 0f);
            core.npcs().spawn("sw:" + npc.id(), at, text.parse(npc.title()), text.parse(npc.subtitle()), npc.skin(), p -> act(p, npc.action()));
        }
        Bukkit.getScheduler().runTaskTimer(plugin, this::refresh, 20L, 20L * 60);
        Bukkit.getScheduler().runTaskTimer(plugin, this::npcCounts, 40L, 40L);
    }

    private void act(Player player, Map<String, String> action) {
        switch (action.get("type")) {
            case "mode" -> plugin.games().openMaps(player, action.get("mode"));
            case "cosmetics" -> core.cosmetics().open(player);
            case "lobby" -> core.link().transfer(player, "lobby");
            default -> { }
        }
    }

    private void npcCounts() {
        var text = core.text();
        for (Npc npc : content.npcs()) {
            if (!"mode".equals(npc.action().get("type"))) continue;
            core.npcs().title("sw:" + npc.id(), text.parse(npc.title())
                .append(plugin.msg("lobby.npc-count", Messages.arg("count", plugin.games().players(npc.action().get("mode"))))));
        }
    }

    private void refresh() {
        for (Board board : content.boards()) {
            Leaderboards.Board def = core.leaderboards().boards("skywars").stream().filter(b -> b.id().equals(board.board())).findFirst().orElse(null);
            if (def == null) continue;
            boolean level = def.stat() != null && def.stat().equals("xp");
            core.leaderboards().top(def).thenAccept(top -> Bukkit.getScheduler().runTask(plugin, () -> {
                List<Component> lines = new ArrayList<>();
                lines.add(core.text().parse(board.title()));
                lines.add(Component.empty());
                for (int i = 0; i < TOP; i++) {
                    if (i < top.size()) {
                        long value = top.get(i).value();
                        String shown = level ? "Lv." + kr.meteus.core.cosmetic.Cosmetics.skyWarsLevel(value) : String.format("%,d", value);
                        lines.add(plugin.msg("lobby.board-line", Messages.arg("place", i + 1), Messages.arg("name", top.get(i).name()),
                            Messages.arg("n", shown)));
                    } else {
                        lines.add(plugin.msg("lobby.board-empty", Messages.arg("place", i + 1)));
                    }
                }
                core.holograms().spawn("sw:" + board.id(), new Location(world, board.x(), board.y(), board.z()), lines);
            }));
        }
    }

    Location spawn() {
        double[] s = plugin.content().settings.lobbySpawn();
        if (s == null || s.length < 5) return world.getSpawnLocation().add(0.5, 0, 0.5);
        return new Location(world, s[0], s[1], s[2], (float) s[3], (float) s[4]);
    }

    /** To the lobby spawn with a clean state and the lobby hotbar. */
    void send(Player player) {
        player.setGameMode(GameMode.ADVENTURE);
        player.getInventory().clear();
        player.getEquipment().clear();
        player.clearActivePotionEffects();
        var max = player.getAttribute(Attribute.MAX_HEALTH);
        if (max != null) max.setBaseValue(20.0);
        player.setHealth(20.0);
        player.setFoodLevel(20);
        player.setFireTicks(0);
        player.setFallDistance(0);
        player.setLevel(0);
        player.setExp(0);
        player.teleport(spawn());
        player.getInventory().setItem(0, Items.named(Material.COMPASS, plugin.msg("item.play"), "play"));
        player.getInventory().setItem(4, Items.named(Material.CHEST, plugin.msg("item.cosmetics"), "cosmetics"));
        player.getInventory().setItem(8, Items.named(Material.RED_BED, plugin.msg("item.lobby"), "lobby"));
        player.getInventory().setHeldItemSlot(0);
    }
}
