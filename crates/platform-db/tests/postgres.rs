//! Executes every SQL statement of the crate against a real PostgreSQL and reads the rows back.
//! Runs when `METEUS_TEST_DB=host:port:user:dbname` (and `METEUS_TEST_DB_PASSWORD`) is set; each
//! test uses its own schema and drops it afterwards.

use platform_db::economy::{self, CoinChange, CounterOp, MatchParticipant, MatchRecord};
use platform_db::profiles::{self, Login, LoginData, PlayerSettings};
use platform_db::progress::{self, QuestRow};
use platform_db::ranks::{Rank, RankGrant};
use platform_db::{
    Db, DbConfig, DbHandle, Durability, MIGRATIONS, RUNTIME_SQL, Value, Write, Writer, migrate, social,
    start_writer,
};
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

struct Scratch {
    cfg: DbConfig,
    db: Db,
    writer: Writer,
    spool: PathBuf,
}

fn config(name: &str) -> Option<DbConfig> {
    let spec = std::env::var("METEUS_TEST_DB").ok()?;
    let parts: Vec<&str> = spec.split(':').collect();
    Some(DbConfig {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
        dbname: parts[3].into(),
        schema: format!("meteus_{name}_{}", std::process::id()),
    })
}

impl Scratch {
    async fn new(name: &str) -> Option<Scratch> {
        let cfg = config(name)?;
        let mut db = Db::connect(&cfg).await.unwrap();
        db.client()
            .batch_execute(&format!(
                "DROP SCHEMA \"{0}\" CASCADE; CREATE SCHEMA \"{0}\"",
                cfg.schema
            ))
            .await
            .unwrap();
        migrate(&mut db, MIGRATIONS).await.unwrap();
        let spool = std::env::temp_dir().join(format!("{}.jsonl", cfg.schema));
        for suffix in ["", ".rejected", ".corrupt"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", spool.display()));
        }
        let writer = start_writer(cfg.clone(), spool.clone());
        Some(Scratch {
            cfg,
            db,
            writer,
            spool,
        })
    }

    async fn flush(&self) {
        assert_eq!(self.writer.flush().await.unwrap(), Durability::Database);
    }

    /// Flushes and requires that no statement was refused.
    async fn settle(&self) {
        self.flush().await;
        let rejected = std::fs::read_to_string(self.side("rejected")).unwrap_or_default();
        assert_eq!(rejected, "", "refused writes");
    }

    fn side(&self, suffix: &str) -> PathBuf {
        PathBuf::from(format!("{}.{suffix}", self.spool.display()))
    }

    async fn one<T: for<'a> tokio_postgres::types::FromSql<'a>>(&self, sql: &str) -> T {
        self.db
            .client()
            .query_one(sql, &[])
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
            .get(0)
    }

    async fn player(&self, uuid: Uuid, name: &str) -> LoginData {
        self.login(uuid, name, "10.0.0.1", &[]).await
    }

    async fn login(&self, uuid: Uuid, name: &str, ip: &str, periods: &[String]) -> LoginData {
        profiles::load_login(
            &self.db,
            &Login {
                uuid,
                name,
                skin_value: None,
                skin_signature: None,
                ip: ip.parse::<IpAddr>().unwrap(),
                quest_periods: periods,
            },
        )
        .await
        .unwrap()
    }

