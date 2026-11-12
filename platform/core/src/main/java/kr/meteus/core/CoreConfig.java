package kr.meteus.core;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Properties;
import kr.meteus.common.db.DatabaseConfig;

/**
 * The server's {@code meteus.properties} (written by tools/run.py): database, control link and the
 * soft player cap the proxy fills this instance to ({@code instance.softCap}, 0 = the hard cap).
 */
public record CoreConfig(DatabaseConfig database, int linkPort, byte[] linkSecret, int softCap) {
    static CoreConfig load(Path serverFolder) throws IOException {
        Path file = serverFolder.resolve("meteus.properties");
        if (!Files.exists(file)) throw new IOException("missing " + file + " (start servers with tools/run.py)");
        Properties p = DatabaseConfig.load(file);
        byte[] secret = Files.readString(serverFolder.resolve(p.getProperty("link.secretFile", "forwarding.secret")))
            .strip().getBytes(StandardCharsets.UTF_8);
        return new CoreConfig(DatabaseConfig.from(p, 4), Integer.parseInt(p.getProperty("link.port", "25600")), secret,
            Integer.parseInt(p.getProperty("instance.softCap", "0").trim()));
    }
}
