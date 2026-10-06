import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.ByteBuffer;
import java.nio.MappedByteBuffer;
import java.nio.channels.FileChannel;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Shortest strong reference path from a GC root (or a static field) to every instance of a class in an
 * HPROF heap dump. Used to explain why an unloaded world is not collected (scenario S21).
 *
 * Usage: java -Xmx4g tools/heap/HeapPath.java <dump.hprof> <class name or simple name> [max paths]
 * Weak/soft/phantom referents are not followed, so a path printed here is a real leak.
 */
public final class HeapPath {
    private static final int K_INSTANCE = 1, K_OBJ_ARRAY = 2, K_PRIM_ARRAY = 3, K_CLASS = 4;

    private final ByteBuffer[] maps;
    private final long size;
    private int idSize;

    // object id -> node index (open addressing)
    private long[] keys = new long[1 << 24];
    private int[] vals = new int[1 << 24];
    private int nodes;
    private long[] offsets = new long[1 << 22];
    private byte[] kinds = new byte[1 << 22];
    private long[] nodeIds = new long[1 << 22];

    private final Map<Long, String> strings = new HashMap<>();
    private final Map<Long, String> classNames = new HashMap<>(); // class object id -> name
    private final Map<Long, ClassInfo> classes = new HashMap<>();
    private final List<long[]> roots = new ArrayList<>(); // {object id, kind}
    private final List<String> rootLabels = new ArrayList<>();

    private record Field(String name, int type) {}

    private static final class ClassInfo {
        long id, superId;
        List<Field> fields = new ArrayList<>();
        List<Field> statics = new ArrayList<>();
        List<Long> staticValues = new ArrayList<>();
    }

    private HeapPath(String file) throws IOException {
        try (RandomAccessFile raf = new RandomAccessFile(file, "r"); FileChannel ch = raf.getChannel()) {
            size = ch.size();
            int count = (int) ((size >> 30) + 1);
            maps = new ByteBuffer[count];
            for (int i = 0; i < count; i++) {
                long start = (long) i << 30;
                long len = Math.min(size - start, (1L << 30) + (1 << 20)); // 1 MiB overlap for records crossing a boundary
                MappedByteBuffer m = ch.map(FileChannel.MapMode.READ_ONLY, start, len);
                maps[i] = m;
            }
        }
        java.util.Arrays.fill(keys, -1L);
    }

    // ---- primitive reads at absolute positions
    private int u1(long p) { return maps[(int) (p >> 30)].get((int) (p & ((1L << 30) - 1))) & 0xff; }
    private int u2(long p) { return (u1(p) << 8) | u1(p + 1); }
    private int u4(long p) { return (u2(p) << 16) | u2(p + 2); }
    private long u8(long p) { return ((long) u4(p) << 32) | (u4(p + 4) & 0xffffffffL); }
    private long id(long p) { return idSize == 8 ? u8(p) : u4(p) & 0xffffffffL; }

    private static int typeSize(int type, int idSize) {
        return switch (type) {
            case 2 -> idSize;
            case 4, 8 -> 1;
            case 5, 9 -> 2;
            case 6, 10 -> 4;
            case 7, 11 -> 8;
            default -> throw new IllegalStateException("type " + type);
        };
    }

    private int index(long objectId) {
        int mask = keys.length - 1;
        int h = (int) (mix(objectId) & mask);
        while (true) {
            long k = keys[h];
            if (k == -1L) return -1;
            if (k == objectId) return vals[h];
            h = (h + 1) & mask;
        }
    }

    private static long mix(long x) {
        x ^= x >>> 33; x *= 0xff51afd7ed558ccdL; x ^= x >>> 33;
        return x;
    }

    private void add(long objectId, long offset, int kind) {
        if (nodes * 2 >= keys.length) rehash();
        if (nodes == offsets.length) {
            offsets = java.util.Arrays.copyOf(offsets, nodes * 2);
            kinds = java.util.Arrays.copyOf(kinds, nodes * 2);
            nodeIds = java.util.Arrays.copyOf(nodeIds, nodes * 2);
        }
        int mask = keys.length - 1;
        int h = (int) (mix(objectId) & mask);
        while (keys[h] != -1L) h = (h + 1) & mask;
        keys[h] = objectId;
        vals[h] = nodes;
        offsets[nodes] = offset;
        kinds[nodes] = (byte) kind;
        nodeIds[nodes] = objectId;
        nodes++;
    }

