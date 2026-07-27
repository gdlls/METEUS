package org.qoneq.minestom.proxy;

import org.qoneq.minestom.config.Config;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URISyntaxException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.security.SecureRandom;
import java.util.Base64;
import java.util.Comparator;
import java.util.Locale;
import java.util.Optional;
import java.util.concurrent.TimeUnit;

/**
 * Brings the Velocity proxy up together with the backend so the operator only ever runs this one
 * JAR. The Velocity + ViaVersion/ViaBackwards binaries are <em>embedded</em> in the jar (under
 * {@code proxy-bundle/}, packed at build time by {@code scripts/fetch-proxy-binaries.ps1}); on the
 * first run they are extracted into the install dir, a forwarding secret and {@code velocity.toml}
 * are generated, the running jar is dropped in as the version-bridge plugin, and Velocity is
 * launched as a child process. After that, starting the jar is genuinely turnkey: proxy + Via +
 * backend all come up from one command and 1.20.4+ clients can connect.
 *
 * <p>Split into two calls because the forwarding secret must be known before the backend builds its
 * {@link net.minestom.server.Auth}:
 * <ul>
 *   <li>{@link #prepareRuntime} — extract binaries, resolve/persist the secret, write config files
 *       and the bridge plugin. Returns the resolved secret. Called before auth construction.</li>
 *   <li>{@link #maybeLaunch} — spawn the Velocity child. Called after the backend is listening.</li>
 * </ul>
 *
 * <p>Behaviour:
 * <ul>
 *   <li>Only acts for proxy modes ({@code proxy.type: velocity|meteus}); standalone ({@code none})
 *       is a no-op.</li>
 *   <li>{@code proxy.auto-launch: false} means an external proxy is managed by the operator — the
 *       runtime is left untouched and the secret must come from config.yml.</li>
 *   <li>Existing files are respected: an already-present Velocity jar, Via plugin, or
 *       {@code velocity.toml} is never overwritten, so a hand-tuned runtime keeps working.</li>
 *   <li>If the proxy's bind port is already in use, no duplicate is launched.</li>
 *   <li>A failed or crashed proxy never takes the backend down.</li>
 * </ul>
 */
public final class ProxyLauncher {
    private ProxyLauncher() {
    }

    private static volatile Process child;

    private static final String BUNDLE_VELOCITY = "/proxy-bundle/velocity.jar";
    private static final String BUNDLE_VIAVERSION = "/proxy-bundle/plugins/ViaVersion.jar";
    private static final String BUNDLE_VIABACKWARDS = "/proxy-bundle/plugins/ViaBackwards.jar";
    private static final String BRIDGE_PLUGIN_NAME = "meteus-version-bridge.jar";

    /**
     * Prepares the embedded proxy runtime and returns the forwarding secret the backend must use
     * for modern forwarding. For standalone or operator-managed (auto-launch off) modes this is a
     * pass-through that simply returns the configured secret.
     */
    public static String prepareRuntime(Config config, ProxySettings settings) {
        String configuredSecret = settings.forwardingSecret();

        if (settings.mode() != ProxyMode.VELOCITY && settings.mode() != ProxyMode.METEUS) {
            return configuredSecret;
        }
        if (!config.getBoolean("proxy.auto-launch", true)) {
            // External proxy: the operator runs Velocity themselves and sets the secret in config.
            return configuredSecret;
        }

        Path dir = Paths.get(config.getString("proxy.install-dir", "proxy-runtime"));
        Path plugins = dir.resolve("plugins");
        try {
            Files.createDirectories(plugins);
        } catch (IOException e) {
            System.err.println("[PROXY] Could not create install dir '" + dir + "': " + e.getMessage()
                    + " — backend will run without the embedded proxy.");
            return configuredSecret;
        }

        extractBundledBinaries(dir, plugins);
        if (findVelocityJar(dir).isEmpty()) {
            // Do not manufacture a secret and pretend the proxy is usable. The auth
            // factory will reject an empty secret, keeping this deployment closed.
            return configuredSecret;
        }
        installBridgePlugin(plugins);
        String secret = ensureForwardingSecret(dir, configuredSecret);
        writeVelocityTomlIfAbsent(dir, config);
        return secret;
    }

