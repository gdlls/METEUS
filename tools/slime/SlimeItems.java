import com.infernalsuite.asp.api.world.SlimeChunk;
import com.infernalsuite.asp.api.world.SlimeWorld;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import com.infernalsuite.asp.serialization.slime.SlimeSerializer;
import com.infernalsuite.asp.serialization.slime.reader.SlimeWorldReaderRegistry;
import com.infernalsuite.asp.skeleton.SkeletonSlimeWorld;
import com.infernalsuite.asp.skeleton.SlimeChunkSkeleton;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.stream.Stream;
import net.kyori.adventure.nbt.BinaryTag;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.kyori.adventure.nbt.ListBinaryTag;
import net.kyori.adventure.nbt.NumberBinaryTag;
import net.kyori.adventure.nbt.StringBinaryTag;

/**
 * Item stacks inside slime maps (chests, hoppers, item frames, armour stands) that still carry a 1.8
 * item id: the 1.8 -> 1.13 flattening was never applied to them, so 1.21.11 drops them with a
 * "Serialization errors" warning on every load.
 *
 * <pre>
 * java -cp ... SlimeItems.java scan &lt;maps dir&gt; &lt;valid item ids file&gt;
 * java -cp ... SlimeItems.java fix  &lt;maps dir&gt; &lt;valid item ids file&gt; &lt;mapping file&gt;
 * </pre>
 * The mapping file has lines {@code old_id[:damage]=new_id} (no namespace); {@code old_id=new_id}
 * applies to any damage. An id with no mapping is reported and left alone.
 */
public final class SlimeItems {
    private static Set<String> valid;
    private static Map<String, String> mapping = Map.of();
    private static final Map<String, Integer> unknown = new TreeMap<>();
    private static int fixed;

    public static void main(String[] args) throws Exception {
        boolean fix = args[0].equals("fix");
        Path dir = Path.of(args[1]);
        valid = new HashSet<>(Files.readAllLines(Path.of(args[2])));
        if (fix) {
            mapping = new TreeMap<>();
            for (String line : Files.readAllLines(Path.of(args[3]))) {
                line = line.strip();
                if (line.isEmpty() || line.startsWith("#")) continue;
                String[] kv = line.split("=", 2);
                mapping.put(kv[0].strip(), kv[1].strip());
            }
        }
        List<Path> files;
        try (Stream<Path> s = Files.list(dir)) {
            files = s.filter(p -> p.toString().endsWith(".slime")).sorted().toList();
        }
        for (Path file : files) {
            String name = file.getFileName().toString().replace(".slime", "");
            byte[] bytes = Files.readAllBytes(file);
            SlimeWorld world = SlimeWorldReaderRegistry.readWorld(null, name, bytes, new SlimePropertyMap(), false);
            int before = fixed;
            Map<String, Integer> before2 = new TreeMap<>(unknown);
            var storage = ((SkeletonSlimeWorld) world).chunkStorage();
            boolean changed = false;
            for (var entry : storage.long2ObjectEntrySet()) {
                SlimeChunk c = entry.getValue();
                List<CompoundBinaryTag> tiles = walkAll(c.getTileEntities());
                List<CompoundBinaryTag> entities = walkAll(c.getEntities());
                if (fix && (!tiles.equals(c.getTileEntities()) || !entities.equals(c.getEntities()))) {
                    SlimeChunkSkeleton k = (SlimeChunkSkeleton) c;
                    entry.setValue(new SlimeChunkSkeleton(k.x(), k.z(), k.sections(), k.heightMap(), tiles, entities, k.extra(), k.upgradeData(),
                        k.poiChunk(), k.blockTicks(), k.fluidTicks()));
                    changed = true;
                }
            }
            StringBuilder report = new StringBuilder();
            unknown.forEach((id, n) -> {
                int diff = n - before2.getOrDefault(id, 0);
                if (diff > 0) report.append(' ').append(id).append('x').append(diff);
            });
            if (fixed > before || report.length() > 0) System.out.println(name + ": fixed " + (fixed - before) + (report.length() > 0 ? ", unknown" + report : ""));
            if (fix && changed) Files.write(file, SlimeSerializer.serialize(world));
        }
        System.out.println("total fixed " + fixed + ", unknown ids " + unknown);
    }

    private static List<CompoundBinaryTag> walkAll(List<CompoundBinaryTag> list) {
        if (list == null) return null;
        List<CompoundBinaryTag> out = new ArrayList<>(list.size());
        for (CompoundBinaryTag tag : list) out.add((CompoundBinaryTag) walk(tag));
        return out;
    }

    private static BinaryTag walk(BinaryTag tag) {
        if (tag instanceof CompoundBinaryTag c) {
            CompoundBinaryTag.Builder b = CompoundBinaryTag.builder();
            c.forEach(e -> b.put(e.getKey(), walk(e.getValue())));
            return item(b.build());
        }
        if (tag instanceof ListBinaryTag l) {
            List<BinaryTag> out = new ArrayList<>();
            for (BinaryTag t : l) out.add(walk(t));
            return out.isEmpty() ? l : ListBinaryTag.from(out);
        }
        return tag;
    }

    /** An item stack ({id, count|Count}) with an id 1.21.11 does not know: mapped, or reported. */
    private static CompoundBinaryTag item(CompoundBinaryTag c) {
        if (!(c.get("id") instanceof StringBinaryTag idTag)) return c;
        if (c.get("count") == null && c.get("Count") == null) return c;
        String id = idTag.value().replace("minecraft:", "");
        if (valid.contains(id)) return c;
        int damage = c.get("Damage") instanceof NumberBinaryTag n ? n.intValue() : 0;
        String target = mapping.getOrDefault(id + ":" + damage, mapping.get(id));
        if (target == null) {
            unknown.merge(id + ":" + damage, 1, Integer::sum);
            return c;
        }
        fixed++;
        // The 1.8 data value was the variant (now part of the id); 1.21.11 stacks keep no "Damage" field.
        return c.putString("id", "minecraft:" + target).remove("Damage");
    }
}