    private void rehash() {
        long[] oldKeys = keys;
        int[] oldVals = vals;
        keys = new long[oldKeys.length * 2];
        vals = new int[oldKeys.length * 2];
        java.util.Arrays.fill(keys, -1L);
        int mask = keys.length - 1;
        for (int i = 0; i < oldKeys.length; i++) {
            if (oldKeys[i] == -1L) continue;
            int h = (int) (mix(oldKeys[i]) & mask);
            while (keys[h] != -1L) h = (h + 1) & mask;
            keys[h] = oldKeys[i];
            vals[h] = oldVals[i];
        }
    }

    private String str(long p, int len) {
        byte[] b = new byte[len];
        for (int i = 0; i < len; i++) b[i] = (byte) u1(p + i);
        return new String(b, java.nio.charset.StandardCharsets.UTF_8);
    }

    private void parse() {
        long p = 0;
        while (u1(p) != 0) p++;
        p++;
        idSize = u4(p);
        p += 4 + 8;
        while (p < size) {
            int tag = u1(p);
            int len = u4(p + 5);
            long body = p + 9;
            switch (tag) {
                case 0x01 -> strings.put(id(body), str(body + idSize, len - idSize));
                case 0x02 -> classNames.put(id(body + 4), strings.getOrDefault(id(body + 8 + idSize), "?").replace('/', '.'));
                case 0x0C, 0x1C -> parseHeap(body, body + (len & 0xffffffffL));
                default -> { }
            }
            p = body + (len & 0xffffffffL);
        }
    }

    private void parseHeap(long p, long end) {
        while (p < end) {
            int sub = u1(p++);
            switch (sub) {
                case 0xFF -> { root(id(p), "unknown"); p += idSize; }
                case 0x01 -> { root(id(p), "jni-global"); p += 2L * idSize; }
                case 0x02 -> { root(id(p), "jni-local"); p += idSize + 8; }
                case 0x03 -> { root(id(p), "java-frame thread#" + u4(p + idSize)); p += idSize + 8; }
                case 0x04 -> { root(id(p), "native-stack"); p += idSize + 4; }
                case 0x05 -> { root(id(p), "sticky-class"); p += idSize; }
                case 0x06 -> { root(id(p), "thread-block"); p += idSize + 4; }
                case 0x07 -> { root(id(p), "monitor"); p += idSize; }
                case 0x08 -> { root(id(p), "thread-object"); p += idSize + 8; }
                case 0x20 -> p = classDump(p);
                case 0x21 -> {
                    add(id(p), p, K_INSTANCE);
                    int n = u4(p + idSize + 4 + idSize);
                    p += idSize + 4 + idSize + 4 + n;
                }
                case 0x22 -> {
                    add(id(p), p, K_OBJ_ARRAY);
                    int n = u4(p + idSize + 4);
                    p += idSize + 4 + 4 + idSize + (long) n * idSize;
                }
                case 0x23 -> {
                    add(id(p), p, K_PRIM_ARRAY);
                    int n = u4(p + idSize + 4);
                    int type = u1(p + idSize + 8);
                    p += idSize + 4 + 4 + 1 + (long) n * typeSize(type, idSize);
                }
                default -> throw new IllegalStateException("sub-record " + sub + " at " + (p - 1));
            }
        }
    }

    private void root(long objectId, String label) {
        roots.add(new long[] {objectId});
        rootLabels.add(label);
    }

    private long classDump(long p) {
        ClassInfo info = new ClassInfo();
        info.id = id(p);
        add(info.id, p, K_CLASS);
        info.superId = id(p + idSize + 4);
        p += idSize + 4 + 6L * idSize + 4;
        int cp = u2(p);
        p += 2;
        for (int i = 0; i < cp; i++) {
            int type = u1(p + 2);
            p += 3 + typeSize(type, idSize);
        }
        int statics = u2(p);
        p += 2;
        for (int i = 0; i < statics; i++) {
            String name = strings.getOrDefault(id(p), "?");
            int type = u1(p + idSize);
            long value = type == 2 ? id(p + idSize + 1) : 0;
            info.statics.add(new Field(name, type));
            info.staticValues.add(value);
            p += idSize + 1 + typeSize(type, idSize);
        }
        int fields = u2(p);
        p += 2;
        for (int i = 0; i < fields; i++) {
            info.fields.add(new Field(strings.getOrDefault(id(p), "?"), u1(p + idSize)));
            p += idSize + 1;
        }
        classes.put(info.id, info);
        return p;
    }

    private String className(long classId) {
        return classNames.getOrDefault(classId, "class@" + Long.toHexString(classId));
    }

