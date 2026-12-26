//! The hub against a real PostgreSQL (`METEUS_TEST_DB`, see `platform-db/tests/postgres.rs`):
//! what one process stores is what the next one shows.

use crate::runtime::{SharedHub, now_ms};
use crate::social::{ModerationCommand, moderate};
use crate::{CosmeticClickOutcome, HubService};
use parking_lot::Mutex;
use platform_db::economy::{CoinChange, CounterOp, LedgerOutcome, MatchParticipant, MatchRecord};
use platform_db::profiles::Login;
use platform_db::ranks::{Rank, RankGrant};
use platform_db::{Db, DbConfig, DbHandle, Durability, MIGRATIONS, migrate, start_writer};
use platform_ui::lang::Messages;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

struct Net {
    cfg: DbConfig,
    spool: PathBuf,
}

impl Net {
    async fn new(name: &str) -> Option<Net> {
        let spec = std::env::var("METEUS_TEST_DB").ok()?;
        let parts: Vec<&str> = spec.split(':').collect();
        let cfg = DbConfig {
            host: parts[0].into(),
            port: parts[1].parse().unwrap(),
            user: parts[2].into(),
            password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
            dbname: parts[3].into(),
            schema: format!("meteus_hub_{name}_{}", std::process::id()),
        };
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
        let _ = std::fs::remove_file(&spool);
        Some(Net { cfg, spool })
    }

    /// A server process: a hub on its own connections, boards loaded.
    async fn boot(&self) -> (Arc<SharedHub>, Arc<DbHandle>) {
        let writer = start_writer(self.cfg.clone(), self.spool.clone());
        let db = Arc::new(DbHandle::new(Db::connect(&self.cfg).await.unwrap(), writer));
        let mut hub = hub();
        hub.set_db(db.clone());
        hub.restore_boards(db.load_boards().await.unwrap());
        (Arc::new(Mutex::new(hub)), db)
    }

    async fn sql(&self, sql: &str) -> i64 {
        let db = Db::connect(&self.cfg).await.unwrap();
        db.client().query_one(sql, &[]).await.unwrap().get(0)
    }

    async fn drop(self) {
        let rejected = PathBuf::from(format!("{}.rejected", self.spool.display()));
        let text = std::fs::read_to_string(&rejected).unwrap_or_default();
        let _ = std::fs::remove_file(rejected);
        assert_eq!(text, "", "refused writes");
        let db = Db::connect(&self.cfg).await.unwrap();
        db.client()
            .batch_execute(&format!("DROP SCHEMA \"{}\" CASCADE", self.cfg.schema))
            .await
            .unwrap();
    }
}

fn hub() -> HubService {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
    HubService::new(Arc::new(Messages::load_dir(&dir).expect("load lang")))
}

