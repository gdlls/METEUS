package org.qoneq.minestom.util;

import net.kyori.adventure.nbt.BinaryTagIO;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.generator.GenerationUnit;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * Loads a legacy WorldEdit/MCEdit ("Alpha") schematic into a Minestom instance as a
 * {@link net.minestom.server.instance.generator.Generator}.
 *
 * <p>These pre-1.13 schematics store a {@code Blocks} byte array of numeric block ids plus a
 * {@code Data} byte array of metadata nibbles (and an optional {@code AddBlocks} array for ids
 * &gt; 255). Each {@code id:data} pair is flattened to a modern block state via
 * {@code /legacy_flatten.txt} (generated from minecraft-data's authoritative legacy table), with a
 * small patch for the handful of names renamed after 1.13 (e.g. {@code grass -> short_grass}).
 *
 * <p>Rather than pasting every block up front (millions of writes + lighting), the schematic is
 * exposed as a generator: each chunk is filled from the schematic the first time it loads, so
 * startup only pays for the spawn area and the rest streams in on demand. The palette of resolved
 * {@link Block}s is computed once and read-only, so the generator is safe to run on parallel
 * chunk-generation threads.
 */
public final class SchematicLoader {
    private static final long MAX_NBT_BYTES = 128L * 1024L * 1024L;
    private static final int MAX_SCHEMATIC_DIMENSION = 2048;
    // The bundled lobby is roughly 38 million blocks including air padding.
    private static final long MAX_SCHEMATIC_VOLUME = 64L * 1024L * 1024L;

    private SchematicLoader() {
    }

    /** Base-name renames not reflected in the 1.13-era flattening table. */
    private static final Map<String, String> RENAMES = Map.of(
            "minecraft:grass", "minecraft:short_grass", // the plant; renamed in 1.20.3
            "minecraft:grass_path", "minecraft:dirt_path", // renamed in 1.17
            "minecraft:sign", "minecraft:oak_sign", // renamed in 1.14
            "minecraft:wall_sign", "minecraft:oak_wall_sign"
    );

    private static volatile Map<String, String> flattenMap;

    /**
     * Reads the schematic from a classpath resource and installs a generator on {@code instance}
     * that reproduces it at the schematic's original WorldEdit origin. Returns the computed spawn
     * (lowest standable surface in the arena's centre column). The caller should preload the chunks
     * around that spawn so players never drop in before the floor exists.
     */
    public static Pos installFromResource(String resourcePath, Instance instance) throws IOException {
        if (resourcePath == null || resourcePath.contains("..") || resourcePath.contains("\0")) {
            throw new IllegalArgumentException("Invalid resource path: " + resourcePath);
        }
        CompoundBinaryTag root;
        try (InputStream in = SchematicLoader.class.getResourceAsStream(resourcePath)) {
            if (in == null) {
                throw new IOException("Schematic resource not found: " + resourcePath);
            }
            root = BinaryTagIO.reader(MAX_NBT_BYTES).read(in, BinaryTagIO.Compression.GZIP);
        }

        final int width = root.getShort("Width") & 0xFFFF;
        final int height = root.getShort("Height") & 0xFFFF;
        final int length = root.getShort("Length") & 0xFFFF;
        final byte[] blocks = root.getByteArray("Blocks");
        final byte[] data = root.getByteArray("Data");
        final byte[] add = root.getByteArray("AddBlocks");
        final int originX = root.getInt("WEOriginX");
        final int originY = root.getInt("WEOriginY");
        final int originZ = root.getInt("WEOriginZ");

        final long volumeLong = (long) width * height * length;
        if (width <= 0 || height <= 0 || length <= 0
                || width > MAX_SCHEMATIC_DIMENSION || height > MAX_SCHEMATIC_DIMENSION
                || length > MAX_SCHEMATIC_DIMENSION || volumeLong > MAX_SCHEMATIC_VOLUME) {
            throw new IOException("Schematic dimensions exceed safe limits: "
                    + width + "x" + height + "x" + length);
        }
        final int volume = (int) volumeLong;
        if (blocks.length < volume) {
            throw new IOException("Malformed schematic: dims " + width + "x" + height + "x" + length
                    + " but Blocks length " + blocks.length);
        }

        // Resolve every distinct (id:data) pair once into a read-only palette indexed by id<<4|data.
        final Block[] palette = resolvePalette(blocks, data, add, width, height, length, flatten());

        instance.setGenerator(unit -> generateUnit(unit, blocks, data, add,
                width, height, length, originX, originY, originZ, palette));

        Pos spawn = computeCentreSpawn(blocks, data, add, width, height, length,
                originX, originY, originZ, palette);
        System.out.println("[SCHEM] Generator installed from " + resourcePath + " ("
                + width + "x" + height + "x" + length
                + ") at origin (" + originX + "," + originY + "," + originZ + "); spawn=" + spawn);
        return spawn;
    }

    /** Fills the part of {@code unit}'s chunk that overlaps the schematic. */
    private static void generateUnit(GenerationUnit unit, byte[] blocks, byte[] data, byte[] add,
            int width, int height, int length, int originX, int originY, int originZ, Block[] palette) {
        Point start = unit.absoluteStart();
        Point size = unit.size();
        int minX = start.blockX();
        int minY = start.blockY();
        int minZ = start.blockZ();
        int maxY = minY + size.blockY();

        int x1 = Math.max(minX, originX);
        int x2 = Math.min(minX + size.blockX(), originX + width);
        int z1 = Math.max(minZ, originZ);
        int z2 = Math.min(minZ + size.blockZ(), originZ + length);
        if (x1 >= x2 || z1 >= z2) {
            return; // this chunk does not intersect the schematic
        }

        var modifier = unit.modifier();
        for (int wx = x1; wx < x2; wx++) {
            int lx = wx - originX;
            for (int wz = z1; wz < z2; wz++) {
                int lz = wz - originZ;
                for (int ly = 0; ly < height; ly++) {
                    int wy = originY + ly;
                    if (wy < minY || wy >= maxY) {
                        continue;
                    }
                    Block block = blockAt(lx, ly, lz, blocks, data, add, width, length, palette);
                    if (block != null && !block.isAir()) {
                        modifier.setBlock(wx, wy, wz, block);
                    }
                }
            }
        }
    }

    private static Block[] resolvePalette(byte[] blocks, byte[] data, byte[] add,
            int width, int height, int length, Map<String, String> flatten) {
        Block[] palette = new Block[1 << 16];
        boolean[] done = new boolean[1 << 16];
        int volume = width * height * length;
        for (int idx = 0; idx < volume; idx++) {
            int id = idAt(idx, blocks, add);
            if (id == 0) {
                continue;
            }
            int dv = (idx < data.length) ? (data[idx] & 0x0F) : 0;
            int key = (id << 4) | dv;
            if (!done[key]) {
                palette[key] = resolve(id, dv, flatten);
                done[key] = true;
            }
        }
        return palette;
    }

    private static int idAt(int idx, byte[] blocks, byte[] add) {
        int id = blocks[idx] & 0xFF;
        if (add.length > 0) {
            int ai = idx >> 1;
            if (ai < add.length) {
                int nibble = ((idx & 1) == 0) ? (add[ai] & 0x0F) : ((add[ai] >> 4) & 0x0F);
                id |= nibble << 8;
            }
        }
        return id;
    }

    private static Block blockAt(int lx, int ly, int lz, byte[] blocks, byte[] data, byte[] add,
            int width, int length, Block[] palette) {
        int idx = (ly * length + lz) * width + lx;
        int id = idAt(idx, blocks, add);
        if (id == 0) {
            return null;
        }
        int dv = (idx < data.length) ? (data[idx] & 0x0F) : 0;
        return palette[(id << 4) | dv];
    }

    /**
     * Computes a reasonable spawn. Prefers the lowest standable surface in the centre column; if the
     * centre column is empty (the build is offset within air padding), falls back to the highest
     * solid block in the centre column, then to the topmost solid block anywhere. A fixed spawn from
     * the caller is preferred over this when known.
     */
    private static Pos computeCentreSpawn(byte[] blocks, byte[] data, byte[] add,
            int width, int height, int length, int originX, int originY, int originZ, Block[] palette) {
        int cx = width / 2;
        int cz = length / 2;

        // 1. Lowest standable surface (solid with two air above) in the centre column.
        for (int ly = 0; ly + 2 < height; ly++) {
            if (isSolid(cx, ly, cz, blocks, data, add, width, length, palette)
                    && !isSolid(cx, ly + 1, cz, blocks, data, add, width, length, palette)
                    && !isSolid(cx, ly + 2, cz, blocks, data, add, width, length, palette)) {
                return new Pos(originX + cx + 0.5, originY + ly + 1.0, originZ + cz + 0.5);
            }
        }
        // 2. Otherwise, the top of the centre column if it has any solid block.
        for (int ly = height - 1; ly >= 0; ly--) {
            if (isSolid(cx, ly, cz, blocks, data, add, width, length, palette)) {
                return new Pos(originX + cx + 0.5, originY + ly + 1.0, originZ + cz + 0.5);
            }
        }
        // 3. Centre column is all air: spawn above the topmost solid block found anywhere.
        for (int ly = height - 1; ly >= 0; ly--) {
            for (int lz = 0; lz < length; lz++) {
                for (int lx = 0; lx < width; lx++) {
                    if (isSolid(lx, ly, lz, blocks, data, add, width, length, palette)) {
                        return new Pos(originX + lx + 0.5, originY + ly + 1.0, originZ + lz + 0.5);
                    }
                }
            }
        }
        return new Pos(originX + cx + 0.5, originY + height, originZ + cz + 0.5);
    }

    private static boolean isSolid(int lx, int ly, int lz, byte[] blocks, byte[] data, byte[] add,
            int width, int length, Block[] palette) {
        Block block = blockAt(lx, ly, lz, blocks, data, add, width, length, palette);
        return block != null && block.isSolid();
    }

    private static Block resolve(int id, int dv, Map<String, String> flatten) {
        String modern = flatten.get(id + ":" + dv);
        if (modern == null) {
            modern = flatten.get(id + ":0"); // unknown data value -> default state
        }
        if (modern == null) {
            return null;
        }
        return parse(modern);
    }

    private static Block parse(String modern) {
        int bracket = modern.indexOf('[');
        String base = (bracket < 0) ? modern : modern.substring(0, bracket);
        String renamed = RENAMES.get(base);
        String target = (renamed == null) ? modern
                : (bracket < 0 ? renamed : renamed + modern.substring(bracket));

        Block block = tryState(target);
        if (block == null) {
            block = Block.fromKey(renamed != null ? renamed : base); // properties dropped
        }
        return block;
    }

    private static Block tryState(String state) {
        try {
            return Block.fromState(state);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static Map<String, String> flatten() {
        Map<String, String> existing = flattenMap;
        if (existing != null) {
            return existing;
        }
        synchronized (SchematicLoader.class) {
            if (flattenMap != null) {
                return flattenMap;
            }
            Map<String, String> map = new HashMap<>(2048);
            try (InputStream in = SchematicLoader.class.getResourceAsStream("/legacy_flatten.txt")) {
                if (in == null) {
                    System.err.println("[SCHEM] legacy_flatten.txt not found on the classpath — "
                            + "schematics will generate as air.");
                } else {
                    try (BufferedReader reader = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8))) {
                        String line;
                        while ((line = reader.readLine()) != null) {
                            if (line.isEmpty() || line.charAt(0) == '#') {
                                continue;
                            }
                            int eq = line.indexOf('=');
                            if (eq > 0) {
                                map.put(line.substring(0, eq), line.substring(eq + 1));
                            }
                        }
                    }
                }
            } catch (IOException e) {
                System.err.println("[SCHEM] Failed to read legacy_flatten.txt: " + e.getMessage());
            }
            flattenMap = map;
            return map;
        }
    }
}
