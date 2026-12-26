//! P9 Single Final 2000-Bot Realistic Mix Load Test (`--release`, `#[ignore]`).
//!
//! Run manually once:
//! `cargo test --release -p meteus-server --test load_2000 -- --ignored --nocapture`

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::{Chat, MovePlayer, MovePlayerPosRot};
use meteus_guard::GuardMode;
use meteus_runtime::InstanceStatsSnapshot;
use meteus_server::{ServerConfig, start_embedded};
use meteus_testkit::Client;
use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap()
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// Samples `(working_set_bytes, total_cpu_seconds)` of the current OS process.
#[cfg(target_os = "linux")]
fn sample_process_metrics() -> (u64, f64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rss_kib: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse().ok())
        .unwrap_or(0);
    // Fields 14 and 15 (utime, stime) in 1/100 s, counted after the parenthesised name.
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let ticks: f64 = stat
        .rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .skip(11)
        .take(2)
        .filter_map(|f| f.parse::<f64>().ok())
        .sum();
    (rss_kib * 1024, ticks / 100.0)
}

/// Samples `(working_set_bytes, total_cpu_seconds)` of the current OS process via PowerShell.
#[cfg(not(target_os = "linux"))]
fn sample_process_metrics() -> (u64, f64) {
    let pid = std::process::id();
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("$p = Get-Process -Id {pid}; \"$($p.WorkingSet64) $($p.CPU)\""),
        ])
        .output()
        .expect("query process metrics");
    let s = String::from_utf8_lossy(&out.stdout);
    let mut parts = s.split_whitespace();
    let ws: u64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let cpu: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    (ws, cpu)
}

/// Thread id -> (thread name without its number, CPU seconds) from `/proc`; empty where that
/// does not exist.
fn thread_cpu() -> HashMap<String, (String, f64)> {
    let mut out = HashMap::new();
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return out;
    };
    for t in tasks.flatten() {
        // Field 1 of `schedstat` is the time on the CPU in nanoseconds.
        let (Ok(name), Ok(sched)) = (
            std::fs::read_to_string(t.path().join("comm")),
            std::fs::read_to_string(t.path().join("schedstat")),
        ) else {
            continue;
        };
        let group = name
            .trim()
            .trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
        let ns: f64 = sched
            .split_whitespace()
            .next()
            .and_then(|x| x.parse().ok())
            .unwrap_or(0.0);
        out.insert(
            t.file_name().to_string_lossy().into_owned(),
            (group.to_owned(), ns / 1e9),
        );
    }
    out
}

