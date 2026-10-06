package kr.meteus.core;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Properties;
import kr.meteus.common.db.DatabaseConfig;

/** The server's {@code meteus.properties} (written by tools/run.py): database and control link. */
public record CoreConfig(DatabaseConfig database, int linkPort, byte[] linkSecret) {
    static CoreConfig load(Path serverFolder) throws IOException {
        Path file = serverFolder.resolve("meteus.properties");
        if (!Files.exists(file)) throw new IOException("missing " + file + " (start servers with tools/run.py)");
        Properties p = DatabaseConfig.load(file);
        byte[] secret = Files.readString(serverFolder.resolve(p.getProperty("link.secretFile", "forwarding.secret")))
            .strip().getBytes(StandardCharsets.UTF_8);
        return new CoreConfig(DatabaseConfig.from(p, 4), Integer.parseInt(p.getProperty("link.port", "25600")), secret);
    }
}
