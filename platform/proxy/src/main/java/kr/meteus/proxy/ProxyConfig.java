package kr.meteus.proxy;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import kr.meteus.common.db.DatabaseConfig;

/**
 * {@code meteus.properties} in the proxy folder (written by tools/run.py on every start):
 * database, control link port, the forwarding secret file and routing rules
 * ({@code route.host.<hostname>=<role>}, {@code route.lobby.softCap}).
 */
record ProxyConfig(DatabaseConfig database, int linkPort, byte[] secret, Map<String, String> hostRoles, int lobbySoftCap) {
    static ProxyConfig load(Path folder) throws IOException {
        Properties p = DatabaseConfig.load(folder.resolve("meteus.properties"));
        Path secretFile = folder.resolve(p.getProperty("link.secretFile", "forwarding.secret"));
        byte[] secret = Files.readString(secretFile).strip().getBytes(java.nio.charset.StandardCharsets.UTF_8);
        if (secret.length < 16) throw new IOException("forwarding secret is too short");
        Map<String, String> hosts = new HashMap<>();
        for (String key : p.stringPropertyNames()) {
            if (key.startsWith("route.host.")) hosts.put(key.substring(11).toLowerCase(Locale.ROOT), p.getProperty(key).trim());
        }
        return new ProxyConfig(DatabaseConfig.from(p, 8), Integer.parseInt(p.getProperty("link.port", "25600")), secret,
            Map.copyOf(hosts), Integer.parseInt(p.getProperty("route.lobby.softCap", "120")));
    }
}
