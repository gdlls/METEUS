//! No serverbound play packet, however malformed, may crash an instance: that would evacuate
//! everyone in it. The seed is fixed; `METEUS_FUZZ_ROUNDS` runs more rounds with other seeds.

use mc_proto::ProtocolVersion;
use meteus_server::{ServerConfig, start_embedded};
use meteus_sim::hooks::Setup;
use meteus_testkit::Client;
use std::path::PathBuf;
use std::time::Duration;

/// xorshift64*
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Fields that decode often and hold extreme values.
    fn payload(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..self.next() % 9 {
            match self.next() % 9 {
                0 => out.push((self.next() % 4) as u8),
                1 => out.push(self.next() as u8),
                // VarInts: -1, i32::MAX, i32::MIN.
                2 => out.extend([0xff, 0xff, 0xff, 0xff, 0x0f]),
                3 => out.extend([0xff, 0xff, 0xff, 0xff, 0x07]),
                4 => out.extend([0x80, 0x80, 0x80, 0x80, 0x08]),
                5 => {
                    let special = [f64::NAN, f64::INFINITY, -0.0, 1e300, 3e7, -65.0, 0.5];
                    out.extend(special[self.next() as usize % special.len()].to_be_bytes());
                }
                6 => {
                    let special = [f32::NAN, f32::NEG_INFINITY, 1e38, 0.5, 720.0];
                    out.extend(special[self.next() as usize % special.len()].to_be_bytes());
                }
                7 => out.extend(self.next().to_be_bytes()),
                _ => {
                    let text = ["", "a", "/", "give @s ", "플레이어", "\u{0}\u{fffd}", "§k"];
                    let t = text[self.next() as usize % text.len()];
                    out.push(t.len() as u8);
                    out.extend(t.as_bytes());
                }
            }
        }
        out
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn malformed_play_packets_never_crash_an_instance() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data, false);
    let mut names = vec!["lobby-1".to_owned()];
    cfg.instances = vec![(names[0].clone(), Setup::dev())];
    for (name, setup) in [
        ("lobby-2", game_lobby::setup()),
        ("skywars", game_skywars::setup()),
        ("buildbattle", game_buildbattle::setup()),
        ("build", game_build::setup()),
    ]
    .into_iter()
    .chain(game_pvp::setups().iter().map(|(n, s)| (n.as_str(), s.clone())))
    {
        names.push(name.to_owned());
        cfg.instances.push((name.to_owned(), setup));
    }
    let instances = cfg.instances.len();
    let server = start_embedded(cfg.with_guard(meteus_guard::GuardMode::Enforce))
        .await
        .unwrap();
    let rounds: u64 = std::env::var("METEUS_FUZZ_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(1);
    for round in 0..rounds {
        for (i, name) in names.iter().enumerate() {
            let v = [
                ProtocolVersion::LATEST,
                ProtocolVersion::V765,
                ProtocolVersion::V770,
            ][(i + round as usize) % 3];
            let seed = 0x9E37_79B9 + round * 1000 + i as u64;
            let mut rng = Rng(seed);
            let mut sent = 0;
            while sent < 2500 {
                // A packet may get its sender kicked; that is fine.
                let mut a = Client::join(server.addr, "Fuzz", v).await.expect("login works");
                let _ = a.command(&format!("server {name}")).await;
                let _ = a.collect(Duration::from_millis(250)).await;
                while sent < 2500 {
                    sent += 1;
                    let mut body = vec![(rng.next() % 72) as u8];
                    body.extend(rng.payload());
                    if a.send_raw(&body).await.is_err() {
                        break;
                    }
                    if sent % 100 == 0 && a.collect(Duration::from_millis(20)).await.is_err() {
                        break;
                    }
                }
                let _ = a.collect(Duration::from_millis(100)).await;
            }
            assert_eq!(
                server.sim.scheduler().instance_count(),
                instances,
                "{name} crashed ({v:?}, seed {seed})"
            );
        }
    }
    server.sim.shutdown();
}