    private boolean isReference(long classId) {
        for (long c = classId; c != 0; ) {
            String n = className(c);
            if (n.equals("java.lang.ref.Reference")) return true;
            ClassInfo info = classes.get(c);
            if (info == null) return false;
            c = info.superId;
        }
        return false;
    }

    /** Outgoing strong references of a node as (target id, label). */
    private void refs(int node, java.util.function.BiConsumer<Long, String> out) {
        long p = offsets[node];
        switch (kinds[node]) {
            case K_INSTANCE -> {
                long classId = id(p + idSize + 4);
                boolean ref = isReference(classId);
                long data = p + idSize + 4 + idSize + 4;
                for (long c = classId; c != 0; ) {
                    ClassInfo info = classes.get(c);
                    if (info == null) break;
                    for (Field f : info.fields) {
                        if (f.type == 2) {
                            long target = id(data);
                            boolean weak = ref && f.name.equals("referent");
                            if (target != 0 && !weak) out.accept(target, className(c) + "." + f.name);
                        }
                        data += typeSize(f.type, idSize);
                    }
                    c = info.superId;
                }
            }
            case K_OBJ_ARRAY -> {
                int n = u4(p + idSize + 4);
                long data = p + idSize + 4 + 4 + idSize;
                for (int i = 0; i < n; i++) {
                    long target = id(data + (long) i * idSize);
                    if (target != 0) out.accept(target, "[" + i + "]");
                }
            }
            case K_CLASS -> {
                ClassInfo info = classes.get(nodeIds[node]);
                for (int i = 0; i < info.statics.size(); i++) {
                    long v = info.staticValues.get(i);
                    if (v != 0) out.accept(v, "static " + className(info.id) + "." + info.statics.get(i).name);
                }
            }
            default -> { }
        }
    }

    private String describe(int node) {
        long p = offsets[node];
        return switch (kinds[node]) {
            case K_INSTANCE -> className(id(p + idSize + 4));
            case K_OBJ_ARRAY -> className(id(p + idSize + 8)) + "[]";
            case K_CLASS -> "class " + className(nodeIds[node]);
            default -> "primitive[]";
        };
    }

    private static boolean matches(String name, String target) {
        return name.equals(target) || name.endsWith("." + target);
    }

    private void run(String target, int maxPaths) {
        int[] parent = new int[nodes];
        String[] edge = new String[nodes];
        java.util.Arrays.fill(parent, -2);
        ArrayDeque<Integer> queue = new ArrayDeque<>();
        for (int i = 0; i < roots.size(); i++) {
            int n = index(roots.get(i)[0]);
            if (n >= 0 && parent[n] == -2) { parent[n] = -1; edge[n] = "ROOT " + rootLabels.get(i); queue.add(n); }
        }
        // Static fields act as roots (a class stays as long as its loader does).
        for (int n = 0; n < nodes; n++) {
            if (kinds[n] == K_CLASS && parent[n] == -2) { parent[n] = -1; edge[n] = "CLASS"; queue.add(n); }
        }
        int found = 0;
        while (!queue.isEmpty() && found < maxPaths) {
            int n = queue.poll();
            if (kinds[n] == K_INSTANCE && matches(describe(n), target)) {
                found++;
                System.out.println("=== path to " + describe(n) + " @" + Long.toHexString(nodeIds[n]));
                List<String> lines = new ArrayList<>();
                for (int c = n; c >= 0; c = parent[c]) lines.add(describe(c) + "   <- via " + edge[c]);
                for (int i = lines.size() - 1; i >= 0; i--) System.out.println("  " + lines.get(i));
            }
            final int from = n;
            refs(n, (t, label) -> {
                int m = index(t);
                if (m >= 0 && parent[m] == -2) { parent[m] = from; edge[m] = label; queue.add(m); }
            });
        }
        int total = 0;
        for (int n = 0; n < nodes; n++) if (kinds[n] == K_INSTANCE && matches(describe(n), target)) total++;
        System.out.println("instances matching '" + target + "': " + total + ", reachable paths printed: " + found);
    }

    public static void main(String[] args) throws IOException {
        HeapPath heap = new HeapPath(args[0]);
        heap.parse();
        System.out.println("nodes=" + heap.nodes + " roots=" + heap.roots.size() + " classes=" + heap.classes.size());
        if (args[1].startsWith("--classes=")) { // list loaded class names containing a substring
            String part = args[1].substring("--classes=".length());
            heap.classNames.values().stream().filter(n -> n.contains(part)).sorted().forEach(System.out::println);
            return;
        }
        heap.run(args[1], args.length > 2 ? Integer.parseInt(args[2]) : 5);
    }
}
