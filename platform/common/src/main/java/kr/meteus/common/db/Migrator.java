package kr.meteus.common.db;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Numbered SQL migrations, applied once each under a PostgreSQL advisory lock so the proxy and all
 * servers can start together. The files live in {@code meteus/db/} and are listed in order in
 * {@code meteus/db/index.txt}. An applied migration whose file changed afterwards stops the start.
 */
public final class Migrator {
    public record Migration(int version, String name, String sql, String checksum) {}

    private static final String INDEX = "meteus/db/index.txt";
    private static final Pattern FILE = Pattern.compile("V(\\d{3})__([a-z0-9_]+)\\.sql");
    private static final long LOCK_KEY = 0x6D65746575734442L; // "meteusDB"

    private Migrator() {
    }

    public static List<Migration> bundled() throws IOException {
        ClassLoader loader = Migrator.class.getClassLoader();
        List<Migration> migrations = new ArrayList<>();
        String index;
        try (InputStream in = loader.getResourceAsStream(INDEX)) {
            if (in == null) throw new IOException("missing " + INDEX);
            index = new String(in.readAllBytes(), StandardCharsets.UTF_8);
        }
        int previous = 0;
        for (String line : index.split("\\R")) {
            String file = line.strip();
            if (file.isEmpty() || file.startsWith("#")) continue;
            Matcher m = FILE.matcher(file);
            if (!m.matches()) throw new IOException("bad migration file name " + file);
            int version = Integer.parseInt(m.group(1));
            if (version != previous + 1) throw new IOException("migration versions must be consecutive: " + file);
            previous = version;
            try (InputStream in = loader.getResourceAsStream("meteus/db/" + file)) {
                if (in == null) throw new IOException("missing meteus/db/" + file);
                String sql = new String(in.readAllBytes(), StandardCharsets.UTF_8).replace("\r\n", "\n");
                migrations.add(new Migration(version, m.group(2), sql, sha256(sql)));
            }
        }
        return migrations;
    }

    /** Brings {@code schema} up to date and returns the versions applied by this call. */
    public static List<Integer> migrate(Connection connection, String schema, List<Migration> migrations) throws SQLException {
        try (Statement st = connection.createStatement()) {
            st.execute("SELECT pg_advisory_lock(" + LOCK_KEY + ")");
        }
        try {
            try (Statement st = connection.createStatement()) {
                st.execute("CREATE SCHEMA IF NOT EXISTS " + schema);
                st.execute("SET search_path TO " + schema);
                st.execute("CREATE TABLE IF NOT EXISTS schema_history ("
                    + "version int PRIMARY KEY, name text NOT NULL, checksum text NOT NULL, "
                    + "applied_at timestamptz NOT NULL DEFAULT now())");
            }
            Map<Integer, String> applied = new LinkedHashMap<>();
            try (Statement st = connection.createStatement();
                 ResultSet rs = st.executeQuery("SELECT version, checksum FROM schema_history ORDER BY version")) {
                while (rs.next()) applied.put(rs.getInt(1), rs.getString(2));
            }
            for (Map.Entry<Integer, String> entry : applied.entrySet()) {
                Migration known = migrations.stream().filter(m -> m.version() == entry.getKey()).findFirst().orElse(null);
                if (known == null) throw new SQLException("database has migration " + entry.getKey() + " that this build does not know (newer build ran?)");
                if (!known.checksum().equals(entry.getValue())) throw new SQLException("migration " + entry.getKey() + " was changed after it was applied");
            }
            List<Integer> done = new ArrayList<>();
            for (Migration migration : migrations) {
                if (applied.containsKey(migration.version())) continue;
                Database.inTransaction(connection, c -> {
                    try (Statement st = c.createStatement()) {
                        st.execute(migration.sql());
                    }
                    try (PreparedStatement ps = c.prepareStatement("INSERT INTO schema_history(version, name, checksum) VALUES (?, ?, ?)")) {
                        ps.setInt(1, migration.version());
                        ps.setString(2, migration.name());
                        ps.setString(3, migration.checksum());
                        ps.executeUpdate();
                    }
                    return null;
                });
                done.add(migration.version());
            }
            return done;
        } finally {
            try (Statement st = connection.createStatement()) {
                st.execute("SELECT pg_advisory_unlock(" + LOCK_KEY + ")");
            }
        }
    }

    static String sha256(String text) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8)));
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }
}