/// The login path of the server, up to the join.
async fn join(hub: &SharedHub, db: &DbHandle, uuid: Uuid, name: &str) {
    let periods = hub.lock().quest_periods(now_ms());
    let mark = hub.lock().login_mark(uuid);
    let data = db
        .load_login(&Login {
            uuid,
            name,
            skin_value: None,
            skin_signature: None,
            ip: "10.1.1.1".parse().unwrap(),
            quest_periods: &periods,
        })
        .await
        .unwrap();
    let mut hub = hub.lock();
    assert!(hub.cache_login(data, mark));
    hub.attach(uuid, name, "lobby-1");
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn ranked(n: u128, winner: Uuid, loser: Uuid) -> MatchRecord {
    let player = |uuid, placement, elo, won| MatchParticipant {
        uuid,
        team: None,
        placement,
        elo_before: Some(1500),
        elo_after: Some(elo),
        won,
        coins: 0,
        counters: vec![("pvp".into(), "kills".into(), CounterOp::Add, i64::from(won))],
    };
    MatchRecord {
        match_id: id(9_000 + n),
        mode: "SWORD".into(),
        map: None,
        server: "pvp_ffa".into(),
        started_at_ms: 1_000,
        ended_at_ms: 2_000,
        data: serde_json::json!({}),
        participants: vec![
            player(winner, 1, 1500 + n as i32, true),
            player(loser, 2, 1400, false),
        ],
    }
}

fn said(hub: &SharedHub, player: Uuid) -> String {
    let lines = hub.lock().mailbox.remove(&player).unwrap_or_default();
    lines.iter().map(|l| l.plain()).collect::<Vec<_>>().join("\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_loses_nothing() {
    let Some(net) = Net::new("restart").await else {
        return;
    };
    let (a, b, c) = (id(1), id(u128::MAX - 7), id(3));
    let (hub, db) = net.boot().await;
    for (u, name) in [(a, "Alice"), (b, "Bob"), (c, "Carol")] {
        join(&hub, &db, u, name).await;
    }
    {
        let mut h = hub.lock();
        // Friends: one accepted, one request open, one player blocked.
        h.social_action(a, "friend.add", Some(b)).unwrap();
        h.social_action(b, "friend.accept", None).unwrap();
        h.social_action(c, "friend.add", Some(b)).unwrap();
        h.social_action(a, "block", Some(c)).unwrap();
        h.profile_mut(a).unwrap().settings.sound_effects = false;
        assert!(h.persist_settings(a));
        assert!(h.record_rules_agreed(a, now_ms()));
        // The win pays 5000 coins once and completes both win quests.
        assert_eq!(h.quest_event(a, "bedwars:win", 1, "m1", now_ms()).len(), 2);
        h.bedwars_add_xp(a, 250);
        assert_eq!(h.profile(a).unwrap().coins, 5_000);
        let catalog = h.cosmetics.clone().unwrap();
        let levels = HashMap::new();
        assert!(matches!(
            h.click_cosmetic(a, &catalog, "trail_hearts", &levels, now_ms()),
            CosmeticClickOutcome::Bought { price: 100, .. }
        ));
        for n in 0..10 {
            assert!(h.record_match(&ranked(n, a, b)));
        }
        assert!(!h.record_match(&ranked(9, a, b)), "the same match counts once");
        h.parkour_submit(b, "hub", 9_000);
        h.endless_finish(b, "lobby", 14);
    }
    assert_eq!(db.close().await.unwrap(), Durability::Database);

    let (hub, db) = net.boot().await;
    {
        // Boards are complete before anybody joins, with names and the placement count.
        let h = hub.lock();
        let board = |game: &str, id: &str| {
            h.leaderboard_by_game(game)
                .into_iter()
                .find(|b| b.id == id)
                .unwrap()
        };
        let sword = board("pvp", "pvp:sword");
        let rows = h.leaderboard_rows(&sword, 10);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].player_name.as_str(), rows[0].value), ("Alice", 1509.0));
        assert_eq!(h.progress.rating(a, "pvp:sword"), (1509, 10));
        assert_eq!(h.leaderboard_find(&sword, "bob").unwrap().rank, 2);
        let hub_course = board("parkour", "parkour:hub");
        assert_eq!(h.leaderboard_rows(&hub_course, 10)[0].player_name, "Bob");
        assert_eq!((h.endless_best(b), h.endless_server_best()), (14, 14));
        assert_eq!(h.bedwars_bonus_xp(a), 250);
        assert_eq!(h.progress.counter(a, "pvp", "kills"), Some(10));
    }
    join(&hub, &db, a, "Alice").await;
    {
        let mut h = hub.lock();
        let p = h.profile(a).unwrap();
        assert_eq!(p.coins, 4_900);
        assert!(!p.settings.sound_effects && !p.is_first_join && p.rules_agreed_at_ms.is_some());
        assert!(p.owned_cosmetics.contains("trail_hearts"));
        assert_eq!(p.equipped_cosmetics["trail"], "trail_hearts");
        // Bob is offline but still a friend with a name; the block works at once.
        assert_eq!(h.friends.friend_ids(a), vec![b]);
        assert_eq!(h.name(b), "Bob");
        assert!(h.friends.blocked_either_way(c, a));
        // Rewards already taken are not given again.
        assert!(h.quest_event(a, "bedwars:win", 1, "m2", now_ms()).is_empty());
        assert_eq!(h.profile(a).unwrap().coins, 4_900);
        assert!(!h.record_rules_agreed(a, now_ms()));
    }
    join(&hub, &db, b, "Bob").await;
    {
        let mut h = hub.lock();
        assert_eq!(h.friends.pending_requests(b), vec![c]);
        h.social_action(b, "friend.deny", Some(c)).unwrap();
        h.social_action(b, "friend.remove", Some(a)).unwrap();
    }
    db.close().await.unwrap();
    let left = "SELECT (SELECT count(*) FROM friend) + (SELECT count(*) FROM friend_request)";
    assert_eq!(net.sql(left).await, 0);
    assert_eq!(
        net.sql("SELECT coins FROM wallet ORDER BY uuid LIMIT 1").await,
        4_900
    );
    net.drop().await;
}

