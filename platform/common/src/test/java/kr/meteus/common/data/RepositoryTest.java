package kr.meteus.common.data;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeFalse;

import java.sql.Statement;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.UUID;
import kr.meteus.common.db.Database;
import kr.meteus.common.db.DatabaseConfig;
import kr.meteus.common.db.Migrator;
import kr.meteus.common.rank.Rank;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** Repository SQL against a real PostgreSQL (-Dmeteus.test.db.url), in a throwaway schema. */
class RepositoryTest {
    private static final String URL = System.getProperty("meteus.test.db.url", "");
    private static Database db;
    private static String schema;

    @BeforeAll
    static void open() throws Exception {
        if (URL.isBlank()) return;
        schema = "test_" + UUID.randomUUID().toString().replace("-", "").substring(0, 12);
        db = Database.open(new DatabaseConfig(URL, System.getProperty("meteus.test.db.user", "meteus"), "", schema, 2), "test");
        var migrations = Migrator.bundled();
        db.blocking(c -> Migrator.migrate(c, schema, migrations));
    }

    @AfterAll
    static void close() throws Exception {
        if (db == null) return;
        db.blocking(c -> {
            try (Statement st = c.createStatement()) {
                st.execute("DROP SCHEMA " + schema + " CASCADE");
            }
            return null;
        });
        db.close();
    }

    private static UUID player(String name) throws Exception {
        UUID uuid = UUID.randomUUID();
        new PlayerRepository(db).recordLogin(uuid, name, "skin", "sig", "127.0.0.1").get();
        return uuid;
    }

    private static UUID playerWithoutWallet(String name) throws Exception {
        UUID uuid = UUID.randomUUID();
        db.blocking(c -> {
            try (java.sql.PreparedStatement ps = c.prepareStatement(
                    "INSERT INTO player (uuid, name) VALUES (?, ?)")) {
                ps.setObject(1, uuid);
                ps.setString(2, name);
                ps.executeUpdate();
            }
            return null;
        });
        return uuid;
    }

    @Test
    void loginRanksAndSettings() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        PlayerRepository players = new PlayerRepository(db);
        UUID uuid = player("Alpha");
        players.recordLogin(uuid, "AlphaRenamed", null, null, "127.0.0.2").get(); // keeps the skin
        PlayerRecord record = players.load(uuid).get().orElseThrow();
        assertEquals("AlphaRenamed", record.name());
        assertEquals("skin", record.skinValue());
        assertEquals(0, record.coins());
        assertEquals(Rank.DEFAULT, record.rank(Instant.now()));

        players.grantRank(uuid, Rank.VIP, "console", null, null).get();
        players.grantRank(uuid, Rank.ADMIN, "console", null, Instant.now().plus(Duration.ofHours(1))).get();
        assertEquals(Rank.ADMIN, players.load(uuid).get().orElseThrow().rank(Instant.now()));
        assertEquals(Rank.VIP, players.load(uuid).get().orElseThrow().rank(Instant.now().plus(Duration.ofHours(2))));
        assertTrue(players.revokeRank(uuid, Rank.ADMIN, null).get());

