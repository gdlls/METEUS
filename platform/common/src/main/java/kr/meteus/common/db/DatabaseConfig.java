package kr.meteus.common.db;

import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Properties;
import java.util.regex.Pattern;

/**
 * Connection settings, read from the instance's {@code meteus.properties} (written by tools/run.py,
 * never committed): {@code db.url}, {@code db.user}, {@code db.password}, {@code db.schema},
 * {@code db.pool}.
 */
public record DatabaseConfig(String url, String user, String password, String schema, int poolSize) {
    private static final Pattern SCHEMA_NAME = Pattern.compile("[a-z_][a-z0-9_]{0,62}");

    public DatabaseConfig {
        if (url == null || !url.startsWith("jdbc:postgresql://")) throw new IllegalArgumentException("db.url must be a jdbc:postgresql:// url");
        if (schema == null || !SCHEMA_NAME.matcher(schema).matches()) throw new IllegalArgumentException("db.schema is not a plain lower-case name: " + schema);
        if (poolSize < 1 || poolSize > 32) throw new IllegalArgumentException("db.pool must be 1..32");
        password = password == null ? "" : password;
    }

    public static DatabaseConfig from(Properties properties, int defaultPool) {
        return new DatabaseConfig(
            properties.getProperty("db.url"),
            properties.getProperty("db.user", "meteus"),
            properties.getProperty("db.password", ""),
            properties.getProperty("db.schema", "net"),
            Integer.parseInt(properties.getProperty("db.pool", Integer.toString(defaultPool))));
    }

    public static Properties load(Path file) throws IOException {
        Properties properties = new Properties();
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            properties.load(reader);
        }
        return properties;
    }

    @Override
    public String toString() { // never print the password
        return "DatabaseConfig[url=" + url + ", user=" + user + ", schema=" + schema + ", pool=" + poolSize + "]";
    }
}
