//! PvP progress and the rules agreement survive a server restart (needs `METEUS_TEST_DB`).

use mc_proto::ProtocolVersion;
use meteus_hub::runtime::{SharedHub, now_ms};
use meteus_server::{ServerConfig, start_embedded};
use meteus_testkit::Client;
use std::time::Duration;

type Pvp = parking_lot::Mutex<game_pvp::network::PvpNetwork>;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pvp_state_survives_a_restart() {
    let Ok(spec) = std::env::var("METEUS_TEST_DB") else {
        return;
    };
    let parts: Vec<&str> = spec.split(':').collect();
    let db = platform_db::DbConfig {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
        dbname: parts[3].into(),
        schema: format!("meteus_v7_restart_{}", std::process::id()),
    };
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let config = || {
        let mut cfg = ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data.clone(), false);
        cfg.instances = game_pvp::setups();
        cfg.db = Some(db.clone());
        cfg
    };

    let srv = start_embedded(config()).await.unwrap();
    let mut clients = Vec::new();
    for name in ["RestartA", "RestartB"] {
        let mut c = Client::join(srv.addr, name, ProtocolVersion::LATEST)
            .await
            .unwrap();
        c.command("동의").await.unwrap();
        c.collect(Duration::from_millis(500)).await.unwrap();
        clients.push(c);
    }
    let [a, b] = {
        let hub = srv.sim.services.get::<SharedHub>().unwrap();
        let hub = hub.lock();
        ["RestartA", "RestartB"].map(|n| hub.online_id(n).unwrap())
    };
    {
        let game = srv.sim.services.get::<Pvp>().unwrap();
        let mut game = game.lock();
        game.record(b, Some(a));
        game.select(a, "AXE");
        assert!(game.save_layout(a, "SWORD", [(0, 3)].into(), None));
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(clients);
    srv.sim.shutdown();

    let srv = start_embedded(config()).await.unwrap();
    {
        let game = srv.sim.services.get::<Pvp>().unwrap();
        let mut game = game.lock();
        assert_eq!((game.stats[&a].kills, game.stats[&b].deaths), (1, 1));
        assert_eq!(game.selected[&a], "AXE");
        assert_eq!(game.layouts[&a]["SWORD"], [(0, 3)].into());
        assert_eq!(game.kill_board(Some(1), false, 10, now_ms()), vec![(a, 1)]);
        assert_eq!(game.known_id("restarta"), Some(a));
    }
    let mut c = Client::join(srv.addr, "RestartA", ProtocolVersion::LATEST)
        .await
        .unwrap();
    c.collect(Duration::from_millis(500)).await.unwrap();
    let hub = srv.sim.services.get::<SharedHub>().unwrap();
    assert!(
        hub.lock().profile(a).unwrap().rules_agreed_at_ms.is_some(),
        "the rules are not asked again"
    );
    srv.sim.shutdown();
    platform_db::Db::connect(&db)
        .await
        .unwrap()
        .client()
        .batch_execute(&format!("DROP SCHEMA {} CASCADE", db.schema))
        .await
        .unwrap();
}