    async fn drop(self) {
        self.db
            .client()
            .batch_execute(&format!("DROP SCHEMA \"{}\" CASCADE", self.cfg.schema))
            .await
            .unwrap();
        for suffix in ["", ".rejected", ".corrupt"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.spool.display()));
        }
    }
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn coins(uuid: Uuid, delta: i64, reference: &str) -> CoinChange {
    CoinChange {
        uuid,
        delta,
        reason: "match".into(),
        reference: reference.into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn migrations_apply_once_even_when_two_processes_start_together() {
    let Some(cfg) = config("migrate") else { return };
    let start = async || {
        let mut db = Db::connect(&cfg).await.unwrap();
        (migrate(&mut db, MIGRATIONS).await.unwrap(), db)
    };
    let ((mut a, db), (b, _), (c, _)) = tokio::join!(start(), start(), start());
    a.extend(b);
    a.extend(c);
    a.sort_unstable();
    let versions: Vec<i32> = MIGRATIONS.iter().map(|m| m.version).collect();
    assert_eq!(a, versions, "each migration ran in exactly one of them");
    db.check(RUNTIME_SQL).await.unwrap();
    db.client()
        .batch_execute(&format!("DROP SCHEMA \"{}\" CASCADE", cfg.schema))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_creates_then_reloads_the_whole_profile() {
    let Some(s) = Scratch::new("login").await else {
        return;
    };
    let (u, staff, other) = (id(1), id(2), id(3));
    s.player(staff, "Staff").await;
    s.player(other, "Other").await;

    let first = profiles::load_login(
        &s.db,
        &Login {
            uuid: u,
            name: "Alice",
            skin_value: Some("skin"),
            skin_signature: Some("sig"),
            ip: "::ffff:203.0.113.7".parse().unwrap(),
            quest_periods: &[],
        },
    )
    .await
    .unwrap()
    .profile;
    assert!(first.is_first_join);
    assert_eq!(
        (first.coins, first.settings.clone()),
        (0, PlayerSettings::default())
    );
    assert!((now_ms() - first.first_seen_ms.unwrap()).abs() < 60_000);
    let ip: String = s
        .one("SELECT host(last_ip) FROM players WHERE name = 'Alice'")
        .await;
    assert_eq!(ip, "203.0.113.7");

    let mut settings = PlayerSettings {
        hide_players: true,
        sound_effects: false,
        ..PlayerSettings::default()
    };
    settings
        .extra
        .insert("future_key".into(), serde_json::json!([1, 2]));
    let w = &s.writer;
    profiles::write_settings(w, u, &settings);
    profiles::write_settings_merge(w, u, serde_json::json!({"scoreboard": false}));
    settings.scoreboard = false;
    profiles::write_nick(w, u, Some("별명"));
    profiles::write_rules_agreed(w, u);
    let expires = now_ms() + 3_600_000;
    let grant = RankGrant {
        rank: Rank::Youtuber,
        source: "staff".into(),
        granted_by: Some(staff),
        expires_at_ms: Some(expires),
    };
    profiles::write_rank_grant(w, u, &grant);
    let admin = RankGrant {
        rank: Rank::Admin,
        source: "console".into(),
        granted_by: None,
        expires_at_ms: None,
    };
    profiles::write_rank_grant(w, u, &admin);
    profiles::write_cosmetic_owned(w, u, "trail_hearts", "purchase");
    profiles::write_cosmetic_owned(w, u, "trail_hearts", "grant");
    profiles::write_cosmetic_equipped(w, u, "trail", "trail_flame");
    profiles::write_cosmetic_equipped(w, u, "trail", "trail_hearts");
    profiles::write_cosmetic_equipped(w, u, "kill_sound", "x");
    profiles::write_cosmetic_unequipped(w, u, "kill_sound");
    social::write_block(w, u, other);
    s.settle().await;

    // A login without a skin keeps the stored one; the new name replaces the old one.
    let data = s.player(u, "Alice2").await;
    let p = data.profile;
    assert!(!p.is_first_join);
    assert_eq!(p.name, "Alice2");
    assert_eq!(p.nick.as_deref(), Some("별명"));
    assert_eq!(
        (p.skin_value.as_deref(), p.skin_signature.as_deref()),
        (Some("skin"), Some("sig"))
    );
    assert_eq!(p.settings, settings);
    let agreed = p.rules_agreed_at_ms.expect("agreed");
    assert_eq!(p.ranks.len(), 2);
    assert!(
        p.ranks.contains(&grant) && p.ranks.contains(&admin),
        "{:?}",
        p.ranks
    );
    assert_eq!(p.active_rank(now_ms()), Rank::Admin);
    assert_eq!(p.owned_cosmetics.iter().collect::<Vec<_>>(), vec!["trail_hearts"]);
    assert_eq!(p.equipped_cosmetics.len(), 1);
    assert_eq!(p.equipped_cosmetics["trail"], "trail_hearts");
    assert!(p.blocked.contains(&other));
    assert_eq!(data.blocked_names, vec![(other, "Other".to_owned())]);
    let source: String = s.one("SELECT source FROM cosmetic_owned").await;
    assert_eq!(source, "purchase", "the first acquisition stays");

    // Removals, a renewed rank, and the first rules agreement staying.
    profiles::write_rank_revoke(w, u, Rank::Admin);
    let renewed = RankGrant {
        expires_at_ms: None,
        source: "grant".into(),
        ..grant
    };
    profiles::write_rank_grant(w, u, &renewed);
    profiles::write_nick(w, u, None);
    profiles::write_unblock(w, u, other);
    tokio::time::sleep(Duration::from_millis(5)).await;
    profiles::write_rules_agreed(w, u);
    s.settle().await;
    // Staff lookup by name (any case) without a login.
    let p = profiles::load_profile_by_name(&s.db, "ALICE2")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((p.uuid, p.is_first_join), (u, false));
    assert_eq!(p.ranks, vec![renewed]);
    assert!(p.nick.is_none() && p.blocked.is_empty());
    assert_eq!(p.rules_agreed_at_ms, Some(agreed));
    assert!(
        profiles::load_profile_by_name(&s.db, "Alice")
            .await
            .unwrap()
            .is_none()
    );

    // The row other tables need, for a login that could not be recorded.
    profiles::write_player(w, id(9), "Late");
    profiles::write_player(w, id(9), "Later");
    s.settle().await;
    let late = profiles::load_profile_by_name(&s.db, "later")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(late.uuid, id(9));
    s.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn punishments_expire_revoke_and_cover_addresses() {
    let Some(s) = Scratch::new("punish").await else {
        return;
    };
    let (u, staff) = (id(1), id(2));
    let now = now_ms();
    let w = &s.writer;
    s.player(u, "Bad").await;
    profiles::write_punishment(w, u, "ban", "old", Some(staff), now - 10_000, Some(now - 1_000));
    profiles::write_punishment(w, u, "kick", "kick", None, now, None);
    profiles::write_punishment(w, u, "warn", "warn", None, now, None);
    s.settle().await;
    let p = s.player(u, "Bad").await.profile;
    assert!(p.active_ban.is_none(), "an expired ban does not count");
    assert!(p.active_mute.is_none());

    // The longest one applies, whichever was issued last.
    profiles::write_punishment(w, u, "ban", "forever", Some(staff), now - 5_000, None);
    profiles::write_punishment(w, u, "ban", "short", None, now, Some(now + 60_000));
    profiles::write_punishment(w, u, "mute", "loud", None, now, Some(now + 60_000));
    s.settle().await;
    let p = s.player(u, "Bad").await.profile;
    let ban = p.active_ban.unwrap();
    assert_eq!((ban.reason.as_str(), ban.expires_at_ms), ("forever", None));
    assert_eq!((ban.issued_by, ban.issued_at_ms), (Some(staff), now - 5_000));
    let mute = p.active_mute.unwrap();
    assert_eq!(
        (mute.kind.as_str(), mute.expires_at_ms),
        ("mute", Some(now + 60_000))
    );

    profiles::write_punishment_revoke(w, u, "ban", Some(staff), "이의 제기");
    s.settle().await;
    let p = s.player(u, "Bad").await.profile;
    assert!(p.active_ban.is_none() && p.active_mute.is_some());
    let revoked: i64 = s
        .one("SELECT count(*) FROM punishment WHERE revoke_reason = '이의 제기' AND revoked_at IS NOT NULL")
        .await;
    assert_eq!(revoked, 2, "the expired ban keeps its history");

    // An address ban stops another account from the same address, and no mute applies by address.
    s.db.client()
        .batch_execute(
            "INSERT INTO punishment (ip, kind, reason) VALUES \
             ('198.51.100.4', 'ban', 'address'), ('198.51.100.4', 'mute', 'address')",
        )
        .await
        .unwrap();
    let p = s.login(id(3), "Alt", "198.51.100.4", &[]).await.profile;
    assert_eq!(p.active_ban.unwrap().reason, "address");
    assert!(p.active_mute.is_none());
    let p = s.login(id(3), "Alt", "198.51.100.5", &[]).await.profile;
    assert!(p.active_ban.is_none());
    s.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn coins_and_purchases_are_atomic_and_idempotent() {
    let Some(s) = Scratch::new("coins").await else {
        return;
    };
    let u = id(1);
    s.player(u, "Rich").await;
    let w = &s.writer;
    economy::write_coin_change(w, &coins(u, 150, "m1"));
    economy::write_coin_change(w, &coins(u, 150, "m1"));
    economy::write_coin_change(w, &coins(u, -500, "m2"));
    economy::write_coin_change(w, &coins(u, -10, "m3"));
    s.settle().await;
    let coins_sql = "SELECT coins FROM wallet";
    assert_eq!(s.one::<i64>(coins_sql).await, 140);
    assert_eq!(s.one::<i64>("SELECT count(*) FROM coin_ledger").await, 2);
    assert_eq!(
        s.one::<i64>("SELECT balance FROM coin_ledger WHERE ref = 'm3'")
            .await,
        140
    );

    // Bought once, charged once, equipped; the second purchase of the same item is free.
    economy::write_cosmetic_purchase(w, u, "trail", "trail_a", 100);
    economy::write_cosmetic_purchase(w, u, "trail", "trail_a", 100);
    s.settle().await;
    let p = s.player(u, "Rich").await.profile;
    assert_eq!(p.coins, 40);
    assert!(p.owned_cosmetics.contains("trail_a"));
    assert_eq!(p.equipped_cosmetics["trail"], "trail_a");

    // Not affordable: no ledger row, no ownership, the equipped slot stays.
    economy::write_cosmetic_purchase(w, u, "trail", "trail_b", 41);
    s.settle().await;
    let p = s.player(u, "Rich").await.profile;
    assert_eq!(p.coins, 40);
    assert!(!p.owned_cosmetics.contains("trail_b"));
    assert_eq!(p.equipped_cosmetics["trail"], "trail_a");
    assert_eq!(
        s.one::<i64>("SELECT count(*) FROM coin_ledger WHERE reason = 'cosmetic'")
            .await,
        1
    );

    // Granted by staff before: buying it again charges nothing.
    profiles::write_cosmetic_owned(w, u, "hat", "grant");
    economy::write_cosmetic_purchase(w, u, "hat", "hat", 40);
    // Free, and paid before but without its ownership row (lost by the non-atomic writer).
    economy::write_cosmetic_purchase(w, u, "aura", "aura_free", 0);
    let mut paid = coins(u, -30, "wings");
    paid.reason = "cosmetic".into();
    economy::write_coin_change(w, &paid);
    economy::write_cosmetic_purchase(w, u, "wings", "wings", 30);
    s.settle().await;
    let p = s.player(u, "Rich").await.profile;
    assert_eq!(p.coins, 10);
    for item in ["hat", "aura_free", "wings"] {
        assert!(p.owned_cosmetics.contains(item), "{item}");
    }
    assert_eq!(p.equipped_cosmetics["wings"], "wings");
    s.drop().await;
}

/// A change committed by somebody else while ours waits for the wallet row is not overwritten.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_concurrent_wallet_change_is_kept() {
    let Some(s) = Scratch::new("wallet").await else {
        return;
    };
    let u = id(1);
    s.player(u, "Shop").await;
    let shop = Db::connect(&s.cfg).await.unwrap();
    for buy in [false, true] {
        s.db.client()
            .batch_execute("UPDATE wallet SET coins = 100")
            .await
            .unwrap();
        shop.client()
            .batch_execute("BEGIN; UPDATE wallet SET coins = coins + 1000")
            .await
            .unwrap();
        if buy {
            economy::write_cosmetic_purchase(&s.writer, u, "trail", "t", 7);
        } else {
            economy::write_coin_change(&s.writer, &coins(u, 7, "m"));
        }
        let flush = tokio::spawn({
            let w = s.writer.clone();
            async move { w.flush().await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!flush.is_finished(), "the change waits for the row lock");
        shop.client().batch_execute("COMMIT").await.unwrap();
        flush.await.unwrap().unwrap();
        s.settle().await;
        let expect = if buy { 1093 } else { 1107 };
        assert_eq!(s.one::<i64>("SELECT coins FROM wallet").await, expect);
    }
    s.drop().await;
}

fn match_record(n: u128, players: &[(Uuid, i32, bool)]) -> MatchRecord {
    MatchRecord {
        match_id: id(1000 + n),
        mode: "bedwars:solo".into(),
        map: Some("Airshow".into()),
        server: "bw-1".into(),
        started_at_ms: 1_700_000_000_123,
        ended_at_ms: 1_700_000_600_456,
        data: serde_json::json!({"n": 1}),
        participants: players
            .iter()
            .enumerate()
            .map(|(i, &(uuid, elo, won))| MatchParticipant {
                uuid,
                team: (i == 0).then(|| "red".to_owned()),
                placement: i as i32 + 1,
                elo_before: Some(1000),
                elo_after: Some(elo),
                won,
                coins: 0,
                counters: vec![
                    ("bedwars".into(), "games_played".into(), CounterOp::Add, 1),
                    ("bedwars".into(), "kills".into(), CounterOp::Add, 3),
                    ("bedwars".into(), "best".into(), CounterOp::Max, i64::from(elo)),
                    ("bedwars".into(), "fastest".into(), CounterOp::Min, i64::from(elo)),
                    ("bedwars".into(), "last".into(), CounterOp::Set, i64::from(elo)),
                ],
            })
            .collect(),
    }
}

/// D116 ⑤: ratings and placement games are stored, and recording the same match again (a second
/// call, not only a replay) changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn matches_store_ratings_and_never_count_twice() {
    let Some(s) = Scratch::new("matches").await else {
        return;
    };
    let (a, b) = (id(1), id(2));
    s.player(a, "A").await;
    s.player(b, "B").await;
    economy::write_match(&s.writer, &match_record(1, &[(a, 1016, true), (b, 984, false)]));
    economy::write_match(&s.writer, &match_record(1, &[(a, 1016, true), (b, 984, false)]));
    s.settle().await;
    economy::write_match(&s.writer, &match_record(1, &[(a, 9999, true)]));
    economy::write_match(&s.writer, &match_record(2, &[(b, 1001, true), (a, 990, false)]));
    s.settle().await;

    let row =
        s.db.client()
            .query_one(
                "SELECT mode, map, server, (extract(epoch FROM started_at) * 1000)::bigint, \
                 (extract(epoch FROM ended_at) * 1000)::bigint, data FROM match_record WHERE match_id = $1",
                &[&id(1001)],
            )
            .await
            .unwrap();
    assert_eq!(row.get::<_, &str>(0), "bedwars:solo");
    assert_eq!(row.get::<_, Option<&str>>(1), Some("Airshow"));
    assert_eq!(row.get::<_, &str>(2), "bw-1");
    assert_eq!(
        (row.get::<_, i64>(3), row.get::<_, i64>(4)),
        (1_700_000_000_123, 1_700_000_600_456)
    );
    assert_eq!(row.get::<_, serde_json::Value>(5), serde_json::json!({"n": 1}));
    let players: String = s
        .one(
            "SELECT string_agg(concat_ws(',', team, placement, elo_before, elo_after), ';' ORDER BY placement) \
             FROM match_player WHERE match_id = '00000000-0000-0000-0000-0000000003e9'",
        )
        .await;
    assert_eq!(players, "red,1,1000,1016;2,1000,984");
    let ratings: String = s
        .one(
            "SELECT string_agg(concat_ws(',', elo, peak, games, wins), ';' ORDER BY uuid) FROM rating \
             WHERE mode = 'bedwars:solo'",
        )
        .await;
    assert_eq!(ratings, "990,1016,2,1;1001,1001,2,1");

    let boards = progress::load_boards(&s.db).await.unwrap();
    let counter = |u: Uuid, stat: &str| {
        boards
            .counters
            .iter()
            .find(|c| c.0 == u && c.1 == "bedwars" && c.2 == stat)
            .map(|c| c.3)
    };
    assert_eq!(counter(a, "games_played"), Some(2));
    assert_eq!(counter(a, "kills"), Some(6));
    assert_eq!(counter(a, "best"), Some(1016));
    assert_eq!(counter(a, "fastest"), Some(990));
    assert_eq!(counter(a, "last"), Some(990));
    let mut rows = boards.ratings.clone();
    rows.sort();
    assert_eq!(
        rows,
        vec![
            (a, "bedwars:solo".to_owned(), 990, 2),
            (b, "bedwars:solo".to_owned(), 1001, 2)
        ]
    );
    s.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quests_parkour_counters_and_experience_round_trip() {
    let Some(s) = Scratch::new("progress").await else {
        return;
    };
    let u = id(1);
    s.player(u, "Q").await;
    let w = &s.writer;
    let (day, week) = ("2026-10-16".to_owned(), "W:2026-10-16".to_owned());
    progress::write_quest_progress(w, u, "q1", &day, 2, 3);
    progress::write_quest_completed(w, u, "q1", &day, 3);
    progress::write_quest_progress(w, u, "q2", &week, 9, 5);
    progress::write_quest_completed(w, u, "q2", &week, 5);
    progress::write_quest_progress(w, u, "q1", "2026-10-15", 1, 3);
    for _ in 0..3 {
        progress::write_quest_challenge(w, u, &day, 2);
    }
    progress::write_quest_challenge(w, id(1), "2026-10-14", 0);
    progress::write_parkour_best(w, u, "hub", 9_000);
    progress::write_parkour_best(w, u, "hub", 9_500);
    progress::write_parkour_best(w, u, "hub", 8_000);
    progress::write_stat_counter(w, u, "parkour", "endless", CounterOp::Max, 12);
    progress::write_stat_counter(w, u, "parkour", "endless", CounterOp::Max, 7);
    progress::write_stat_counter(w, u, "parkour", "endless_games", CounterOp::Add, 1);
    progress::write_stat_counter(w, u, "parkour", "endless_games", CounterOp::Add, 1);
    progress::write_bw_level_xp(w, u, 250);
    progress::write_bw_level_xp(w, u, 5_000);
    s.settle().await;

    let periods = [day.clone(), week.clone()];
    let mut rows = s.login(u, "Q", "10.0.0.1", &periods).await.quests;
    rows.sort_by(|a, b| a.quest.cmp(&b.quest));
    let row = |quest: &str, period: &str, progress: i32, completed: bool| QuestRow {
        quest: quest.into(),
        period: period.into(),
        progress,
        completed,
    };
    assert_eq!(
        rows,
        vec![
            row("challenges", &day, 2, false),
            row("q1", &day, 2, false),
            row("q2", &week, 5, true),
        ]
    );
    progress::write_quest_progress(w, u, "q1", &day, 5, 3);
    progress::write_quest_completed(w, u, "q1", &day, 3);
    // Experience near the column limit saturates instead of failing the row.
    progress::write_bw_level_xp(w, u, i64::MAX);
    s.settle().await;
    let rows = progress::load_quests(&s.db, u, &periods).await.unwrap();
    assert!(rows.contains(&row("q1", &day, 3, true)));

    let boards = progress::load_boards(&s.db).await.unwrap();
    assert_eq!(boards.names, vec![(u, "Q".to_owned())]);
    assert_eq!(boards.parkour, vec![(u, "hub".to_owned(), 8_000)]);
    assert_eq!(boards.bedwars_xp, vec![(u, i32::MAX)]);
    let mut counters = boards.counters;
    counters.sort();
    assert_eq!(
        counters,
        vec![
            (u, "parkour".to_owned(), "endless".to_owned(), 12),
            (u, "parkour".to_owned(), "endless_games".to_owned(), 2),
        ]
    );
    s.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn friends_requests_blocks_and_reports_round_trip() {
    let Some(s) = Scratch::new("social").await else {
        return;
    };
    // Uuids on both sides of the sign bit: the pair order must be the database's.
    let (a, b, c) = (id(1), id(u128::MAX - 1), id(3));
    for (u, name) in [(a, "A"), (b, "B"), (c, "C")] {
        s.player(u, name).await;
    }
    let w = &s.writer;
    social::write_friend_request(w, a, b);
    social::write_friend_request(w, a, b);
    social::write_friend_request(w, c, a);
    s.settle().await;
    let r = social::load_relations(&s.db, a).await.unwrap();
    assert!(r.friends.is_empty());
    assert_eq!((r.outgoing.len(), r.outgoing[0].uuid), (1, b));
    assert_eq!((r.incoming.len(), r.incoming[0].name.as_str()), (1, "C"));
    assert!((now_ms() - r.incoming[0].created_ms).abs() < 60_000);

    social::write_friendship(w, b, a);
    social::write_friend_request_removed(w, c, a);
    s.settle().await;
    for (me, friend) in [(a, (b, "B")), (b, (a, "A"))] {
        let r = social::load_relations(&s.db, me).await.unwrap();
        assert_eq!(r.friends, vec![(friend.0, friend.1.to_owned())]);
        assert!(r.incoming.is_empty() && r.outgoing.is_empty());
    }
    social::write_friend_request(w, c, a);
    social::write_friendship(w, a, c);
    social::write_friend_removed(w, c, a);
    social::write_friend_request(w, b, c);
    social::write_block(w, a, b);
    social::write_block(w, c, b);
    s.settle().await;
    let r = s.player(a, "A").await;
    assert_eq!(r.relations, social::Relations::default());
    assert_eq!(r.blocked_names, vec![(b, "B".to_owned())]);
    assert!(
        social::load_relations(&s.db, b)
            .await
            .unwrap()
            .outgoing
            .is_empty()
    );

    social::write_report(w, a, b, "욕설", "lobby-1");
    social::write_report(w, c, b, "비행", "pvp_ffa");
    s.settle().await;
    let open = social::open_reports(&s.db, 10).await.unwrap();
    assert_eq!(open.len(), 2);
    let first = open.iter().find(|r| r.reason == "욕설").unwrap();
    assert_eq!(
        (
            first.reporter_name.as_str(),
            first.target_name.as_str(),
            first.server.as_str()
        ),
        ("A", "B", "lobby-1")
    );
    assert!(social::handle_report(&s.db, first.id, true, c).await.unwrap());
    assert!(!social::handle_report(&s.db, first.id, false, c).await.unwrap());
    let status: String = s.one("SELECT status FROM report WHERE reason = '욕설'").await;
    assert_eq!(status, "accepted");
    assert_eq!(social::open_reports(&s.db, 10).await.unwrap().len(), 1);
    s.drop().await;
}

/// A row that can never be stored is set aside; its batch, its match and everything after it is
/// stored.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn poisoned_rows_are_set_aside_alone() {
    let Some(s) = Scratch::new("poison").await else {
        return;
    };
    let (a, ghost) = (id(1), id(404));
    s.player(a, "A").await;
    let w = &s.writer;
    economy::write_coin_change(w, &coins(a, 5, "m1"));
    economy::write_coin_change(w, &coins(ghost, 5, "m1"));
    w.write("SELECT $1::int", vec![Value::Text("wrong type".into())]);
    w.write("NOT SQL", vec![]);
    profiles::write_nick(w, a, Some("nul\0byte"));
    w.write_atomic(vec![
        Write::new(
            "UPDATE players SET nick = 'half' WHERE uuid = $1",
            vec![Value::Uuid(a)],
        ),
        Write::new("SELECT 1 / 0", vec![]),
    ]);
    economy::write_match(w, &match_record(1, &[(ghost, 1016, true), (a, 984, false)]));
    economy::write_coin_change(w, &coins(a, 5, "m2"));
    s.flush().await;
    assert_eq!(s.one::<i64>("SELECT coins FROM wallet").await, 10);
    assert_eq!(s.one::<Option<String>>("SELECT nick FROM players").await, None);
    assert_eq!(s.one::<i32>("SELECT elo FROM rating").await, 984);
    assert_eq!(s.one::<i64>("SELECT count(*) FROM match_player").await, 1);
    assert_eq!(s.one::<i64>("SELECT count(*) FROM stat_counter").await, 5);
    let rejected = std::fs::read_to_string(s.side("rejected")).unwrap();
    for part in ["wrong type", "NOT SQL", "nul", "1 / 0"] {
        assert!(rejected.contains(part), "{part}: {rejected}");
    }
    assert!(rejected.lines().all(|l| l.contains("\"error\":")));
    assert!(!s.spool.exists(), "nothing waits for a retry");
    s.drop().await;
}

/// The database committed a batch but this process never learned it (or died before removing the
/// spool): the replay must not apply it again, and must apply what is new.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replaying_a_partially_applied_spool_applies_each_write_once() {
    let Some(s) = Scratch::new("replay").await else {
        return;
    };
    let a = id(1);
    s.player(a, "A").await;
    // Spool a batch with an unreachable server.
    let down = DbConfig {
        port: 1,
        ..s.cfg.clone()
    };
    let offline = start_writer(down, s.spool.clone());
    let add = |w: &Writer, n: i64| {
        progress::write_stat_counter(w, a, "bedwars", "kills", CounterOp::Add, n);
        progress::write_bw_level_xp(w, a, n);
        profiles::write_punishment(w, a, "warn", "w", None, 1, None);
    };
    add(&offline, 1);
    assert_eq!(offline.flush().await.unwrap(), Durability::Spooled);
    let first = std::fs::read(&s.spool).unwrap();
    s.settle().await;
    assert!(!s.spool.exists());
    assert_eq!(s.one::<i64>("SELECT value FROM stat_counter").await, 1);

    // The same lines come back, twice, with a torn line and newer writes behind them.
    let mut again = first.clone();
    again.extend_from_slice(&first);
    again.extend_from_slice(b"{\"id\":\"\xff");
    std::fs::write(&s.spool, again).unwrap();
    add(&offline, 10);
    assert_eq!(offline.close().await.unwrap(), Durability::Spooled);
    // A live write queued now runs after the spooled ones.
    progress::write_stat_counter(&s.writer, a, "bedwars", "kills", CounterOp::Set, 500);
    s.settle().await;
    assert_eq!(s.one::<i64>("SELECT value FROM stat_counter").await, 500);
    assert_eq!(s.one::<i32>("SELECT xp FROM bw_level").await, 11);
    assert_eq!(s.one::<i64>("SELECT count(*) FROM punishment").await, 2);
    assert!(!s.spool.exists());
    assert!(s.side("corrupt").exists(), "the torn line is kept for inspection");
    s.drop().await;
}

/// The server drops every connection (a PostgreSQL restart): writes and logins reconnect.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn writer_and_logins_survive_a_dropped_connection() {
    let Some(s) = Scratch::new("reconnect").await else {
        return;
    };
    let a = id(1);
    let reader = Db::connect(&s.cfg).await.unwrap();
    let handle = DbHandle::new(reader, s.writer.clone());
    let login = Login {
        uuid: a,
        name: "A",
        skin_value: None,
        skin_signature: None,
        ip: "10.0.0.1".parse().unwrap(),
        quest_periods: &[],
    };
    handle.load_login(&login).await.unwrap();
    for round in 1..=3 {
        economy::write_coin_change(&s.writer, &coins(a, 10, &format!("m{round}")));
        // Read-your-writes: the change is in the queue when the player logs in again.
        let data = handle.load_login(&login).await.unwrap();
        assert!(data.settled);
        assert_eq!(data.profile.coins, 10 * round);
        // Each connection ends itself, so other tests on the same server are not disturbed.
        handle
            .read(|db| async move {
                db.client()
                    .execute("SELECT pg_terminate_backend(pg_backend_pid())", &[])
                    .await?;
                Ok(())
            })
            .await
            .unwrap_err();
        s.writer
            .write("SELECT pg_terminate_backend(pg_backend_pid())", vec![]);
        tokio::time::sleep(Duration::from_millis(200)).await;
        // The self-terminating statement itself must not be replayed.
        let _ = std::fs::remove_file(&s.spool);
    }
    economy::write_coin_change(&s.writer, &coins(a, 1, "last"));
    assert_eq!(handle.close().await.unwrap(), Durability::Database);
    assert_eq!(s.one::<i64>("SELECT coins FROM wallet").await, 31);
    s.drop().await;
}

/// Everything queued before `close` is in the database when it returns.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn close_stores_the_whole_queue() {
    let Some(s) = Scratch::new("close").await else {
        return;
    };
    let a = id(1);
    s.player(a, "A").await;
    for _ in 0..2_000 {
        progress::write_stat_counter(&s.writer, a, "m", "s", CounterOp::Add, 1);
    }
    assert_eq!(s.writer.close().await.unwrap(), Durability::Database);
    assert_eq!(s.one::<i64>("SELECT value FROM stat_counter").await, 2_000);
    s.drop().await;
}