        players.saveSettings(uuid, record.settings().with(PlayerSettings.Key.SHOW_TIER, false)
            .with(PlayerSettings.Key.PRIVATE_MESSAGES, PlayerSettings.Audience.FRIENDS)).get();
        PlayerSettings settings = players.load(uuid).get().orElseThrow().settings();
        assertFalse(settings.flag(PlayerSettings.Key.SHOW_TIER));
        assertEquals(PlayerSettings.Audience.FRIENDS, settings.audience(PlayerSettings.Key.PRIVATE_MESSAGES));
        assertTrue(settings.flag(PlayerSettings.Key.SOUND_EFFECTS));
        assertEquals(uuid, players.findByName("alpharenamed").get().orElseThrow().uuid());
    }

    @Test
    void bansByUuidOrAddress() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        PunishmentRepository punishments = new PunishmentRepository(db);
        UUID uuid = player("Bad");
        assertTrue(punishments.activeBan(uuid, "10.0.0.1").get().isEmpty());
        punishments.issue(uuid, null, PunishmentRepository.Kind.BAN, "핵", null, Instant.now().plus(Duration.ofDays(1))).get();
        assertEquals("핵", punishments.activeBan(uuid, "10.0.0.1").get().orElseThrow().reason());
        punishments.issue(null, "10.0.0.9", PunishmentRepository.Kind.BAN, "부계정", null, null).get();
        assertTrue(punishments.activeBan(UUID.randomUUID(), "10.0.0.9").get().orElseThrow().permanent());
        assertEquals(1, punishments.revoke(uuid, PunishmentRepository.Kind.BAN, null, "해제").get());
        assertTrue(punishments.activeBan(uuid, "10.0.0.1").get().isEmpty());
        punishments.issue(uuid, null, PunishmentRepository.Kind.MUTE, "욕설", null, Instant.now().minusSeconds(1)).get();
        assertTrue(punishments.activeMute(uuid).get().isEmpty()); // already expired
    }

    @Test
    void friendsRequestsAndBlocks() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        SocialRepository social = new SocialRepository(db);
        UUID a = player("Ann"), b = player("Bob"), c = player("Cid");
        assertEquals(SocialRepository.RequestResult.SENT, social.request(a, b).get());
        assertEquals(SocialRepository.RequestResult.ALREADY_SENT, social.request(a, b).get());
        assertEquals(List.of("Ann"), social.incomingRequests(b).get().stream().map(SocialRepository.Friend::name).toList());
        assertTrue(social.accept(b, a).get());
        assertTrue(social.areFriends(a, b).get());
        assertEquals(SocialRepository.RequestResult.ALREADY_FRIENDS, social.request(b, a).get());
        assertEquals(SocialRepository.RequestResult.SENT, social.request(c, a).get());
        assertEquals(SocialRepository.RequestResult.ACCEPTED_THEIRS, social.request(a, c).get());
        assertEquals(List.of("Bob", "Cid"), social.friends(a).get().stream().map(SocialRepository.Friend::name).toList());
        assertTrue(social.block(b, a).get());
        assertFalse(social.areFriends(a, b).get());
        assertEquals(SocialRepository.RequestResult.BLOCKED, social.request(a, b).get());
        assertTrue(social.blockedEitherWay(a, b).get());
    }

    @Test
    void walletChangesOnceAndNeverGoesNegative() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        Wallets wallets = new Wallets(db);
        UUID uuid = player("Rich");
        assertEquals(100L, wallets.change(uuid, 100, "test", "r1").get().getAsLong());
        assertTrue(wallets.change(uuid, 100, "test", "r1").get().isEmpty()); // same ref
        assertTrue(wallets.change(uuid, -500, "shop", "r2").get().isEmpty()); // cannot afford
        assertEquals(60L, wallets.change(uuid, -40, "shop", "r3").get().getAsLong());
        assertEquals(60L, wallets.balance(uuid).get());
    }

    @Test
    void cosmeticIsPaidOnceAndOnlyWhenAffordable() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        Wallets wallets = new Wallets(db);
        CosmeticRepository cosmetics = new CosmeticRepository(db);
        UUID uuid = player("Shopper");
        wallets.change(uuid, 150, "test", "seed").get();
        assertEquals(CosmeticRepository.Purchase.NOT_ENOUGH_COINS, cosmetics.buy(uuid, "trail", "trail_void", 2500).get());
        assertFalse(cosmetics.load(uuid).get().owned().contains("trail_void")); // rolled back with the payment
        assertEquals(CosmeticRepository.Purchase.OK, cosmetics.buy(uuid, "trail", "trail_hearts", 100).get());
        assertEquals(CosmeticRepository.Purchase.ALREADY_OWNED, cosmetics.buy(uuid, "trail", "trail_hearts", 100).get());
        assertEquals(50L, wallets.balance(uuid).get());
        var loaded = cosmetics.load(uuid).get();
        assertTrue(loaded.owned().contains("trail_hearts"));
        assertEquals("trail_hearts", loaded.equipped().get("trail"));
        cosmetics.equip(uuid, "trail", null).get();
        assertFalse(cosmetics.load(uuid).get().equipped().containsKey("trail"));
    }

    @Test
    void parkourKeepsTheBestTime() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        ParkourRepository parkour = new ParkourRepository(db);
        UUID fast = player("Fast"), slow = player("Slow");
        var first = parkour.submit(slow, "hub", 30_000).get();
        assertTrue(first.improved() && first.previous() == null);
        assertFalse(parkour.submit(slow, "hub", 31_000).get().improved());
        var better = parkour.submit(slow, "hub", 25_000).get();
        assertTrue(better.improved());
        assertEquals(30_000, better.previous());
        parkour.submit(fast, "hub", 12_345).get();
        var top = parkour.top("hub", 10).get();
        assertEquals("Fast", top.getFirst().name());
        assertEquals(25_000L, top.get(1).value());
        assertEquals(2, parkour.standing(null, "slow", "hub").get().orElseThrow().place());
    }

    @Test
    void questCompletesAndPaysOncePerPeriod() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        QuestRepository quests = new QuestRepository(db);
        Wallets wallets = new Wallets(db);
        UUID uuid = player("Quester");
        long coins = wallets.balance(uuid).get();
        assertFalse(quests.add(uuid, "bw_beds", "W2026-10-16", 1, 2, 500).get().completed());
        var done = quests.add(uuid, "bw_beds", "W2026-10-16", 5, 2, 500).get();
        assertTrue(done.completed());
        assertEquals(2, done.progress());
        assertFalse(quests.add(uuid, "bw_beds", "W2026-10-16", 1, 2, 500).get().completed()); // already done
        assertEquals(coins + 500, wallets.balance(uuid).get());
        assertTrue(quests.add(uuid, "bw_beds", "W2026-10-23", 2, 2, 500).get().completed()); // next week again
        assertTrue(quests.load(uuid, List.<String[]>of(new String[] {"bw_beds", "W2026-10-16"})).get().get("bw_beds").completed());
        // Two challenges a day at most; the third is refused and pays nothing.
        assertTrue(quests.challenge(uuid, "defensive", "2026-10-17", "m1", 2, 100).get());
        assertTrue(quests.challenge(uuid, "offensive", "2026-10-17", "m1", 2, 100).get());
        assertFalse(quests.challenge(uuid, "support", "2026-10-17", "m1", 2, 100).get());
        assertEquals(2, quests.challengesDone(uuid, "2026-10-17").get());
        assertEquals(coins + 500 + 500 + 200, wallets.balance(uuid).get());
    }

    @Test
    void matchIsRecordedOnce() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        StatsRepository stats = new StatsRepository(db);
        UUID a = player("Win"), b = player("Lose");
        UUID matchId = UUID.randomUUID();
        Instant now = Instant.now();
        var match = new StatsRepository.Match(matchId, "pvp:sword", "duel", "pvp-1", now.minusSeconds(60), now, "{}", List.of(
            new StatsRepository.Participant(a, null, 1, "pvp:sword", 1000, 1016, true,
                List.of(new StatsRepository.Counter("pvp", "kills", StatsRepository.Op.ADD, 1),
                    new StatsRepository.Counter("pvp", "best_streak", StatsRepository.Op.MAX, 3)), 1),
            new StatsRepository.Participant(b, null, 2, "pvp:sword", 1000, 984, false,
                List.of(new StatsRepository.Counter("pvp", "deaths", StatsRepository.Op.ADD, 1)), 0)));
        assertTrue(stats.record(match).get());
        assertFalse(stats.record(match).get()); // a spool retry changes nothing
        assertEquals(1016, stats.ratings(a, "pvp:").get().get("pvp:sword").elo());
        assertEquals(1, stats.ratings(a, "pvp:").get().get("pvp:sword").wins());
        assertEquals(1L, stats.counters(a, "pvp").get().get("kills"));
        assertEquals(1L, new Wallets(db).balance(a).get());
        stats.apply(a, List.of(new StatsRepository.Counter("pvp", "best_streak", StatsRepository.Op.MAX, 2))).get();
        assertEquals(3L, stats.counters(a, "pvp").get().get("best_streak"));
        assertEquals("Win", stats.topCounters("pvp", "kills", 5).get().getFirst().name());
        var standing = stats.standing(null, "WIN", "pvp", "kills").get().orElseThrow();
        assertEquals(a, standing.uuid());
        assertEquals(1, standing.place());
        assertTrue(stats.standing(b, null, "pvp", "kills").get().isEmpty());
    }

    @Test
    void loginReturnsTheWholeProfileInOneQuery() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        PlayerRepository players = new PlayerRepository(db);
        PunishmentRepository punishments = new PunishmentRepository(db);
        SocialRepository social = new SocialRepository(db);
        UUID uuid = UUID.randomUUID(), blocked = player("Blocked");
        PlayerRepository.LoginState first = players.login(uuid, "One", "skin", "sig", "10.1.1.1").get();
        assertTrue(first.ban().isEmpty());
        assertEquals("One", first.profile().record().name());
        assertEquals(0, first.profile().record().coins());
        assertTrue(first.profile().blocked().isEmpty());

        players.grantRank(uuid, Rank.VIP, "purchase", null, null).get();
        new Wallets(db).change(uuid, 250, "test", "seed").get();
        punishments.issue(uuid, null, PunishmentRepository.Kind.MUTE, "욕설", null, Instant.now().plus(Duration.ofHours(1))).get();
        social.block(uuid, blocked).get();
        PlayerRepository.LoginState second = players.login(uuid, "OneRenamed", null, null, "10.1.1.2").get();
        assertEquals("OneRenamed", second.profile().record().name());
        assertEquals("skin", second.profile().record().skinValue()); // kept when the login has none
        assertEquals(250, second.profile().record().coins());
        assertEquals(Rank.VIP, second.profile().record().rank(Instant.now()));
        assertEquals("욕설", second.profile().mute().reason());
        assertEquals(java.util.Set.of(blocked), second.profile().blocked());

        punishments.issue(uuid, null, PunishmentRepository.Kind.BAN, "핵", null, null).get();
        assertEquals("핵", players.login(uuid, "One", null, null, "10.9.9.9").get().ban().orElseThrow().reason());
        // The fallback a backend uses when it was not handed a push: one query, same content.
        ProfileSnapshot loaded = players.loadFull(uuid).get().orElseThrow();
        assertEquals(250, loaded.record().coins());
        assertEquals("욕설", loaded.mute().reason());
        assertEquals(java.util.Set.of(blocked), loaded.blocked());
        assertTrue(players.login(UUID.randomUUID(), "Fresh", null, null, "10.2.2.2").get().ban().isEmpty());
    }

    @Test
    void profileSnapshotSurvivesTheControlLink() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        PlayerRepository players = new PlayerRepository(db);
        UUID uuid = player("Linky");
        players.grantRank(uuid, Rank.VIP, "purchase", null, Instant.now().plus(Duration.ofDays(3))).get();
        new Wallets(db).change(uuid, 777, "test", "seed").get();
        ProfileSnapshot snapshot = players.loadFull(uuid).get().orElseThrow();
        ProfileSnapshot copy = ProfileSnapshot.fromJson(snapshot.toJson());
        assertEquals(snapshot.record().uuid(), copy.record().uuid());
        assertEquals(snapshot.record().name(), copy.record().name());
        assertEquals(snapshot.record().coins(), copy.record().coins());
        assertEquals(snapshot.record().ranks().getFirst().rank(), copy.record().ranks().getFirst().rank());
        assertEquals(snapshot.record().ranks().getFirst().expiresAt(), copy.record().ranks().getFirst().expiresAt());
        assertTrue(copy.blocked().isEmpty());
        assertTrue(copy.mute() == null);
    }

    @Test
    void questProgressFlushesInBatches() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        QuestRepository quests = new QuestRepository(db);
        Wallets wallets = new Wallets(db);
        UUID a = player("BatchA"), b = player("BatchB");
        var first = quests.flush(List.of(
            new QuestRepository.Delta(a, "bw_beds", "2026-10-24", 1, 2, 500),
            new QuestRepository.Delta(b, "bw_beds", "2026-10-24", 5, 2, 500))).get();
        assertEquals(List.of(new QuestRepository.Completed(b, "bw_beds")), first); // only B reached the goal
        assertEquals(0L, wallets.balance(a).get());
        assertEquals(500L, wallets.balance(b).get());
        // More progress for A reaches the goal; a repeated flush of the same delta pays nothing twice.
        assertEquals(List.of(new QuestRepository.Completed(a, "bw_beds")),
            quests.flush(List.of(new QuestRepository.Delta(a, "bw_beds", "2026-10-24", 9, 2, 500))).get());
        assertEquals(500L, wallets.balance(a).get());
        assertTrue(quests.flush(List.of(new QuestRepository.Delta(a, "bw_beds", "2026-10-24", 9, 2, 500))).get().isEmpty());
        assertEquals(500L, wallets.balance(a).get());
        assertEquals(2, quests.load(a, List.<String[]>of(new String[] {"bw_beds", "2026-10-24"})).get().get("bw_beds").progress());
    }

    @Test
    void spendingFailsWithoutWalletRowOrBalance() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        Wallets wallets = new Wallets(db);
        UUID ghost = playerWithoutWallet("Ghost"); // exists in player, but no wallet row
        assertTrue(wallets.change(ghost, -50, "test", "r_ghost").get().isEmpty());
        assertEquals(0L, wallets.balance(ghost).get());

        assertEquals(10L, wallets.change(ghost, 10, "test", "earn").get().getAsLong());
        assertEquals(0L, wallets.change(ghost, -10, "test", "spend").get().getAsLong());
        assertTrue(wallets.change(ghost, -1, "test", "overspend").get().isEmpty());
    }

    @Test
    void changeAllHandlesSixteenUsersAndMissingRowsAndDuplicates() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        Wallets wallets = new Wallets(db);
        java.util.List<UUID> users = new java.util.ArrayList<>();
        for (int i = 0; i < 16; i++) {
            users.add(i % 2 == 0 ? player("P_" + i) : playerWithoutWallet("P_nowallet_" + i));
        }
        java.util.List<Wallets.Change> changes = new java.util.ArrayList<>();
        for (UUID u : users) {
            changes.add(new Wallets.Change(u, 100, "match:reward", "m1"));
        }
        wallets.changeAll(changes).get();
        for (UUID u : users) {
            assertEquals(100L, wallets.balance(u).get());
        }
        // Repeat identical reward -> no-op because of unique (uuid, reason, ref)
        wallets.changeAll(changes).get();
        for (UUID u : users) {
            assertEquals(100L, wallets.balance(u).get());
        }
    }

    @Test
    void duplicateCountersInBatchMergeCorrectly() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        StatsRepository stats = new StatsRepository(db);
        UUID u = player("MultiCounter");
        stats.apply(u, List.of(
            new StatsRepository.Counter("pvp_dup", "kills", StatsRepository.Op.ADD, 1),
            new StatsRepository.Counter("pvp_dup", "kills", StatsRepository.Op.ADD, 2),
            new StatsRepository.Counter("pvp_dup", "best_streak", StatsRepository.Op.MAX, 3),
            new StatsRepository.Counter("pvp_dup", "best_streak", StatsRepository.Op.MAX, 5)
        )).get();
        assertEquals(3L, stats.counters(u, "pvp_dup").get().get("kills"));
        assertEquals(5L, stats.counters(u, "pvp_dup").get().get("best_streak"));
    }

    @Test
    void duplicateDeltasInFlushMergeCorrectly() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        QuestRepository quests = new QuestRepository(db);
        Wallets wallets = new Wallets(db);
        UUID u = player("MultiDelta");
        var completed = quests.flush(List.of(
            new QuestRepository.Delta(u, "daily_kills", "2026-10-25", 2, 5, 200),
            new QuestRepository.Delta(u, "daily_kills", "2026-10-25", 3, 5, 200)
        )).get();
        assertEquals(List.of(new QuestRepository.Completed(u, "daily_kills")), completed);
        assertEquals(200L, wallets.balance(u).get());
    }

    @Test
    void ratingPlaceAndTopRatingsWork() throws Exception {
        assumeFalse(URL.isBlank(), "no test database");
        StatsRepository stats = new StatsRepository(db);
        UUID u = player("RankedPlayer");
        assertEquals(0, stats.ratingPlace(u, "pvp:sword").get());
        assertTrue(stats.standing(u, null, "pvp:sword", null).get().isEmpty());
        assertTrue(stats.standing(null, "RankedPlayer", "pvp:sword", null).get().isEmpty());
        assertTrue(stats.topRatings("pvp:sword", 10).get().isEmpty());

        // Insert rating with games >= 10
        db.blocking(c -> {
            try (java.sql.PreparedStatement ps = c.prepareStatement(
                    "INSERT INTO rating (uuid, mode, elo, peak, games, wins) VALUES (?, 'pvp:sword', 1500, 1500, 12, 10)")) {
                ps.setObject(1, u);
                ps.executeUpdate();
            }
            return null;
        });

        var top = stats.topRatings("pvp:sword", 10).get();
        assertEquals(1, top.size());
        assertEquals("RankedPlayer", top.getFirst().name());
        assertEquals(1500L, top.getFirst().value());

        var standing = stats.standing(u, null, "pvp:sword", null).get();
        assertTrue(standing.isPresent());
        assertEquals(1, standing.get().place());
        assertEquals("RankedPlayer", standing.get().name());
        assertEquals(1500L, standing.get().value());

        var standingByName = stats.standing(null, "rankedplayer", "pvp:sword", null).get();
        assertTrue(standingByName.isPresent());
        assertEquals(1, standingByName.get().place());
    }
}
