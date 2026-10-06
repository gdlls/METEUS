package kr.meteus.common.db;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeFalse;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import org.junit.jupiter.api.Test;

/** Runs against a real PostgreSQL when -Dmeteus.test.db.url is given; uses a throwaway schema. */
class MigratorTest {
    private static final String URL = System.getProperty("meteus.test.db.url", "");

    @Test
    void bundledMigrationsAreConsecutive() throws Exception {
        List<Migrator.Migration> migrations = Migrator.bundled();
        assertEquals(1, migrations.getFirst().version());
        for (int i = 0; i < migrations.size(); i++) assertEquals(i + 1, migrations.get(i).version());
    }

    @Test
    void migratesOnceAndRejectsEditedFiles() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        String schema = "test_" + UUID.randomUUID().toString().replace("-", "").substring(0, 12);
        try (Connection c = DriverManager.getConnection(URL, System.getProperty("meteus.test.db.user", "meteus"), "")) {
            try {
                List<Migrator.Migration> migrations = Migrator.bundled();
                assertEquals(List.of(1), Migrator.migrate(c, schema, migrations).subList(0, 1));
                assertEquals(List.of(), Migrator.migrate(c, schema, migrations));
                List<String> tables = new ArrayList<>();
                try (Statement st = c.createStatement();
                     ResultSet rs = st.executeQuery("SELECT table_name FROM information_schema.tables WHERE table_schema = '" + schema + "'")) {
                    while (rs.next()) tables.add(rs.getString(1));
                }
                for (String t : List.of("player", "player_rank", "wallet", "coin_ledger", "rating", "stat_counter", "match",
                        "match_player", "kit_layout", "custom_kit", "cosmetic_owned", "cosmetic_equipped", "friend",
                        "friend_request", "block", "guild", "guild_member", "guild_invite", "punishment", "report",
                        "quest_progress", "achievement", "parkour_best", "admin_log", "schema_history")) {
                    assertTrue(tables.contains(t), "missing table " + t);
                }
                Migrator.Migration first = migrations.getFirst();
                List<Migrator.Migration> edited = new ArrayList<>(migrations);
                edited.set(0, new Migrator.Migration(1, first.name(), first.sql() + "\n-- edit", Migrator.sha256(first.sql() + "\n-- edit")));
                assertThrows(SQLException.class, () -> Migrator.migrate(c, schema, edited));
            } finally {
                try (Statement st = c.createStatement()) {
                    st.execute("DROP SCHEMA IF EXISTS " + schema + " CASCADE");
                }
            }
        }
    }
}