/// The stored profile could not be read (outage at login): what the player does then must not
/// replace what is stored.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_login_without_its_profile_does_not_overwrite_it() {
    let Some(net) = Net::new("unloaded").await else {
        return;
    };
    let (a, fresh) = (id(1), id(2));
    let (hub, db) = net.boot().await;
    join(&hub, &db, a, "Alice").await;
    {
        let mut h = hub.lock();
        h.profile_mut(a).unwrap().settings.scoreboard = false;
        h.persist_settings(a);
    }
    db.close().await.unwrap();

    let (hub, db) = net.boot().await;
    {
        let mut h = hub.lock();
        for (u, name) in [(a, "Alice"), (fresh, "Fresh")] {
            h.attach(u, name, "lobby-1");
            assert!(h.profile(u).unwrap().settings.scoreboard, "defaults in memory");
            h.profile_mut(u).unwrap().settings.hide_players = true;
            h.persist_settings(u);
            h.apply_coin_change(CoinChange {
                uuid: u,
                delta: 30,
                reason: "match".into(),
                reference: "m1".into(),
            });
        }
        h.remove_online_player(a);
    }
    join(&hub, &db, a, "Alice").await;
    let p = hub.lock().profile(a).unwrap().clone();
    assert!(
        p.settings.hide_players && !p.settings.scoreboard,
        "{:?}",
        p.settings
    );
    assert_eq!(p.coins, 30);
    // From now on the whole object is written again.
    hub.lock().profile_mut(a).unwrap().settings.hide_players = false;
    hub.lock().persist_settings(a);
    db.close().await.unwrap();
    let ok = "SELECT count(*) FROM players WHERE uuid = '00000000-0000-0000-0000-000000000001' \
              AND settings->>'hide_players' = 'false' AND settings->>'scoreboard' = 'false'";
    assert_eq!(net.sql(ok).await, 1);
    assert_eq!(net.sql("SELECT sum(coins)::bigint FROM wallet").await, 60);
    net.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_login_read_before_a_change_is_read_again() {
    let Some(net) = Net::new("stale").await else {
        return;
    };
    let a = id(1);
    let (hub, db) = net.boot().await;
    join(&hub, &db, a, "Alice").await;
    let login = Login {
        uuid: a,
        name: "Alice",
        skin_value: None,
        skin_signature: None,
        ip: "10.1.1.1".parse().unwrap(),
        quest_periods: &[],
    };
    let mark = hub.lock().login_mark(a);
    let data = db.load_login(&login).await.unwrap();
    // The old session earns coins while the new login is being read.
    hub.lock().apply_coin_change(CoinChange {
        uuid: a,
        delta: 70,
        reason: "match".into(),
        reference: "m1".into(),
    });
    assert!(!hub.lock().cache_login(data, mark));
    assert_eq!(hub.lock().profile(a).unwrap().coins, 70);
    join(&hub, &db, a, "Alice").await;
    assert_eq!(hub.lock().profile(a).unwrap().coins, 70);

    // Coins added outside the server (a web shop) arrive with the next login and can be spent.
    net.sql("WITH paid AS (UPDATE wallet SET coins = coins + 500 RETURNING coins) SELECT coins FROM paid")
        .await;
    join(&hub, &db, a, "Alice").await;
    let spend = hub.lock().apply_coin_change(CoinChange {
        uuid: a,
        delta: -550,
        reason: "shop".into(),
        reference: "s1".into(),
    });
    assert_eq!(spend, LedgerOutcome::Applied(20));
    db.close().await.unwrap();
    assert_eq!(net.sql("SELECT coins FROM wallet").await, 20);
    net.drop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn offline_players_leave_memory_but_not_the_database() {
    let Some(net) = Net::new("evict").await else {
        return;
    };
    let first = id(1);
    let (hub, db) = net.boot().await;
    join(&hub, &db, first, "First").await;
    {
        let mut h = hub.lock();
        h.quest_event(first, "bedwars:win", 1, "m1", now_ms());
        h.remove_online_player(first);
        assert!(h.profile(first).is_some(), "kept for a while");
        for n in 0..3_000u128 {
            let u = id(100 + n);
            h.attach(u, &format!("p{n}"), "lobby-1");
            h.remove_online_player(u);
        }
        assert_eq!(h.profiles.len(), crate::OFFLINE_KEPT);
        assert!(h.profile(first).is_none());
        assert!(h.unloaded.len() <= crate::OFFLINE_KEPT && h.changes.len() <= crate::OFFLINE_KEPT);
        // A late reward still reaches the wallet; spending is refused.
        let mut change = CoinChange {
            uuid: first,
            delta: 5,
            reason: "match".into(),
            reference: "late".into(),
        };
        assert_eq!(h.apply_coin_change(change.clone()), LedgerOutcome::Applied(5));
        change.delta = -5;
        change.reference = "spend".into();
        assert_eq!(h.apply_coin_change(change), LedgerOutcome::InsufficientFunds);
    }
    join(&hub, &db, first, "First").await;
    assert_eq!(hub.lock().profile(first).unwrap().coins, 5_005);
    db.close().await.unwrap();
    net.drop().await;
}

/// `/ban`, `/unban` and `/mute` reach players this process has never seen, by name or nickname.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn staff_commands_reach_offline_players() {
    let Some(net) = Net::new("offline").await else {
        return;
    };
    let (staff, target, boss) = (id(1), id(2), id(3));
    let (hub, db) = net.boot().await;
    let grant = |rank| RankGrant {
        rank,
        source: "console".into(),
        granted_by: None,
        expires_at_ms: None,
    };
    for (u, name) in [(staff, "Mod"), (target, "Target"), (boss, "Boss")] {
        join(&hub, &db, u, name).await;
    }
    hub.lock().grant_rank(staff, grant(Rank::Moderator), now_ms());
    hub.lock().grant_rank(boss, grant(Rank::Owner), now_ms());
    db.close().await.unwrap();

    let (hub, db) = net.boot().await;
    join(&hub, &db, staff, "Mod").await;
    let run = async |cmd, args: &str| {
        moderate(Some(&hub), &mut hub.lock(), staff, cmd, args);
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let text = said(&hub, staff);
            if !text.is_empty() {
                return text;
            }
        }
        panic!("no answer to {args}");
    };
    assert_eq!(
        run(ModerationCommand::Ban, "target 7d 핵 사용").await,
        "플레이어를 밴했습니다."
    );
    assert!(run(ModerationCommand::Ban, "Boss perm x").await.contains("권한"));
    assert!(
        run(ModerationCommand::Ban, "Nobody perm x")
            .await
            .contains("찾을 수 없습니다")
    );
    db.flush().await.unwrap();
    let active = "SELECT count(*) FROM punishment WHERE kind = 'ban' AND reason = '핵 사용' \
                  AND revoked_at IS NULL AND expires_at > now() + interval '6 days'";
    assert_eq!(net.sql(active).await, 1);
    db.close().await.unwrap();

    // Another restart: the ban is known at login and can still be lifted.
    let (hub, db) = net.boot().await;
    join(&hub, &db, staff, "Mod").await;
    let run = async |cmd, args: &str| {
        moderate(Some(&hub), &mut hub.lock(), staff, cmd, args);
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let text = said(&hub, staff);
            if !text.is_empty() {
                return text;
            }
        }
        panic!("no answer to {args}");
    };
    assert_eq!(
        run(ModerationCommand::Unban, "TARGET").await,
        "밴을 해제했습니다."
    );
    join(&hub, &db, target, "Target").await;
    assert!(hub.lock().profile(target).unwrap().active_ban.is_none());
    assert!(hub.lock().kicks.is_empty());
    db.close().await.unwrap();
    net.drop().await;
}
