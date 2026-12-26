//! `/setrank` on offline players against a real PostgreSQL. Runs when `METEUS_TEST_DB`
//! (`host:port:user:dbname`, password in `METEUS_TEST_DB_PASSWORD`) is set, in a scratch schema.

use meteus_hub::HubService;
use meteus_hub::rank_command::{RankActor, run};
use parking_lot::Mutex;
use platform_db::profiles::{self, KnownPlayer, PlayerProfile, find_player_by_name};
use platform_db::ranks::{Rank, highest_active};
use platform_db::{Db, DbConfig, DbHandle, MIGRATIONS, migrate, start_writer};
use platform_ui::lang::Messages;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

async fn login(db: &Db, uuid: Uuid, name: &str, ip: std::net::IpAddr) -> PlayerProfile {
    let login = profiles::Login {
        uuid,
        name,
        skin_value: None,
        skin_signature: None,
        ip,
        quest_periods: &[],
    };
    profiles::load_login(db, &login).await.unwrap().profile
}

async fn wait_for(db: &Db, name: &str, done: impl Fn(&KnownPlayer) -> bool) -> KnownPlayer {
    for _ in 0..100 {
        let player = find_player_by_name(db, name).await.unwrap().unwrap();
        if done(&player) {
            return player;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the rank change of {name} never reached the database");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn setrank_reaches_offline_players_through_the_database() {
    let Ok(spec) = std::env::var("METEUS_TEST_DB") else {
        return;
    };
    let parts: Vec<&str> = spec.split(':').collect();
    let cfg = DbConfig {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
        dbname: parts[3].into(),
        schema: format!("meteus_setrank_test_{}", std::process::id()),
    };
    let mut db = Db::connect(&cfg).await.unwrap();
    migrate(&mut db, MIGRATIONS).await.unwrap();
    db.check(&[
        profiles::SET_RANK_SQL,
        profiles::FIND_PLAYER_BY_NAME_SQL,
        profiles::LOGIN_GAME_XP_SQL,
    ])
    .await
    .unwrap();
    let ip = "127.0.0.1".parse().unwrap();
    let (old, new, thief) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
    for (id, name) in [(old, "Shared"), (new, "shared"), (thief, "Thief")] {
        login(&db, id, name, ip).await;
    }
    let schema = &cfg.schema;
    db.client()
        .batch_execute(&format!(
            "UPDATE {schema}.players SET last_seen = now() - interval '1 day' WHERE uuid = '{old}'; \
             UPDATE {schema}.players SET nick = 'Shared' WHERE uuid = '{thief}'; \
             INSERT INTO {schema}.player_rank (uuid, rank, source) \
             VALUES ('{new}', 'vip', 'purchase'), ('{new}', 'admin', 'grant'); \
             INSERT INTO {schema}.stat_counter (uuid, mode, stat, value) VALUES ('{new}', 'skywars', 'xp', 99)"
        ))
        .await
        .unwrap();
    // Level experience arrives with the login profile.
    let profile = login(&db, new, "shared", ip).await;
    assert_eq!(profile.game_xp["skywars"], 99);

    let spool = std::env::temp_dir().join(format!("{schema}.jsonl"));
    let handle = Arc::new(DbHandle::new(
        Db::connect(&cfg).await.unwrap(),
        start_writer(cfg.clone(), spool),
    ));
    let lang = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
    let mut hub = HubService::new(Arc::new(Messages::load_dir(&lang).unwrap()));
    hub.set_db(handle);
    // A stale profile of an earlier session must not win over the database.
    hub.cache_profile(PlayerProfile::new(old, "Shared"));
    let hub = Arc::new(Mutex::new(hub));
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let console = RankActor::Console(Arc::new(move |l| sink.lock().push(l.plain())));

    // The most recent user of the name; the nickname of someone else never counts.
    run(&hub, &console, "SHARED moderator");
    let found = wait_for(&db, "shared", |p| highest_active(&p.ranks, 0) == Rank::Moderator).await;
    assert_eq!(found.uuid, new);
    assert_eq!(
        found.ranks.len(),
        2,
        "admin is replaced, the historical purchase row stays"
    );
    assert!(lines.lock()[0].contains("shared"));

    run(&hub, &console, "shared 해제");
    wait_for(&db, "shared", |p| p.ranks.len() == 1).await;
    run(&hub, &console, "Ghost admin");
    for _ in 0..100 {
        if lines.lock().len() == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(lines.lock()[2].contains("접속한 적이 없습니다"));

    // A player who is not an online owner gets no lookup at all.
    run(&hub, &RankActor::Player(thief), "Thief owner");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let thief = find_player_by_name(&db, "Thief").await.unwrap().unwrap();
    assert!(thief.ranks.is_empty());

    db.client()
        .batch_execute(&format!("DROP SCHEMA \"{schema}\" CASCADE"))
        .await
        .unwrap();
}
