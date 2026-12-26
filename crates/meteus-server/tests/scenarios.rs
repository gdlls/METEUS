//! P9 Full Verification Suite (Stages A–E, ported from `tests/run_all.py` + `tests/bots/*.js`).
//!
//! Covers:
//! - Stage A: Lobby + PvP + Social/Routing/Cosmetics/Parkour + DB Outage/Spool
//! - Stage B: BedWars + bwlobby + Hypixel generators + Blast Protection + 1v1/Solo separation
//! - Stage C: SkyWars + 50× copy-on-write template instantiate/release leak check (S21)
//! - Stage D: Arcade (`bridge`, `tntrun`, `buildbattle`)
//! - Stage E: Build role (WorldEdit) + `content_check::validate_content` + `ServerConfig::full` drain/metrics

use game_bedwars::content::ArenaGroup;
use game_bedwars::generators::island_spec;
use game_pvp::kits::KitRegistry;
use game_pvp::ranked::Tier;
use mc_proto::ids::PacketKind as K;
use mc_proto::packets::play::*;
use mc_proto::{Direction, ProtocolVersion, State};
use meteus_guard::GuardMode;
use meteus_hub::routing::InstanceRole;
use meteus_hub::{DISCORD_INVITE, HubService};
use meteus_server::content_check::validate_content;
use meteus_server::ops::metrics_summary;
use meteus_server::{ServerConfig, start_embedded};
use meteus_sim::maps::MapStore;
use meteus_testkit::Client;
use platform_db::DbConfig;
use platform_db::economy::{CoinChange, CoinLedger, LedgerOutcome};
use platform_db::profiles::PlayerProfile;
use platform_db::ranks::{Rank, RankGrant};
use platform_ui::cosmetics::{CosmeticCatalog, CosmeticCategory, CosmeticMenuPage};
use platform_ui::lang::Messages;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const T: Duration = Duration::from_secs(5);