    /**
     * Extracts the embedded Velocity jar and Via plugins into the install dir, but only when no
     * copy is already present — a runtime previously prepared by {@code prepare-proxy-runtime.ps1}
     * (possibly with newer Via builds) is left as-is.
     */
    private static void extractBundledBinaries(Path dir, Path plugins) {
        if (findVelocityJar(dir).isEmpty()) {
            if (extractResource(BUNDLE_VELOCITY, dir.resolve("velocity.jar"))) {
                System.out.println("[PROXY] Extracted embedded Velocity into " + dir);
            } else {
                System.err.println("[PROXY] No embedded Velocity jar found in this build and none present in '"
                        + dir + "'. The backend expects a proxy in front of it but cannot launch one. "
                        + "Rebuild with scripts/fetch-proxy-binaries.ps1, or set proxy.type: none for standalone.");
            }
        }
        if (!hasPluginJar(plugins, "viaversion")) {
            if (extractResource(BUNDLE_VIAVERSION, plugins.resolve("ViaVersion.jar"))) {
                System.out.println("[PROXY] Extracted embedded ViaVersion plugin.");
            }
        }
        if (!hasPluginJar(plugins, "viabackwards")) {
            if (extractResource(BUNDLE_VIABACKWARDS, plugins.resolve("ViaBackwards.jar"))) {
                System.out.println("[PROXY] Extracted embedded ViaBackwards plugin.");
            }
        }
    }

