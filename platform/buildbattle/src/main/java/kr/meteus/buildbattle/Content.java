package kr.meteus.buildbattle;

import com.google.gson.Gson;
import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.LocalDate;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import org.bukkit.Location;
import org.bukkit.World;

/** content/buildbattle: settings, themes, arenas and the plot options (converted from the pack's BuildBattle). */
final class Content {
    record Loc(String world, double x, double y, double z, float yaw, float pitch) {
        Location at(World w) {
            return new Location(w, x, y, z, yaw, pitch);
        }
    }

    record Theme(String ko, String en) {}

    record GtbThemes(List<Theme> easy, List<Theme> medium, List<Theme> hard) {
        List<Theme> of(int difficulty) {
            return switch (difficulty) {
                case 1 -> easy;
                case 2 -> medium;
                default -> hard;
            };
        }
    }

    record Themes(List<Theme> classic, List<Theme> teams, GtbThemes gtb, Map<String, List<Theme>> holidays, List<String> blacklist) {}

    record FloorNpc(double x, double y, double z, float yaw) {}

    record Arena(String id, String name, String type, String world, int minPlayers, int maxPlayers, Loc waiting, List<List<int[]>> plots,
                 List<FloorNpc> floorNpcs) {
        boolean gtb() {
            return type.equals("gtb");
        }

        int teamSize() {
            return type.equals("team") ? 2 : 1;
        }
    }

    record ClassicTimers(int lobby, int themeVote, int build, int plotVote) {}

    record GtbTimers(int lobby, int themeSelect, int build, int delay, int shortener, int allGuessed) {}

    record Timers(ClassicTimers classic, ClassicTimers team, GtbTimers gtb) {}

    record Spawn(double x, double y, double z, float yaw, float pitch) {}

    record Settings(String lobbyWorld, Spawn lobbySpawn, Timers timers, int endTime, int gtbEndTime, boolean fireworks, String defaultFloor,
                    int particleAmount, int maxParticles, int particleRefreshTicks, int mobsPerPlot, List<Integer> buildTimeNotices,
                    List<Integer> guessingPoints, List<String> blacklistedItems, List<String> blacklistedFloors, List<String> commandsAllowedInGame) {}

    record BiomeOption(String biome, String name, String icon, boolean vip) {}

    record ParticleOption(String particle, String name, String icon, boolean vip) {}

    record Head(String name, String texture) {}

    record HeadMenu(String id, String name, List<Head> heads) {}

    record Vote(int points, String icon, String name) {}

    record Options(List<BiomeOption> biomes, List<ParticleOption> particles, List<HeadMenu> heads, List<Vote> votes) {}

    final Settings settings;
    final Themes themes;
    final Options options;
    final Map<String, Arena> arenas = new LinkedHashMap<>();

    Content() throws IOException {
        Path root = Path.of(System.getProperty("meteus.content", "content"), "buildbattle");
        Gson gson = new Gson();
        settings = read(gson, root.resolve("buildbattle.json"), Settings.class);
        themes = read(gson, root.resolve("themes.json"), Themes.class);
        options = read(gson, root.resolve("options.json"), Options.class);
        try (Stream<Path> s = Files.list(root.resolve("arenas"))) {
            for (Path p : new ArrayList<>(s.filter(f -> f.toString().endsWith(".json")).sorted().toList())) {
                Arena a = read(gson, p, Arena.class);
                arenas.put(a.id(), a);
            }
        }
    }

    List<Arena> arenas(String type) {
        return arenas.values().stream().filter(a -> a.type().equals(type)).toList();
    }

    /** BuildBattle's holidays (solo and teams): Valentine's 10-18 Feb, April Fools 28 Mar-5 Apr, Halloween 27 Oct-4 Nov, Christmas 21-29 Dec. */
    static String holiday(LocalDate d) {
        int m = d.getMonthValue(), day = d.getDayOfMonth();
        if (m == 2 && day >= 10 && day <= 18) return "Valentines-Day";
        if (m == 3 && day >= 28 || m == 4 && day <= 5) return "April-Fools";
        if (m == 10 && day >= 27 || m == 11 && day <= 4) return "Halloween";
        if (m == 12 && day >= 21 && day <= 29) return "Christmas";
        return null;
    }

    List<Theme> classicThemes(String type) {
        String holiday = holiday(LocalDate.now(java.time.ZoneId.of("Asia/Seoul")));
        if (holiday != null && themes.holidays() != null && themes.holidays().containsKey(holiday)) return themes.holidays().get(holiday);
        return type.equals("team") ? themes.teams() : themes.classic();
    }

    private static <T> T read(Gson gson, Path p, Class<T> type) throws IOException {
        try (Reader r = Files.newBufferedReader(p, StandardCharsets.UTF_8)) {
            return gson.fromJson(r, type);
        }
    }
}
