package kr.meteus.server.modules;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * The modules a server build carries and which of them each role enables.
 *
 * <p>Format ({@code META-INF/meteus/modules.properties}, written by the server build):
 * <pre>
 * format=1
 * modules=core,lobby
 * core.name=MeteusCore
 * core.version=1.0.0
 * core.sha256=...
 * core.size=12345
 * role.lobby=core,lobby
 * </pre>
 */
public record ModuleCatalog(Map<String, Module> modules, Map<String, List<String>> roles) {
    public static final String RESOURCE = "META-INF/meteus/modules.properties";
    public static final String FILE_NAME = "modules.properties";
    private static final Pattern ID = Pattern.compile("[a-z0-9][a-z0-9_-]{0,63}");
    private static final Pattern SHA = Pattern.compile("[0-9a-f]{64}");
    public static final long MAX_MODULE_BYTES = 128L * 1024 * 1024;

    public ModuleCatalog {
        modules = Collections.unmodifiableMap(new LinkedHashMap<>(modules));
        roles = Collections.unmodifiableMap(new LinkedHashMap<>(roles));
    }

    public record Module(String id, String name, String version, String sha256, long size) {
        public Module {
            if (id == null || !ID.matcher(id).matches()) throw new IllegalArgumentException("Invalid module id: " + id);
            if (name == null || name.isBlank() || version == null || version.isBlank()) throw new IllegalArgumentException("Missing module identity: " + id);
            if (sha256 == null || !SHA.matcher(sha256).matches()) throw new IllegalArgumentException("Invalid module SHA-256: " + id);
            if (size <= 0 || size > MAX_MODULE_BYTES) throw new IllegalArgumentException("Invalid module size: " + id);
        }

        /** Where the bundled jar lives inside the server jar. */
        public String resource() {
            return "META-INF/meteus/modules/" + this.id + ".jar";
        }

        /** The file name in a development modules directory. */
        public String fileName() {
            return this.id + ".jar";
        }
    }

    public static ModuleCatalog read(InputStream input) throws IOException {
        if (input == null) throw new IOException("This server build carries no Meteus module catalog");
        byte[] bytes = input.readNBytes(1_048_577);
        if (bytes.length > 1_048_576) throw new IOException("Module catalog is too large");
        Properties properties = new Properties() {
            @Override
            public synchronized Object put(Object key, Object value) {
                if (containsKey(key)) throw new IllegalArgumentException("Duplicate catalog key: " + key);
                return super.put(key, value);
            }
        };
        properties.load(new InputStreamReader(new ByteArrayInputStream(bytes), StandardCharsets.UTF_8));
        if (!"1".equals(properties.getProperty("format"))) throw new IOException("Unsupported module catalog format");

        LinkedHashMap<String, Module> modules = new LinkedHashMap<>();
        String ids = properties.getProperty("modules", "");
        if (!ids.isBlank()) {
            for (String id : ids.split(",", -1)) {
                Module module = new Module(id.trim(), required(properties, id + ".name"), required(properties, id + ".version"),
                    required(properties, id + ".sha256"), Long.parseLong(required(properties, id + ".size")));
                if (modules.putIfAbsent(module.id(), module) != null) throw new IOException("Duplicate module: " + id);
            }
        }

        LinkedHashMap<String, List<String>> roles = new LinkedHashMap<>();
        for (String key : properties.stringPropertyNames()) {
            if (!key.startsWith("role.")) continue;
            String role = key.substring("role.".length()).toLowerCase(Locale.ROOT);
            List<String> members = parseIds(properties.getProperty(key));
            for (String member : members) {
                if (!modules.containsKey(member)) throw new IOException("Role " + role + " names unknown module " + member);
            }
            roles.put(role, members);
        }
        return new ModuleCatalog(modules, roles);
    }

    /** The modules a role enables, in catalog order. */
    public List<Module> selectRole(String role) {
        List<String> members = this.roles.get(role.trim().toLowerCase(Locale.ROOT));
        if (members == null) throw new IllegalArgumentException("Unknown role: " + role + " (known: " + this.roles.keySet() + ")");
        return this.select(String.join(",", members));
    }

    /** An explicit comma separated module list (tests and tools). */
    public List<Module> select(String requested) {
        if (requested == null || requested.isBlank()) return List.of();
        List<Module> selected = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for (String id : parseIds(requested)) {
            Module module = this.modules.get(id);
            if (module == null) throw new IllegalArgumentException("Unknown module: " + id);
            if (!seen.add(id)) throw new IllegalArgumentException("Module listed twice: " + id);
            selected.add(module);
        }
        return List.copyOf(selected);
    }

    private static List<String> parseIds(String value) {
        List<String> ids = new ArrayList<>();
        if (value == null) return ids;
        for (String token : value.split(",", -1)) {
            String id = token.trim().toLowerCase(Locale.ROOT);
            if (!id.isEmpty()) ids.add(id);
        }
        return ids;
    }

    private static String required(Properties properties, String key) throws IOException {
        String value = properties.getProperty(key);
        if (value == null) throw new IOException("Missing catalog field: " + key);
        return value;
    }
}