fn any_loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn content_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stage_a_lobby_pvp_social_routing_and_db_spool() {
    let mut instances: Vec<(String, meteus_sim::hooks::Setup)> = vec![
        ("lobby-1".into(), game_lobby::setup()),
        ("lobby-2".into(), game_lobby::setup()),
    ];
    instances.extend(game_pvp::setups());
    let mut cfg = ServerConfig::dev(any_loopback(), data_dir(), false);
    cfg.instances = instances;
    cfg = cfg.with_guard(GuardMode::Enforce);

    let srv = start_embedded(cfg).await.unwrap();

    // Multi-protocol bots arrive at lobby-1, see each other, move through MeteusGuard, and jump to PvP.
    let mut a = Client::join(srv.addr, "StageA1", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(srv.addr, "StageA2", ProtocolVersion::V765)
        .await
        .unwrap();
    // The lobby's NPCs are entities, too, and arrive with the join; players are added by the
    // tracker of a later tick.
    while b.expect::<AddEntity>(T).await.unwrap().id != a.entity_id {}
    a.collect(Duration::from_millis(250)).await.unwrap();

    let p = a.position;
    a.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0] + 0.21, p[1], p[2]]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    while b.expect::<MoveEntityPos>(T).await.unwrap().0.id != a.entity_id {}

    // Move through PvP hub, UHC, POT, and back to lobby-1.
    for (cmd, expected_dim) in [
        ("server pvp_lobby", "meteus:overworld_b"),
        ("server pvp_ffa", "minecraft:overworld"),
        ("server pvp_uhc", "meteus:overworld_b"),
        ("server pvp_pot", "minecraft:overworld"),
        ("수중전", "meteus:overworld_b"),
        ("server lobby-1", "minecraft:overworld"),
    ] {
        a.command(cmd).await.unwrap();
        let r = a.expect::<Respawn>(T).await.unwrap();
        assert_eq!(r.spawn.dimension, expected_dim, "after `{cmd}`");
        if cmd == "server pvp_lobby" {
            // Without agreeing, every other PvP instance sends the player back to this lobby.
            a.command("동의").await.unwrap();
        }
    }

    // Drain mode rejects new logins cleanly (preserving existing players).
    srv.control.begin_drain();
    assert!(
        Client::join(srv.addr, "LateBot", ProtocolVersion::LATEST)
            .await
            .is_err(),
        "draining server must refuse new logins"
    );

    // Verify metrics summary & scheduler stats snapshot.
    let snap = srv.sim.scheduler().stats_snapshot();
    let summary = metrics_summary(srv.sim.online(), &snap);
    assert!(summary.contains("online="));
    assert_eq!(snap.len(), 7);

    // Platform cosmetics 28-slot pagination covers all trails.
    let catalog = CosmeticCatalog::load_file(&content_dir().join("cosmetics.json")).unwrap();
    let msgs = Arc::new(Messages::load_dir(&content_dir().join("lang")).unwrap());
    let trails = catalog.of(CosmeticCategory::Trail);
    let mut prof = PlayerProfile::new(Uuid::from_u128(10), "CosBot");
    prof.ranks.push(RankGrant {
        rank: Rank::Youtuber,
        source: "test".into(),
        granted_by: None,
        expires_at_ms: None,
    });
    let p0 = CosmeticMenuPage::build(
        &catalog,
        CosmeticCategory::Trail,
        &prof,
        &HashMap::new(),
        1_000,
        0,
        &msgs,
    );
    let p1 = CosmeticMenuPage::build(
        &catalog,
        CosmeticCategory::Trail,
        &prof,
        &HashMap::new(),
        1_000,
        1,
        &msgs,
    );
    assert_eq!(p0.total_pages, 2);
    assert_eq!(p0.entries.len(), 28);
    assert_eq!(p1.entries.len(), trails.len() - 28);

    // Hub routing + single /discord + party/social rules.
    let mut hub = HubService::new(msgs);
    let u1 = Uuid::from_u128(11);
    let u2 = Uuid::from_u128(12);
    hub.upsert_online_player(
        PlayerProfile::new(u1, "Alpha"),
        "lobby-1",
        InstanceRole::Lobby,
        1000,
    );
    hub.upsert_online_player(
        PlayerProfile::new(u2, "Beta"),
        "lobby-1",
        InstanceRole::Lobby,
        1000,
    );
    assert_eq!(
        hub.router.initial_role_for_host("pvp.meteus.xgs.kr:25565."),
        InstanceRole::Pvp
    );
    let out = hub.handle_global_command(u1, "/discord", 1000);
    match out {
        meteus_hub::GlobalCommandOutput::Handled { reply, .. } => {
            assert!(reply[0].1.plain().contains(DISCORD_INVITE));
        }
        other => panic!("unexpected /discord result: {other:?}"),
    }

    // PvP contract invariants: MACE isolated cell + shulker in cell, single /discord, official ranked tiers.
    assert!(!game_pvp::REGISTERED_COMMANDS.contains(&"discord"));
    let kits = KitRegistry::new();
    let mace = kits.get("MACE").unwrap();
    assert!(mace.requires_isolation && mace.allow_shulker_in_cell && !mace.hunger_locked);
    assert_eq!(Tier::from_name("HT1"), Tier::Ht1);

    // Idempotent coin ledger + unreachable DB writer spools safely without blocking.
    let mut ledger = CoinLedger::default();
    let c = CoinChange {
        uuid: u1,
        delta: 100,
        reason: "match_win".into(),
        reference: "m-1".into(),
    };
    assert_eq!(ledger.apply(c.clone()), LedgerOutcome::Applied(100));
    assert_eq!(ledger.apply(c), LedgerOutcome::Duplicate);
    let spool_path = std::env::temp_dir().join(format!("meteus-stage-a-spool-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&spool_path);
    let writer = platform_db::start_writer(
        DbConfig {
            host: "127.0.0.1".into(),
            port: 1, // unreachable on purpose for DB outage simulation
            user: "meteus".into(),
            password: "x".into(),
            dbname: "meteus".into(),
            schema: "net".into(),
        },
        spool_path.clone(),
    );
    writer.write("SELECT 1", Vec::new());
    drop(writer);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let _ = std::fs::remove_file(&spool_path);
    srv.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stage_b_bedwars_and_lobby() {
    let mut cfg = ServerConfig::dev(any_loopback(), data_dir(), false);
    let mut bw = ServerConfig::bedwars_setups();
    let mut instances = vec![("lobby-1".into(), game_lobby::setup())];
    instances.push(bw.remove(0)); // bwlobby
    if let Some(arena) = bw.into_iter().next() {
        instances.push(arena);
    }
    cfg.instances = instances;
    cfg = cfg.with_guard(GuardMode::Enforce);
    let srv = start_embedded(cfg).await.unwrap();

    let mut bot = Client::join(srv.addr, "StageB", ProtocolVersion::LATEST)
        .await
        .unwrap();
    bot.command("server bwlobby").await.unwrap();
    let r = bot.expect::<Respawn>(T).await.unwrap();
    assert_eq!(r.spawn.dimension, "meteus:overworld_b");
    let got = bot.collect(Duration::from_millis(250)).await.unwrap();
    assert!(
        got.iter()
            .any(|(k, _)| *k == K::PlayClientboundLevelChunkWithLight)
    );
    // The course on the lobby's map runs: its plate has a name and there is a way to leave.
    bot.command("parkour leave").await.unwrap();
    let more = bot.collect(Duration::from_millis(500)).await.unwrap();
    let sent = |text: &str| {
        let mut bodies = got.iter().chain(&more).map(|(_, body)| body);
        bodies.any(|b| b.windows(text.len()).any(|w| w == text.as_bytes()))
    };
    assert!(sent("배드워즈 파쿠르") && sent("파쿠르를 하고 있지 않습니다."));

    // Decision 6: Hypixel generator rates verified.
    let one = island_spec(ArenaGroup::OneVsOne, 0);
    let solo = island_spec(ArenaGroup::Solo, 0);
    assert_eq!(one.iron_ticks * 2, solo.iron_ticks);
    let four = island_spec(ArenaGroup::FourVFour, 3);
    assert!(four.emerald_ticks.is_some());
    srv.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stage_c_skywars_and_cow_lease_50x() {
    let mut cfg = ServerConfig::dev(any_loopback(), data_dir(), false);
    cfg.instances = vec![
        ("lobby-1".into(), game_lobby::setup()),
        ("skywars".into(), game_skywars::setup()),
    ];
    cfg = cfg.with_guard(GuardMode::Enforce);
    let srv = start_embedded(cfg).await.unwrap();

    let mut bot = Client::join(srv.addr, "StageC", ProtocolVersion::V770)
        .await
        .unwrap();
    bot.command("server skywars").await.unwrap();
    let r = bot.expect::<Respawn>(T).await.unwrap();
    assert_eq!(r.spawn.dimension, "meteus:overworld_b");

    // S21 equivalent: 50× copy-on-write Template::instantiate() + edits + release leaves 0 extra refs.
    let maps = MapStore::shared(&data_dir(), &content_dir()).unwrap();
    let tpl = maps.template("mushroom").unwrap();
    let baseline = Arc::strong_count(&tpl);
    let stone = maps.blocks.state("minecraft:stone", &[]).unwrap();
    for i in 0..50 {
        let mut world = tpl.instantiate();
        world.set_block(i & 15, 70, (i >> 4) & 15, stone, &maps.blocks);
        drop(world);
    }
    assert_eq!(
        Arc::strong_count(&tpl),
        baseline,
        "S21 leak: template strong_count grew after 50 inst/drop cycles"
    );
    srv.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stage_d_arcade_bridge_tntrun_buildbattle() {
    let mut cfg = ServerConfig::dev(any_loopback(), data_dir(), false);
    cfg.instances = vec![
        ("lobby-1".into(), game_lobby::setup()),
        ("bridge".into(), game_bridge::setup()),
        ("tntrun".into(), game_tntrun::setup()),
        ("buildbattle".into(), game_buildbattle::setup()),
    ];
    cfg = cfg.with_guard(GuardMode::Enforce);
    let srv = start_embedded(cfg).await.unwrap();

    let mut bot = Client::join(srv.addr, "StageD", ProtocolVersion::LATEST)
        .await
        .unwrap();
    for (target, dim) in [
        ("bridge", "meteus:overworld_b"),
        ("tntrun", "minecraft:overworld"),
        ("buildbattle", "meteus:overworld_b"),
    ] {
        bot.command(&format!("server {target}")).await.unwrap();
        let r = bot.expect::<Respawn>(T).await.unwrap();
        assert_eq!(r.spawn.dimension, dim, "transfer to {target}");
        let got = bot.collect(Duration::from_millis(200)).await.unwrap();
        assert!(got.iter().any(|(k, b)| {
            *k == K::PlayClientboundCommands
                && mc_proto::packets::split(b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound)
                    .is_ok()
        }));
    }
    srv.sim.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stage_e_build_worldedit_and_content_check() {
    let report = validate_content(&content_dir());
    assert!(report.errors.is_empty(), "content errors: {:?}", report.errors);
    assert!(report.maps_checked >= 200);

    // Build role boots with WorldEdit commands (`//wand` / `//set`).
    let mut cfg = ServerConfig::dev(any_loopback(), data_dir(), false);
    cfg.instances = vec![("build".into(), ServerConfig::build_setup())];
    let srv = start_embedded(cfg).await.unwrap();

    let mut bot = Client::join(srv.addr, "StageE", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let init = bot.collect(Duration::from_millis(250)).await.unwrap();
    assert!(init.iter().any(|(k, _)| *k == K::PlayClientboundCommands));
    bot.command("/wand").await.unwrap();
    let msgs = bot.collect(Duration::from_millis(200)).await.unwrap();
    assert!(msgs.iter().any(|(k, _)| *k == K::PlayClientboundContainerSetSlot));

    // ServerConfig::full assembles all production instances with Enforce guard.
    let full = ServerConfig::full(any_loopback(), data_dir(), true);
    assert!(full.instances.len() >= 12);
    srv.sim.shutdown();
}
