//! P3: players of an instance that panics or hangs are sent through the configuration phase
//! into a live instance; a hung instance that wakes up later cannot reach them any more.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::*;
use meteus_server::ServerConfig;
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

const T: Duration = Duration::from_secs(8);

fn crashy(reg: &mut Registry) {
    meteus_sim::dev::install(reg);
    let p = reg.commands.literal(ROOT, "panic");
    reg.commands
        .executes(p, CommandFn(|_, _, _| panic!("test: instance panic")));
    let h = reg.commands.literal(ROOT, "hang");
    reg.commands.executes(h, CommandFn(hang));
}

fn hang(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    std::thread::sleep(Duration::from_secs(4));
    // Runs after the watchdog gave up on this instance: must never reach the client.
    inst.send_message(player, &mc_text::Component::text("zombie"));
}

async fn start() -> SocketAddr {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev(addr, data, false);
    let crash = Setup {
        install: crashy,
        ..Setup::dev()
    };
    cfg.instances = vec![
        ("lobby-1".into(), Setup::dev()),
        ("crash-a".into(), crash.clone()),
        ("crash-b".into(), crash.clone()),
        ("crash-c".into(), crash.clone()),
        ("crash-d".into(), crash),
    ];
    cfg.hang_after = Duration::from_secs(1);
    common::start(cfg).await;
    addr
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

async fn go(a: &mut Client, target: &str) {
    a.command(&format!("server {target}")).await.unwrap();
    a.expect::<Respawn>(T).await.unwrap();
    a.collect(Duration::from_millis(300)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn panic_and_hang_evacuate_through_reconfiguration() {
    let addr = start().await;
    for (v, panic_at, hang_at) in [
        (ProtocolVersion::LATEST, "crash-a", "crash-b"),
        (ProtocolVersion::V765, "crash-c", "crash-d"),
    ] {
        let mut a = Client::join(addr, &format!("TkEvac{}", v.number()), v)
            .await
            .unwrap();
        a.collect(Duration::from_millis(300)).await.unwrap();

        // Panic: the client is reconfigured and logs into lobby-1 again.
        go(&mut a, panic_at).await;
        a.command("devhud").await.unwrap();
        a.command("panic").await.unwrap();
        a.expect::<Login>(T).await.unwrap();
        a.collect(Duration::from_millis(500)).await.unwrap();
        assert!(
            wheres(&mut a).await.contains("lobby-1"),
            "{v:?}: evacuated to lobby-1"
        );

        // Hang: the watchdog gives up after 1 s; the instance's late message is dropped.
        go(&mut a, hang_at).await;
        a.command("hang").await.unwrap();
        a.expect::<Login>(T).await.unwrap();
        let got = a.collect(Duration::from_secs(5)).await.unwrap();
        for (k, body) in &got {
            if *k == mc_proto::ids::PacketKind::PlayClientboundSystemChat {
                assert!(
                    !String::from_utf8_lossy(body).contains("zombie"),
                    "{v:?}: zombie instance reached the client"
                );
            }
        }
        assert!(
            wheres(&mut a).await.contains("lobby-1"),
            "{v:?}: evacuated after the hang"
        );
    }
}