/// Overrides for machines that cannot also drive 2,000 bots: `METEUS_LOAD_BOTS` (count) and
/// `METEUS_LOAD_WAVE_MS` (time between waves of 80 joins).
fn setting(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[ignore]
#[tokio::test(flavor = "multi_thread")]
async fn load_2000_realistic_mix() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
    let addr = free_addr();
    let mut instances: Vec<(String, meteus_sim::hooks::Setup)> = (1..=4)
        .map(|n| (format!("lobby-{n}"), game_lobby::setup()))
        .collect();
    instances.extend(game_pvp::setups()); // pvp_lobby, pvp_ffa, pvp_uhc, pvp_pot
    instances.push(("bwlobby".into(), game_bedwars::lobby_setup_default()));
    instances.push(("skywars".into(), game_skywars::setup()));
    instances.push(("bridge".into(), game_bridge::setup()));
    instances.push(("tntrun".into(), game_tntrun::setup()));

    let mut cfg = ServerConfig::dev(addr, data_dir(), false);
    let expected_instances = instances.len();
    cfg.instances = instances;
    cfg = cfg.with_guard(GuardMode::Enforce);

    let srv = start_embedded(cfg).await.unwrap();
    let instance_count = srv.sim.scheduler().stats_snapshot().len();
    assert_eq!(
        instance_count, expected_instances,
        "every configured instance runs (the PvP set gained pvp_underwater in round 47)"
    );

    // Build 2,000 bot assignments: 480 lobby, 600 PvP, 920 minigame/arcade.
    let mut targets = Vec::with_capacity(2000);
    for (name, count) in [
        ("lobby-1", 120),
        ("lobby-2", 120),
        ("lobby-3", 120),
        ("lobby-4", 120),
        ("pvp_lobby", 120),
        ("pvp_ffa", 120),
        ("pvp_uhc", 120),
        ("pvp_pot", 120),
        ("pvp_underwater", 120),
        ("bwlobby", 230),
        ("skywars", 230),
        ("bridge", 230),
        ("tntrun", 230),
    ] {
        for _ in 0..count {
            targets.push(name);
        }
    }
    assert_eq!(targets.len(), 2000);
    // A smaller run keeps the same mix: every k-th assignment.
    let bots = setting("METEUS_LOAD_BOTS", 2000).clamp(1, 2000);
    let targets: Vec<&str> = (0..bots).map(|i| targets[i * 2000 / bots]).collect();

    let proto_mix = [
        ProtocolVersion::V774,
        ProtocolVersion::V773,
        ProtocolVersion::V770,
        ProtocolVersion::V767,
        ProtocolVersion::V765,
    ];

    let connected = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::with_capacity(bots);
    // The bots get their own runtime so their CPU time can be told apart from the server's.
    let bot_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("bot")
        .build()
        .unwrap();

    let wave = Duration::from_millis(setting("METEUS_LOAD_WAVE_MS", 120) as u64);
    // Ramp 2,000 bots in waves of 80 so TCP listen backlog & initial chunk sends stay smooth.
    for (chunk_idx, chunk) in targets.chunks(80).enumerate() {
        for (offset, &target) in chunk.iter().enumerate() {
            let bot_id = chunk_idx * 80 + offset;
            let version = proto_mix[bot_id % proto_mix.len()];
            let connected = connected.clone();
            let failed = failed.clone();
            let stop = stop.clone();
            handles.push(bot_rt.spawn(async move {
                let name = format!("Load{bot_id}");
                let Ok(mut client) = Client::join(addr, &name, version).await else {
                    failed.fetch_add(1, Ordering::Relaxed);
                    return;
                };
                if target.starts_with("pvp_") && target != "pvp_lobby" {
                    // The rules gate would send every bot back to the PvP lobby.
                    let _ = client.command("server pvp_lobby").await;
                    let _ = client.collect(Duration::from_millis(2500)).await;
                    let _ = client.command("동의").await;
                }
                if target != "lobby-1" && client.command(&format!("server {target}")).await.is_err() {
                    failed.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                connected.fetch_add(1, Ordering::Relaxed);

                let mut move_tick = tokio::time::interval(Duration::from_millis(250));
                move_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut iter = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    tokio::select! {
                        r = client.recv() => {
                            if r.is_err() {
                                break;
                            }
                        }
                        _ = move_tick.tick() => {
                            iter += 1;
                            let yaw = ((bot_id as f32 * 13.0 + iter as f32 * 5.0) % 360.0) - 180.0;
                            if client.send(&MovePlayerPosRot(MovePlayer {
                                pos: Some(client.position),
                                rot: Some((yaw, 0.0)),
                                on_ground: true,
                                horizontal_collision: false,
                            })).await.is_err() {
                                break;
                            }
                            if iter.is_multiple_of(32) && bot_id % 10 == 0 {
                                let _ = client.send(&Chat {
                                    message: "ping".into(),
                                    timestamp: 0,
                                    salt: 0,
                                    signature: None,
                                    last_seen_offset: 0,
                                    last_seen_acknowledged: [0; 3],
                                    checksum: 0,
                                }).await;
                            }
                        }
                    }
                }
            }));
        }
        tokio::time::sleep(wave).await;
    }

    // Wait until bots settle into steady state (max 15s ramp tail).
    let settle_deadline = Instant::now() + Duration::from_secs(15);
    while connected.load(Ordering::Relaxed) + failed.load(Ordering::Relaxed) < bots
        && Instant::now() < settle_deadline
    {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;

    // The process sample may take seconds (PowerShell starts), so the clock runs exactly from
    // one tick snapshot to the other. It used to start after the sample, which counted the
    // ticks of that time without its seconds: 21.6-23.8 "TPS" at a true 20.
    let before_online = srv.sim.online();
    let (before_ws, before_cpu) = sample_process_metrics();
    let t0 = Instant::now();
    let before_stats: HashMap<u64, InstanceStatsSnapshot> = srv
        .sim
        .scheduler()
        .stats_snapshot()
        .into_iter()
        .map(|s| (s.id.0, s))
        .collect();
    let before_threads = thread_cpu();

    // 15-second steady-state measurement window.
    tokio::time::sleep(Duration::from_secs(15)).await;

    let after_stats = srv.sim.scheduler().stats_snapshot();
    let elapsed = t0.elapsed().as_secs_f64();
    let after_online = srv.sim.online();
    let (after_ws, after_cpu) = sample_process_metrics();
    let after_threads = thread_cpu();

    stop.store(true, Ordering::Relaxed);
    for h in handles {
        h.abort();
    }
    srv.sim.shutdown();
    bot_rt.shutdown_background();

    let mut total_sim_us = 0_u64;
    let mut worst_avg_mspt = 0.0_f64;
    let mut max_single_mspt = 0.0_f64;
    let mut min_tps = f64::MAX;

    println!("\n=== P9 2000-BOT FINAL LOAD REPORT ===");
    println!(
        "bots_connected={} bots_failed={} online_start={} online_end={} steady_secs={:.2}",
        connected.load(Ordering::Relaxed),
        failed.load(Ordering::Relaxed),
        before_online,
        after_online,
        elapsed
    );

    for s in &after_stats {
        let prev = before_stats.get(&s.id.0);
        let d_ticks = s.ticks.saturating_sub(prev.map_or(0, |p| p.ticks));
        let d_us = s.total_us.saturating_sub(prev.map_or(0, |p| p.total_us));
        total_sim_us += d_us;
        let tps = d_ticks as f64 / elapsed;
        let avg_mspt = if d_ticks > 0 {
            (d_us as f64 / d_ticks as f64) / 1000.0
        } else {
            0.0
        };
        let worst_mspt = s.worst_us as f64 / 1000.0;
        worst_avg_mspt = worst_avg_mspt.max(avg_mspt);
        max_single_mspt = max_single_mspt.max(worst_mspt);
        if d_ticks > 0 {
            min_tps = min_tps.min(tps);
        }
        println!(
            "  inst={} ticks={} tps={:.2} avg_mspt={:.3} worst_mspt={:.3} drains={}",
            s.id.0, d_ticks, tps, avg_mspt, worst_mspt, s.drains
        );
    }

    let rss_mib = after_ws.max(before_ws) as f64 / (1024.0 * 1024.0);
    let total_proc_cores = (after_cpu - before_cpu).max(0.0) / elapsed;
    let sim_cores = (total_sim_us as f64 / 1_000_000.0) / elapsed;

    println!(
        "SUMMARY: sim_cores={:.3} total_proc_cores_incl_2000bots={:.3} rss_mib={:.1} min_tps={:.2} worst_avg_mspt={:.3} max_worst_mspt={:.3}",
        sim_cores, total_proc_cores, rss_mib, min_tps, worst_avg_mspt, max_single_mspt
    );

    let mut groups: HashMap<&str, f64> = HashMap::new();
    for (tid, (name, cpu)) in &after_threads {
        let before = before_threads.get(tid).map_or(0.0, |t| t.1);
        *groups.entry(name).or_default() += (cpu - before) / elapsed;
    }
    let mut groups: Vec<_> = groups.into_iter().filter(|(_, c)| *c > 0.001).collect();
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (name, cores) in groups {
        println!("  threads={name} cores={cores:.3}");
    }

    assert!(
        after_online as usize >= bots * 39 / 40,
        "expected >= {} live bots, got {after_online}",
        bots * 39 / 40
    );
    assert!(
        worst_avg_mspt < 50.0,
        "expected every instance avg MSPT < 50.0 (20 TPS), got {worst_avg_mspt:.3}"
    );
    assert!(
        rss_mib <= 8192.0,
        "expected RSS <= 8192 MiB (8 GB), got {rss_mib:.1} MiB"
    );
}
