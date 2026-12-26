//! A SkyWars match over the wire, with the oldest and the newest client: the match ends, the
//! winner stays for the next one and gets the next map, the other goes home.

use mc_proto::ids::PacketKind as K;
use mc_proto::packets::play::*;
use mc_proto::{Direction, ProtocolVersion, State};
use meteus_guard::GuardMode;
use meteus_server::{ServerConfig, start_embedded};
use meteus_testkit::Client;
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

/// What a client got during `seconds`: map chunks, each batch confirmed as a game does, and the
/// last position it was put at.
async fn listen(client: &mut Client, version: ProtocolVersion, seconds: u64) -> (usize, Option<[f64; 3]>) {
    let mut chunks = 0;
    let mut at = None;
    for _ in 0..seconds * 10 {
        for (kind, body) in client.collect(Duration::from_millis(100)).await.unwrap() {
            match kind {
                K::PlayClientboundLevelChunkWithLight => chunks += 1,
                K::PlayClientboundChunkBatchFinished => {
                    client
                        .send(&ChunkBatchReceived {
                            desired_chunks_per_tick: 20.0,
                        })
                        .await
                        .unwrap();
                }
                K::PlayClientboundPlayerPosition => {
                    let (_, r) =
                        mc_proto::packets::split(&body, version, State::Play, Direction::Clientbound)
                            .unwrap();
                    at = Some(
                        mc_proto::packets::decode::<PlayerPosition>(r, version)
                            .unwrap()
                            .pos,
                    );
                }
                _ => {}
            }
        }
    }
    (chunks, at)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_winner_plays_again_on_the_next_map() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data, false);
    cfg.instances = vec![
        ("lobby-1".into(), game_lobby::setup()),
        ("skywars".into(), game_skywars::setup()),
    ];
    let srv = start_embedded(cfg.with_guard(GuardMode::Enforce)).await.unwrap();
    let (old, new) = (ProtocolVersion::V765, ProtocolVersion::LATEST);
    let mut stays = Client::join(srv.addr, "Stays", old).await.unwrap();
    let mut quits = Client::join(srv.addr, "Quits", new).await.unwrap();
    for c in [&mut stays, &mut quits] {
        c.command("server skywars").await.unwrap();
        c.expect::<Respawn>(T).await.unwrap();
    }
    // The countdown takes 15 seconds; then one of them gives up.
    let (_, (first, _)) = tokio::join!(listen(&mut quits, new, 18), listen(&mut stays, old, 18));
    assert!(first > 0, "the first map");
    quits.command("leave").await.unwrap();
    quits.expect::<Respawn>(T).await.unwrap();
    listen(&mut stays, old, 1).await;
    stays.command("again").await.unwrap();
    // The result stands for 15 seconds, then the next map comes to whoever stayed.
    let (chunks, at) = listen(&mut stays, old, 19).await;
    assert!(chunks >= first, "the next map: {chunks} chunks after {first}");
    let [x, _, z] = at.expect("a new cage");
    assert!(x.abs().max(z.abs()) > 20.0, "on an island, not at {x} {z}");
    srv.sim.shutdown();
}
