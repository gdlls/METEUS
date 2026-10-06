package kr.meteus.server.modules;

import com.mojang.logging.LogUtils;
import io.papermc.paper.plugin.PluginInitializerManager;
import io.papermc.paper.plugin.configuration.PluginMeta;
import io.papermc.paper.plugin.entrypoint.Entrypoint;
import io.papermc.paper.plugin.entrypoint.LaunchEntryPointHandler;
import io.papermc.paper.plugin.provider.type.PluginFileType;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.jar.JarFile;

/**
 * Registers the Meteus modules of this server's role through Paper's normal plugin providers,
 * so each module keeps its own plugin classloader, data folder and lifecycle.
 *
 * <ul>
 *   <li>{@code -Dmeteus.role=lobby} selects the modules the bundled catalog lists for the role.</li>
 *   <li>{@code -Dmeteus.modules=core,lobby} selects modules explicitly (tests, tools).</li>
 *   <li>{@code -Dmeteus.modules.dir=<dir>} reads the catalog and jars from a build output directory
 *       instead of the server jar, so a module change does not need a new server jar.</li>
 * </ul>
 *
 * <p>With a role or module list set, {@code plugins/} must hold no jars: every server runs exactly the
 * reviewed modules of its role.</p>
 */
public final class MeteusModuleSource {
    private static final org.slf4j.Logger LOGGER = LogUtils.getClassLogger();
    public static final String ROLE_PROPERTY = "meteus.role";
    public static final String MODULES_PROPERTY = "meteus.modules";
    public static final String MODULES_DIR_PROPERTY = "meteus.modules.dir";

    private MeteusModuleSource() {
    }

    public static void register(PluginInitializerManager manager) throws Exception {
        String role = System.getProperty(ROLE_PROPERTY);
        String explicit = System.getProperty(MODULES_PROPERTY);
        boolean hasRole = role != null && !role.isBlank();
        boolean hasExplicit = explicit != null && !explicit.isBlank();
        if (!hasRole && !hasExplicit) {
            return;
        }

        Path pluginDirectory = manager.pluginDirectoryPath().toAbsolutePath().normalize();
        rejectExternalJars(pluginDirectory);

        String devDirectory = System.getProperty(MODULES_DIR_PROPERTY);
        boolean fromDirectory = devDirectory != null && !devDirectory.isBlank();
        Path moduleDirectory = fromDirectory ? Path.of(devDirectory).toAbsolutePath().normalize() : null;
        ClassLoader loader = MeteusModuleSource.class.getClassLoader();

        ModuleCatalog catalog;
        try (InputStream input = fromDirectory
            ? Files.newInputStream(moduleDirectory.resolve(ModuleCatalog.FILE_NAME))
            : loader.getResourceAsStream(ModuleCatalog.RESOURCE)) {
            catalog = ModuleCatalog.read(input);
        }
        List<ModuleCatalog.Module> selected = hasExplicit ? catalog.select(explicit) : catalog.selectRole(role);

        Set<String> identities = new HashSet<>();
        for (var provider : LaunchEntryPointHandler.INSTANCE.getStorage().get(Entrypoint.PLUGIN).getRegisteredProviders()) {
            addIdentities(identities, provider.getMeta());
        }

        Path cacheRoot = pluginDirectory.getParent().resolve(".meteus-modules");
        List<Prepared> prepared = new ArrayList<>();
        try {
            for (ModuleCatalog.Module module : selected) {
                // Both sources go through the cache, so a running server never holds the build output open
                // (Windows would refuse to rebuild the modules directory while any instance is up).
                Path source = fromDirectory
                    ? ModuleCache.materialize(module, cacheRoot, resource -> Files.newInputStream(moduleDirectory.resolve(module.fileName())))
                    : ModuleCache.materialize(module, cacheRoot, loader::getResourceAsStream);
                Path loadPath = manager.pluginRemapper != null ? manager.pluginRemapper.rewritePlugin(source) : source;
                JarFile jar = new JarFile(loadPath.toFile(), true, JarFile.OPEN_READ, JarFile.runtimeVersion());
                boolean retained = false;
                try {
                    PluginFileType<?, ?> type = PluginFileType.guessType(jar);
                    if (type == null) throw new IllegalStateException("Module has no plugin descriptor: " + module.id());
                    PluginMeta meta = type.getConfig(jar);
                    if (!module.name().equals(meta.getName()) || !module.version().equals(meta.getVersion())) {
                        throw new IllegalStateException("Module descriptor does not match the catalog: " + module.id());
                    }
                    Set<String> claims = new HashSet<>();
                    addIdentities(claims, meta);
                    for (String identity : claims) {
                        if (!identities.add(identity)) {
                            throw new IllegalStateException("Module " + module.id() + " conflicts with another plugin named " + identity);
                        }
                    }
                    prepared.add(new Prepared(module.id(), loadPath, jar, type));
                    retained = true;
                } finally {
                    if (!retained) jar.close();
                }
            }
            // Validate the whole selection before registering anything.
            for (Prepared plugin : prepared) {
                plugin.type.register(LaunchEntryPointHandler.INSTANCE, plugin.jar, plugin.path);
                plugin.registered = true; // Paper owns the JarFile from here.
            }
        } finally {
            for (Prepared plugin : prepared) {
                if (!plugin.registered) plugin.jar.close();
            }
        }

        Set<String> keep = new HashSet<>();
        for (ModuleCatalog.Module module : catalog.modules().values()) keep.add(module.sha256());
        ModuleCache.prune(cacheRoot, keep);
        LOGGER.info("[Meteus] {} modules for {}: {}", prepared.size(), hasExplicit ? "explicit list" : "role " + role,
            prepared.stream().map(plugin -> plugin.id).toList());
    }

    private static void rejectExternalJars(Path pluginDirectory) throws IOException {
        if (!Files.isDirectory(pluginDirectory)) return;
        List<String> jars = new ArrayList<>();
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(pluginDirectory, "*.jar")) {
            for (Path entry : entries) jars.add(entry.getFileName().toString());
        }
        if (!jars.isEmpty()) {
            throw new IllegalStateException("plugins/ must not contain jars on a Meteus role server; found " + jars
                + ". Every module comes from the server build.");
        }
    }

    private static void addIdentities(Set<String> target, PluginMeta meta) {
        target.add(meta.getName().toLowerCase(Locale.ROOT));
        for (String provided : meta.getProvidedPlugins()) target.add(provided.toLowerCase(Locale.ROOT));
    }

    private static final class Prepared {
        final String id;
        final Path path;
        final JarFile jar;
        final PluginFileType<?, ?> type;
        boolean registered;

        Prepared(String id, Path path, JarFile jar, PluginFileType<?, ?> type) {
            this.id = id;
            this.path = path;
            this.jar = jar;
            this.type = type;
        }
    }
}
