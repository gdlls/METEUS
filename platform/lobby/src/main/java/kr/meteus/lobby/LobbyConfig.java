package kr.meteus.lobby;

import com.google.gson.Gson;
import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

/** content/lobby/lobby.json (made by tools/content-import/convert_lobby.py). */
record LobbyConfig(
    String world,
    Point spawn,
    double voidY,
    Launchpad launchpad,
    DoubleJump doubleJump,
    int hiderCooldownSeconds,
    boolean firstJoinFirework,
    List<Npc> npcs,
    List<Hologram> holograms
) {
    record Point(double x, double y, double z, float yaw, float pitch) {}

    record Launchpad(double power, double powerY, String top, String bottom) {}

    record DoubleJump(double power, double powerY, int cooldownSeconds) {}

    record Skin(String value, String signature) {}

    record Npc(String id, double x, double y, double z, float yaw, float pitch, String title, String subtitle,
               Skin skin, Map<String, String> action) {}

    record Hologram(String id, double x, double y, double z, List<String> lines, boolean perPlayer) {}

    static LobbyConfig load(Path contentDir) throws IOException {
        try (Reader reader = Files.newBufferedReader(contentDir.resolve("lobby").resolve("lobby.json"), StandardCharsets.UTF_8)) {
            return new Gson().fromJson(reader, LobbyConfig.class);
        }
    }
}
