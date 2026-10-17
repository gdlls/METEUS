package kr.meteus.tntrun;

import com.google.gson.Gson;
import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import org.bukkit.Location;
import org.bukkit.World;

/** content/tntrun: settings and arenas (converted from the pack's ajTNTRun). */
final class Content {
    record Loc(double x, double y, double z, float yaw, float pitch) {
        Location at(World w) {
            return new Location(w, x, y, z, yaw, pitch);
        }
    }

    record Sound(String sound, float pitch) {}

    record Arena(String id, String name, String world, int maxPlayers, Loc start, Loc waiting, List<int[]> box) {
        int minX() { return Math.min(box.get(0)[0], box.get(1)[0]); }
        int maxX() { return Math.max(box.get(0)[0], box.get(1)[0]); }
        int minY() { return Math.min(box.get(0)[1], box.get(1)[1]); }
        int maxY() { return Math.max(box.get(0)[1], box.get(1)[1]); }
        int minZ() { return Math.min(box.get(0)[2], box.get(1)[2]); }
        int maxZ() { return Math.max(box.get(0)[2], box.get(1)[2]); }

        /** ajTNTRun's bounds: strictly inside the box. */
        boolean inside(Location l) {
            int x = l.getBlockX(), y = l.getBlockY(), z = l.getBlockZ();
            return x > minX() && x < maxX() && y > minY() && y < maxY() && z > minZ() && z < maxZ();
        }
    }

    record Settings(String lobbyWorld, Loc lobbySpawn, int minPlayers, int lobbyCountdown, int plateCountdown, int endDuration, int blockFallDelay,
                    int airEliminateTime, boolean blockPvp, Sound countdownSound, Sound startSound, List<String> commandsAllowedInGame) {}

    final Settings settings;
    final Map<String, Arena> arenas = new LinkedHashMap<>();

    Content() throws IOException {
        Path root = Path.of(System.getProperty("meteus.content", "content"), "tntrun");
        Gson gson = new Gson();
        settings = read(gson, root.resolve("tntrun.json"), Settings.class);
        try (Stream<Path> s = Files.list(root.resolve("arenas"))) {
            for (Path p : new ArrayList<>(s.filter(f -> f.toString().endsWith(".json")).sorted().toList())) {
                Arena a = read(gson, p, Arena.class);
                arenas.put(a.id(), a);
            }
        }
    }

    private static <T> T read(Gson gson, Path p, Class<T> type) throws IOException {
        try (Reader r = Files.newBufferedReader(p, StandardCharsets.UTF_8)) {
            return gson.fromJson(r, type);
        }
    }
}
