package kr.meteus.bridge;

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
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Registry;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.PotionMeta;
import org.bukkit.potion.PotionType;

/** content/bridge: settings, arenas, kits (converted from the pack's TheBridge). */
final class Content {
    record Loc(String world, double x, double y, double z, float yaw, float pitch) {
        Location at(World w) {
            return new Location(w, x, y, z, yaw, pitch);
        }
    }

    /** A block box from two corners (inclusive). */
    record Box(int minX, int minY, int minZ, int maxX, int maxY, int maxZ) {
        static Box of(List<int[]> corners) {
            int[] a = corners.get(0), b = corners.get(1);
            return new Box(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.min(a[2], b[2]), Math.max(a[0], b[0]), Math.max(a[1], b[1]),
                Math.max(a[2], b[2]));
        }

        boolean contains(Location l) {
            return contains(l.getBlockX(), l.getBlockY(), l.getBlockZ());
        }

        boolean contains(int x, int y, int z) {
            return x >= minX && x <= maxX && y >= minY && y <= maxY && z >= minZ && z <= maxZ;
        }

        /** TheBridge's "isInWithMarge": inside the box grown by {@code margin} blocks. */
        boolean containsWithMargin(Location l, double margin) {
            return l.getX() >= minX - margin && l.getX() <= maxX + 1 + margin && l.getY() >= minY - margin && l.getY() <= maxY + 1 + margin
                && l.getZ() >= minZ - margin && l.getZ() <= maxZ + 1 + margin;
        }

        void fill(World w, Material m) {
            for (int x = minX; x <= maxX; x++) for (int y = minY; y <= maxY; y++) for (int z = minZ; z <= maxZ; z++) {
                Block b = w.getBlockAt(x, y, z);
                if (b.getType() != m) b.setType(m, false);
            }
        }

        Material center(World w) {
            return w.getBlockAt((minX + maxX) / 2, (minY + maxY) / 2, (minZ + maxZ) / 2).getType();
        }
    }

    record Base(String color, List<int[]> area, List<int[]> portal, List<int[]> cage, Loc spawn, Loc respawn) {}

    record Arena(String id, String name, String world, int teamSize, int minPlayers, String mode, int goal, int resetBlocks, int resetTime,
                 Loc waiting, Loc spectator, Loc middle, List<int[]> border, List<Base> bases) {
        int slots() {
            return teamSize * bases.size();
        }

        /** "1v1", "2v2", "4v4". */
        String group() {
            return teamSize + "v" + teamSize;
        }
    }

    record Settings(String lobbyWorld, Loc lobbySpawn, int startOnFull, int waitingTime, int gameplayTime, int endingTime, boolean fallDamage,
                    boolean foodLoss, boolean fireworks, String blockMaterial, boolean bossbar, int bowCooldown, List<String> commandsAllowedInGame) {}

    record Item(String type, Integer amount, Integer slot, Map<String, Integer> enchants, String potion) {
        ItemStack stack() {
            ItemStack stack = new ItemStack(Material.valueOf(type), amount == null ? 1 : amount);
            if (enchants != null) {
                enchants.forEach((name, level) -> {
                    Enchantment e = Registry.ENCHANTMENT.get(NamespacedKey.minecraft(name.toLowerCase(Locale.ROOT)));
                    if (e != null) stack.addUnsafeEnchantment(e, level);
                });
            }
            if (potion != null) {
                stack.editMeta(PotionMeta.class, m -> m.setBasePotionType(PotionType.valueOf(potion.toUpperCase(Locale.ROOT))));
            }
            return stack;
        }
    }

    record Unlock(String type, Integer level, String rank) {}

    record Kit(String id, String name, String description, String icon, Unlock unlock, Integer maxHealth, String armor, Boolean noArmor,
               Integer bowCooldown, List<Item> items) {}

    private record Kits(List<Kit> kits) {}

    final Settings settings;
    final Map<String, Arena> arenas = new LinkedHashMap<>();
    final Map<String, Kit> kits = new LinkedHashMap<>();

    Content() throws IOException {
        Path root = Path.of(System.getProperty("meteus.content", "content"), "bridge");
        Gson gson = new Gson();
        settings = read(gson, root.resolve("bridge.json"), Settings.class);
        try (Stream<Path> s = Files.list(root.resolve("arenas"))) {
            for (Path p : new ArrayList<>(s.filter(f -> f.toString().endsWith(".json")).sorted().toList())) {
                Arena a = read(gson, p, Arena.class);
                arenas.put(a.id(), a);
            }
        }
        for (Kit k : read(gson, root.resolve("kits.json"), Kits.class).kits()) kits.put(k.id(), k);
    }

    List<Arena> arenas(String group) {
        return arenas.values().stream().filter(a -> a.group().equals(group)).toList();
    }

    Kit defaultKit() {
        return kits.values().iterator().next();
    }

    private static <T> T read(Gson gson, Path p, Class<T> type) throws IOException {
        try (Reader r = Files.newBufferedReader(p, StandardCharsets.UTF_8)) {
            return gson.fromJson(r, type);
        }
    }
}
