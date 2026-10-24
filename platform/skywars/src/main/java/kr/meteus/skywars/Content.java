package kr.meteus.skywars;

import com.google.gson.Gson;
import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.stream.Stream;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Registry;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.inventory.ItemStack;

/** content/skywars: settings, maps, loot tables and kits (converted from the pack's SkyWarsReloaded). */
final class Content {
    record Settings(String lobbyWorld, double[] lobbySpawn, int waitTimer, int pvpTimer, int quickDeathY, double snowballDamage, double eggDamage,
                    int timeAfterMatch, boolean showHealth, int coinsForWin, int coinsForKill, int xpForWin, int xpForKill,
                    Map<String, Integer> modifiers, int tauntCooldown, int maxChestItems, int maxDoubleChestItems, boolean fireworks,
                    boolean kitVoting, boolean spectate, List<String> commandsAllowedInGame) {}

    record Event(int minStart, int maxStart, int length, int chance, boolean repeatable, Integer startingBorderSize,
                 Integer shrinkRepeatDelay, String title) {}

    record MapDef(String id, String displayName, String creator, int teamSize, int minPlayers, List<List<int[]>> teams,
                  int[] spectate, List<int[]> chests, List<int[]> centerChests, Map<String, String> defaults, Map<String, Event> events,
                  boolean friendlyFire) {
        int slots() {
            return teams.size() * teamSize;
        }

        String mode() {
            return teamSize == 1 ? "solo" : "team";
        }
    }

    record Item(String type, Integer amount, Map<String, Integer> enchants, String potion, Integer uses) {
        ItemStack stack() {
            ItemStack stack = new ItemStack(Material.valueOf(type), amount == null ? 1 : amount);
            if (enchants != null) {
                enchants.forEach((name, level) -> {
                    Enchantment e = Registry.ENCHANTMENT.get(NamespacedKey.minecraft(name.toLowerCase(Locale.ROOT)));
                    if (e != null) stack.addUnsafeEnchantment(e, level);
                });
            }
            if (potion != null && stack.getItemMeta() instanceof org.bukkit.inventory.meta.PotionMeta pm) {
                pm.setBasePotionType(org.bukkit.potion.PotionType.valueOf(potion.toUpperCase(Locale.ROOT)));
                stack.setItemMeta(pm);
            }
            if (uses != null && stack.getItemMeta() instanceof org.bukkit.inventory.meta.Damageable dmg) {
                int max = stack.getType().getMaxDurability();
                if (max > 0 && uses > 0 && uses < max) {
                    dmg.setDamage(max - uses);
                    stack.setItemMeta(dmg);
                }
            }
            return stack;
        }
    }

    record Roll(int chance, List<Item> items) {}

    record Loot(List<Roll> rolls) {}

    record Kit(String id, String name, String icon, List<Item> armor, List<Item> items) {}

    final Settings settings;
    final Map<String, MapDef> maps = new LinkedHashMap<>();
    final Map<String, Loot> loot = new LinkedHashMap<>();
    final Map<String, Kit> kits = new LinkedHashMap<>();

    Content() throws IOException {
        Path root = Path.of(System.getProperty("meteus.content", "content"), "skywars");
        Gson gson = new Gson();
        settings = read(gson, root.resolve("skywars.json"), Settings.class);
        for (Path p : list(root.resolve("maps"))) {
            MapDef m = read(gson, p, MapDef.class);
            maps.put(m.id(), m);
        }
        for (Path p : list(root.resolve("loot"))) loot.put(stem(p), read(gson, p, Loot.class));
        for (Path p : list(root.resolve("kits"))) {
            Kit k = read(gson, p, Kit.class);
            kits.put(k.id(), k);
        }
    }

    List<MapDef> maps(String mode) {
        return maps.values().stream().filter(m -> m.mode().equals(mode)).toList();
    }

    private static List<Path> list(Path dir) throws IOException {
        try (Stream<Path> s = Files.list(dir)) {
            return new ArrayList<>(s.filter(p -> p.toString().endsWith(".json")).sorted().toList());
        }
    }

    private static String stem(Path p) {
        String n = p.getFileName().toString();
        return n.substring(0, n.length() - ".json".length());
    }

    private static <T> T read(Gson gson, Path p, Class<T> type) throws IOException {
        try (Reader r = Files.newBufferedReader(p, StandardCharsets.UTF_8)) {
            return gson.fromJson(r, type);
        }
    }
}
