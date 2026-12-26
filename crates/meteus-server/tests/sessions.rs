//! Which connection a player is: replaced logins, late disconnects, crashed default instance.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::{PlayDisconnect, SystemChat};
use meteus_server::{RunningServer, ServerConfig, start_embedded};
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{CommandFn, Registry, Setup};
use meteus_testkit::Client;
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(8);

fn crashy(reg: &mut Registry) {
    meteus_sim::dev::install(reg);
    let p = reg.commands.literal(ROOT, "panic");
    reg.commands
        .executes(p, CommandFn(|_, _, _| panic!("test: instance panic")));
}

async fn start() -> RunningServer {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data, false);
    let crash = Setup {
        install: crashy,
        ..Setup::dev()
    };
    cfg.instances = vec![("lobby-1".into(), crash.clone()), ("lobby-2".into(), crash)];
    start_embedded(cfg).await.unwrap()
}

async fn wheres(a: &mut Client) -> String {
    a.command("where").await.unwrap();
    loop {
        let m = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
        if m.contains("현재 위치") {
            return m;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_login_replaces_the_first_for_good() {
    let server = start().await;
    for v in [ProtocolVersion::LATEST, ProtocolVersion::V765] {
        let mut old = Client::join(server.addr, "Twice", v).await.unwrap();
        old.collect(Duration::from_millis(300)).await.unwrap();
        let mut new = Client::join(server.addr, "Twice", v).await.unwrap();
        let PlayDisconnect(reason) = old.expect(T).await.unwrap();
        assert!(format!("{reason:?}").contains("duplicate_login"), "{reason:?}");
        assert!(old.collect(T).await.is_err(), "the old connection is closed");
        // The end of the old connection used to remove the new one.
        drop(old);
        new.collect(Duration::from_millis(700)).await.unwrap();
        assert_eq!(server.sim.online(), 1);
        assert!(wheres(&mut new).await.contains("lobby-1"));
        drop(new);
        while server.sim.online() != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    server.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn logins_continue_after_the_default_instance_crashed() {
    let server = start().await;
    let mut a = Client::join(server.addr, "Crasher", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.command("panic").await.unwrap();
    a.expect::<mc_proto::packets::play::Login>(T).await.unwrap();
    assert!(wheres(&mut a).await.contains("lobby-2"));
    let late = Client::join(server.addr, "Newcomer", ProtocolVersion::LATEST);
    let mut late = tokio::time::timeout(T, late).await.expect("login hangs").unwrap();
    assert!(wheres(&mut late).await.contains("lobby-2"));
    // With the last instance gone, players are told instead of being left in limbo.
    a.command("panic").await.unwrap();
    assert!(late.collect(T).await.is_err());
    let nowhere = Client::join(server.addr, "Nobody", ProtocolVersion::LATEST);
    assert!(
        tokio::time::timeout(T, nowhere)
            .await
            .expect("login hangs")
            .is_err()
    );
    server.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quitting_during_transfers_leaves_nobody_behind() {
    let server = start().await;
    for i in 0..30 {
        let mut a = Client::join(server.addr, "Hopper", ProtocolVersion::LATEST)
            .await
            .unwrap();
        a.command("server lobby-2").await.unwrap();
        if i % 3 == 1 {
            a.collect(Duration::from_millis(i)).await.unwrap();
        }
        drop(a);
    }
    tokio::time::timeout(T, async {
        while server.sim.online() != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("players stayed online after quitting");
    let mut watcher = Client::join(server.addr, "Watcher", ProtocolVersion::LATEST)
        .await
        .unwrap();
    for lobby in ["lobby-1", "lobby-2"] {
        if lobby == "lobby-2" {
            watcher.command("server lobby-2").await.unwrap();
        }
        let seen = watcher.collect(Duration::from_millis(700)).await.unwrap();
        assert!(
            !seen
                .iter()
                .any(|(_, b)| String::from_utf8_lossy(b).contains("Hopper")),
            "a ghost remains in {lobby}"
        );
    }
    server.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_full_server_takes_staff_and_returning_players() {
    use meteus_hub::rank_command::{self, RankActor};
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data, false);
    cfg.instances = vec![("lobby-1".into(), Setup::dev())];
    cfg.max_players = 1;
    let server = start_embedded(cfg).await.unwrap();
    let v = ProtocolVersion::LATEST;
    let gone = async || {
        while server.sim.online() != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };

    let mut staff = Client::join(server.addr, "Keeper", v).await.unwrap();
    staff.collect(Duration::from_millis(300)).await.unwrap();
    let hub = server
        .sim
        .services
        .get::<meteus_hub::runtime::SharedHub>()
        .unwrap();
    let console = RankActor::Console(std::sync::Arc::new(|_| {}));
    rank_command::run(&hub, &console, "Keeper moderator");
    drop(staff);
    gone().await;

    let mut first = Client::join(server.addr, "First", v).await.unwrap();
    first.collect(Duration::from_millis(300)).await.unwrap();
    assert!(Client::join(server.addr, "Second", v).await.is_err(), "full");
    // The same player again, whose old connection has not timed out yet.
    let mut again = Client::join(server.addr, "First", v).await.unwrap();
    again.collect(Duration::from_millis(300)).await.unwrap();
    Client::join(server.addr, "Keeper", v).await.unwrap();
    server.sim.shutdown();
}