    /**
     * Drops the running jar in as the Velocity version-bridge plugin (it carries
     * {@code velocity-plugin.json}). Always refreshed so the bridge matches the backend build.
     */
    private static void installBridgePlugin(Path plugins) {
        Optional<Path> self = locateRunningJar();
        if (self.isEmpty()) {
            System.out.println("[PROXY] Not running from a jar (dev mode) — leaving any existing "
                    + BRIDGE_PLUGIN_NAME + " in place.");
            return;
        }
        try {
            Files.copy(self.get(), plugins.resolve(BRIDGE_PLUGIN_NAME), StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            System.err.println("[PROXY] Could not install the version-bridge plugin: " + e.getMessage());
        }
    }

    /**
     * Resolves the shared forwarding secret and makes sure {@code forwarding.secret} (which Velocity
     * reads) holds it. Priority: the configured secret, then an existing secret file, then a freshly
     * generated one. This keeps an existing deployment's secret and bootstraps a fresh one with no
     * manual step.
     */
    private static String ensureForwardingSecret(Path dir, String configuredSecret) {
        Path secretFile = dir.resolve("forwarding.secret");
        String secret = null;

        if (configuredSecret != null && !configuredSecret.isBlank()) {
            secret = configuredSecret.trim();
        } else if (Files.isRegularFile(secretFile)) {
            try {
                String existing = Files.readString(secretFile, StandardCharsets.UTF_8).trim();
                if (!existing.isBlank()) {
                    secret = existing;
                }
            } catch (IOException ignored) {
                // Fall through to generating a new one.
            }
        }
        if (secret == null) {
            secret = generateSecret();
            System.out.println("[PROXY] Generated a new forwarding secret for the embedded proxy.");
        }

        try {
            String onDisk = Files.isRegularFile(secretFile)
                    ? Files.readString(secretFile, StandardCharsets.UTF_8).trim() : null;
            if (!secret.equals(onDisk)) {
                Files.writeString(secretFile, secret, StandardCharsets.UTF_8);
            }
        } catch (IOException e) {
            System.err.println("[PROXY] Could not write forwarding.secret: " + e.getMessage());
        }
        return secret;
    }

    private static String generateSecret() {
        byte[] bytes = new byte[32];
        new SecureRandom().nextBytes(bytes);
        return Base64.getEncoder().encodeToString(bytes);
    }

    /** Writes a Velocity config derived from config.yml, but never clobbers an existing one. */
    private static void writeVelocityTomlIfAbsent(Path dir, Config config) {
        Path toml = dir.resolve("velocity.toml");
        if (Files.exists(toml)) {
            return;
        }

        int bindPort = config.getInt("proxy.bind-port", 25565);
        int backendPort = config.getInt("server.port", 25566);
        boolean onlineMode = config.getBoolean("proxy.velocity.online-mode", true);
        boolean forceKeyAuth = config.getBoolean("proxy.velocity.force-key-authentication", true);
        boolean preventClientProxy = config.getBoolean("proxy.velocity.prevent-client-proxy-connections", false);
        String pingPassthrough = config.getString("proxy.velocity.ping-passthrough", "DESCRIPTION");
        boolean haproxy = config.getBoolean("proxy.haproxy-protocol", false);

        String content = """
                config-version = "2.7"
                bind = "0.0.0.0:%d"
                motd = "<gold>METEUS</gold> <gray>[1.20.4+ via Velocity]</gray>"
                show-max-players = %d
                online-mode = %b
                force-key-authentication = %b
                prevent-client-proxy-connections = %b
                player-info-forwarding-mode = "modern"
                forwarding-secret-file = "forwarding.secret"
                announce-forge = false
                kick-existing-players = false
                ping-passthrough = "%s"
                sample-players-in-ping = false
                enable-player-address-logging = true

                [servers]
                lobby = "127.0.0.1:%d"
                try = [
                    "lobby"
                ]

                [forced-hosts]

                [advanced]
                compression-threshold = 256
                compression-level = -1
                login-ratelimit = 3000
                connection-timeout = 5000
                read-timeout = 30000
                haproxy-protocol = %b
                tcp-fast-open = false
                bungee-plugin-message-channel = true
                show-ping-requests = false
                failover-on-unexpected-server-disconnect = true
                announce-proxy-commands = true
                log-command-executions = false
                log-player-connections = true
                accepts-transfers = false
                enable-reuse-port = false
                command-rate-limit = 50
                forward-commands-if-rate-limited = true
                kick-after-rate-limited-commands = 0
                tab-complete-rate-limit = 10
                kick-after-rate-limited-tab-completes = 0

                [query]
                enabled = false
                port = %d
                map = "Velocity"
                show-plugins = false
                """.formatted(bindPort, config.getInt("server.max-players", 2026),
                onlineMode, forceKeyAuth, preventClientProxy,
                pingPassthrough, backendPort, haproxy, bindPort);

        try {
            Files.writeString(toml, content, StandardCharsets.UTF_8);
            System.out.println("[PROXY] Wrote " + toml);
        } catch (IOException e) {
            System.err.println("[PROXY] Could not write velocity.toml: " + e.getMessage());
        }
    }

    /** Launches the embedded Velocity proxy when appropriate. Call after the backend is listening. */
    public static void maybeLaunch(Config config, ProxySettings settings) {
        // Standalone / non-Velocity modes never spawn a proxy.
        if (settings.mode() != ProxyMode.VELOCITY && settings.mode() != ProxyMode.METEUS) {
            return;
        }
        if (!config.getBoolean("proxy.auto-launch", true)) {
            System.out.println("[PROXY] auto-launch disabled (proxy.auto-launch: false) — start the proxy yourself.");
            return;
        }

        String installDir = config.getString("proxy.install-dir", "proxy-runtime");
        Path dir = Paths.get(installDir);
        Optional<Path> jar = findVelocityJar(dir);
        if (jar.isEmpty()) {
            System.out.println("[PROXY] No velocity*.jar in '" + installDir + "' — backend runs without a bundled proxy. "
                    + "(Rebuild so the proxy is embedded, or set proxy.type: none for standalone.)");
            return;
        }

        int bindPort = config.getInt("proxy.bind-port", 25565);
        if (isPortInUse(bindPort)) {
            System.out.println("[PROXY] Port :" + bindPort + " already in use — assuming a proxy is already running; "
                    + "not launching another.");
            return;
        }

        launch(dir, jar.get(), bindPort);
    }

    private static Optional<Path> findVelocityJar(Path dir) {
        if (!Files.isDirectory(dir)) {
            return Optional.empty();
        }
        try (var stream = Files.list(dir)) {
            return stream
                    .filter(Files::isRegularFile)
                    .filter(p -> {
                        String n = p.getFileName().toString().toLowerCase(Locale.ROOT);
                        return n.startsWith("velocity") && n.endsWith(".jar");
                    })
                    // Highest filename wins, so a newer "velocity-3.4.0-567.jar" supersedes "-566".
                    .max(Comparator.comparing(p -> p.getFileName().toString()));
        } catch (IOException e) {
            return Optional.empty();
        }
    }

    /** True when {@code plugins/} already contains a jar whose name starts with the given prefix. */
    private static boolean hasPluginJar(Path plugins, String namePrefix) {
        if (!Files.isDirectory(plugins)) {
            return false;
        }
        try (var stream = Files.list(plugins)) {
            return stream.anyMatch(p -> {
                String n = p.getFileName().toString().toLowerCase(Locale.ROOT);
                return n.startsWith(namePrefix) && n.endsWith(".jar");
            });
        } catch (IOException e) {
            return false;
        }
    }

    private static boolean extractResource(String resourcePath, Path dest) {
        try (InputStream in = ProxyLauncher.class.getResourceAsStream(resourcePath)) {
            if (in == null) {
                return false;
            }
            Files.createDirectories(dest.getParent());
            Files.copy(in, dest, StandardCopyOption.REPLACE_EXISTING);
            return true;
        } catch (IOException e) {
            System.err.println("[PROXY] Failed to extract " + resourcePath + ": " + e.getMessage());
            return false;
        }
    }

    /** Locates the jar this code is running from, or empty when running from a classes dir (dev). */
    private static Optional<Path> locateRunningJar() {
        try {
            URL location = ProxyLauncher.class.getProtectionDomain().getCodeSource().getLocation();
            if (location == null) {
                return Optional.empty();
            }
            Path path = Paths.get(location.toURI());
            if (Files.isRegularFile(path) && path.toString().toLowerCase(Locale.ROOT).endsWith(".jar")) {
                return Optional.of(path);
            }
            // Dev fallback: running from target/classes — use the packaged jar in target/ if built.
            Path target = path.getParent();
            if (target != null && Files.isDirectory(target)) {
                try (var stream = Files.list(target)) {
                    return stream
                            .filter(p -> {
                                String n = p.getFileName().toString().toLowerCase(Locale.ROOT);
                                return n.startsWith("minestom-pvp") && n.endsWith(".jar");
                            })
                            .findFirst();
                }
            }
            return Optional.empty();
        } catch (URISyntaxException | IOException e) {
            return Optional.empty();
        }
    }

    private static void launch(Path dir, Path jar, int bindPort) {
        ProcessBuilder pb = new ProcessBuilder(javaExecutable(), "-jar", jar.getFileName().toString());
        pb.directory(dir.toFile());
        pb.redirectErrorStream(true);
        File log = dir.resolve("proxy.log").toFile();
        pb.redirectOutput(ProcessBuilder.Redirect.to(log));
        try {
            Process p = pb.start();
            child = p;
            System.out.println("[PROXY] Launched Velocity: " + jar.getFileName() + " (pid=" + p.pid()
                    + "). Players connect on :" + bindPort + ". Proxy logs -> " + log.getPath());
            Runtime.getRuntime().addShutdownHook(new Thread(ProxyLauncher::shutdown, "ProxyLauncher-Shutdown"));
            p.onExit().thenAccept(proc -> System.out.println(
                    "[PROXY] Velocity child exited (code " + proc.exitValue() + "); see " + log.getPath()));
        } catch (IOException e) {
            System.err.println("[PROXY] Failed to launch Velocity child: " + e.getMessage()
                    + " — backend continues without a bundled proxy.");
        }
    }

    /** Stops the child proxy if one is running. Invoked by the shutdown hook. */
    public static void shutdown() {
        Process p = child;
        if (p != null && p.isAlive()) {
            System.out.println("[PROXY] Stopping Velocity child (pid=" + p.pid() + ")...");
            p.destroy();
            try {
                if (!p.waitFor(8, TimeUnit.SECONDS)) {
                    p.destroyForcibly();
                }
            } catch (InterruptedException e) {
                p.destroyForcibly();
                Thread.currentThread().interrupt();
            }
        }
    }

    /** Resolves the {@code java} binary of the running JVM so the child uses the same Java. */
    private static String javaExecutable() {
        String home = System.getProperty("java.home");
        if (home != null && !home.isBlank()) {
            Path bin = Paths.get(home, "bin", isWindows() ? "java.exe" : "java");
            if (Files.isExecutable(bin)) {
                return bin.toString();
            }
        }
        return "java";
    }

    private static boolean isWindows() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
    }

    /** True when something already accepts connections on {@code 127.0.0.1:port}. */
    private static boolean isPortInUse(int port) {
        try (Socket s = new Socket()) {
            s.connect(new InetSocketAddress("127.0.0.1", port), 300);
            return true;
        } catch (IOException e) {
            return false;
        }
    }
}
