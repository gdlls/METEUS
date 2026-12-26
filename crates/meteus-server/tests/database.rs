//! A server on a real PostgreSQL (`METEUS_TEST_DB`): what a player does is stored, comes back at
//! the next login, and a ban stored there refuses the login.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::SystemChat;
use meteus_server::{ServerConfig, start_embedded};
use meteus_testkit::Client;
use platform_db::{Db, DbConfig, DbHandle, Durability};
use std::path::PathBuf;
use std::time::Duration;

async fn chat_until(client: &mut Client, text: &str) {
    for _ in 0..50 {
        let line = client.expect::<SystemChat>(Duration::from_secs(5)).await.unwrap();
        if mc_text::tag_to_json(&line.content).contains(text) {
            return;
        }
    }
    panic!("no chat line with {text:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn players_are_stored_restored_and_banned() {
    let Ok(spec) = std::env::var("METEUS_TEST_DB") else {
        return;
    };
    let parts: Vec<&str> = spec.split(':').collect();
    let db_cfg = DbConfig {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
        dbname: parts[3].into(),
        schema: format!("meteus_server_{}", std::process::id()),
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // `data_dir/spool` must not hold another run's writes.
    let config = || {
        let mut cfg = ServerConfig::lobby("127.0.0.1:0".parse().unwrap(), root.join("data"), false);
        cfg.instances.truncate(1);
        cfg.db = Some(db_cfg.clone());
        cfg
    };
    let srv = start_embedded(config()).await.unwrap();
    let mut a = Client::join(srv.addr, "DbAlice", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(srv.addr, "DbBob", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.command("friend add DbBob").await.unwrap();
    chat_until(&mut b, "친구 요청").await;
    b.command("friend accept DbAlice").await.unwrap();
    chat_until(&mut a, "친구가 되었습니다").await;
    let handle = srv.sim.services.get::<DbHandle>().unwrap();
    assert_eq!(handle.close().await.unwrap(), Durability::Database);
    drop((a, b));
    srv.sim.shutdown();

    let db = Db::connect(&db_cfg).await.unwrap();
    let friends: i64 = db
        .client()
        .query_one("SELECT count(*) FROM friend", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(friends, 1);
    db.client()
        .batch_execute(
            "INSERT INTO punishment (uuid, kind, reason) \
             SELECT uuid, 'ban', 'test' FROM players WHERE name = 'DbBob'",
        )
        .await
        .unwrap();

    let srv = start_embedded(config()).await.unwrap();
    let mut a = Client::join(srv.addr, "DbAlice", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.command("friend list").await.unwrap();
    chat_until(&mut a, "DbBob").await;
    assert!(
        Client::join(srv.addr, "DbBob", ProtocolVersion::LATEST)
            .await
            .is_err(),
        "a stored ban refuses the login"
    );
    srv.sim.services.get::<DbHandle>().unwrap().close().await.unwrap();
    srv.sim.shutdown();
    db.client()
        .batch_execute(&format!("DROP SCHEMA \"{}\" CASCADE", db_cfg.schema))
        .await
        .unwrap();
}
