//! P8 integration matrix: verifies every client protocol (1.20.4–26.4.1) end-to-end
//! across handshake, login, configuration, chunks, movement, chat, instance transfer, fallback
//! items (`diamond_spear`, `mace`), fallback blocks, UI dialogs/menus, NPC kinds, and player heads.

mod common;

use mc_data::blocks::BlockTable;
use mc_data::via::ViaBackwards;
use mc_proto::ids::PacketKind as K;
use mc_proto::packets::play::*;
use mc_proto::{Direction, ProtocolVersion, State};
use mc_text::Component;
use meteus_server::ServerConfig;
use meteus_testkit::Client;
use platform_ui::menus::{MenuPresentation, presentation_for};
use platform_ui::npc::{NpcEntityKind, npc_entity_kind};
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap()
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn decode_slot_update(body: &[u8], v: ProtocolVersion) -> Option<(i16, i32, i32)> {
    let (_, mut r) = mc_proto::packets::split(body, v, State::Play, Direction::Clientbound).ok()?;
    let _cid = if v >= ProtocolVersion::V768 {
        r.varint().ok()?
    } else {
        r.i8().ok()? as i32
    };
    let _state_id = r.varint().ok()?;
    let slot = r.i16().ok()?;
    if v >= ProtocolVersion::V766 {
        let count = r.varint().ok()?;
        if count <= 0 {
            return None;
        }
        let id = r.varint().ok()?;
        Some((slot, id, count))
    } else {
        let present = r.bool().ok()?;
        if !present {
            return None;
        }
        let id = r.varint().ok()?;
        let count = r.i8().ok()? as i32;
        Some((slot, id, count))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn all_protocols_matrix() {
    let addr = free_addr();
    let cfg = ServerConfig::dev(addr, data_dir(), false).with_guard(meteus_guard::GuardMode::Enforce);
    common::start(cfg).await;

    let mut peer = Client::join(addr, "MatPeer", ProtocolVersion::LATEST)
        .await
        .unwrap();
    peer.collect(Duration::from_millis(250)).await.unwrap();

    for v in ProtocolVersion::ALL {
        let name = format!("Mat{}", v.number());
        let mut c = Client::join(addr, &name, v)
            .await
            .unwrap_or_else(|e| panic!("join failed on {v:?}: {e}"));

        let initial = c.collect(Duration::from_millis(250)).await.unwrap();
        assert!(
            initial.iter().any(|(k, _)| *k == K::PlayClientboundCommands),
            "{v:?}: missing Commands packet"
        );
        assert!(
            initial
                .iter()
                .any(|(k, _)| *k == K::PlayClientboundContainerSetContent),
            "{v:?}: missing initial ContainerSetContent"
        );
        assert!(
            initial
                .iter()
                .any(|(k, _)| *k == K::PlayClientboundLevelChunkWithLight),
            "{v:?}: missing chunk packet"
        );

        let spawn = peer.expect::<AddEntity>(T).await.unwrap();
        assert_eq!(spawn.id, c.entity_id, "{v:?}: peer entity id mismatch");

        // Movement replicates cleanly through MeteusGuard onto the newest peer.
        let p = c.position;
        c.send(&MovePlayerPos(MovePlayer {
            pos: Some([p[0] + 0.21, p[1], p[2]]),
            rot: None,
            on_ground: true,
            horizontal_collision: false,
        }))
        .await
        .unwrap();
        let mv = peer.expect::<MoveEntityPos>(T).await.unwrap();
        assert_eq!(mv.0.id, c.entity_id, "{v:?}: movement not replicated");

        // Chat broadcast works across protocols.
        let needle = format!("mat-{}", v.number());
        c.send(&Chat {
            message: needle.clone(),
            timestamp: 0,
            salt: 0,
            signature: None,
            last_seen_offset: 0,
            last_seen_acknowledged: [0; 3],
            checksum: 0,
        })
        .await
        .unwrap();
        let peer_pkts = peer.collect(Duration::from_millis(250)).await.unwrap();
        assert!(
            peer_pkts.iter().any(|(k, b)| {
                *k == K::PlayClientboundSystemChat
                    && mc_proto::packets::split(
                        b,
                        ProtocolVersion::LATEST,
                        State::Play,
                        Direction::Clientbound,
                    )
                    .ok()
                    .and_then(|(_, r)| {
                        mc_proto::packets::decode::<SystemChat>(r, ProtocolVersion::LATEST).ok()
                    })
                    .is_some_and(|s| s.content.to_string().contains(&needle))
            }),
            "{v:?}: chat message did not reach the peer"
        );

        // A 1.21.11 item and a 1.20.5 item: no protocol may get air for them.
        for item_name in ["diamond_spear", "mace"] {
            c.command(&format!("give {item_name} 1")).await.unwrap();
            let got = c.collect(Duration::from_millis(250)).await.unwrap();
            let has_non_empty = got.iter().any(|(k, b)| {
                *k == K::PlayClientboundContainerSetSlot
                    && decode_slot_update(b, v).is_some_and(|(_, id, count)| id > 0 && count == 1)
            });
            assert!(
                has_non_empty,
                "{v:?}: expected non-empty WireStack for `{item_name}`"
            );
        }

        // Cross-instance move to lobby-2 and back.
        c.command("server lobby-2").await.unwrap();
        let r1 = c.expect::<Respawn>(T).await.unwrap();
        assert_eq!(r1.spawn.dimension, "meteus:overworld_b", "{v:?}: respawn lobby-2");
        let gone = peer.expect::<RemoveEntities>(T).await.unwrap();
        assert!(gone.0.contains(&c.entity_id), "{v:?}: entity removal on transfer");

        c.command("server lobby-1").await.unwrap();
        let r2 = c.expect::<Respawn>(T).await.unwrap();
        assert_eq!(
            r2.spawn.dimension, "minecraft:overworld",
            "{v:?}: respawn lobby-1"
        );
        let back = peer.expect::<AddEntity>(T).await.unwrap();
        assert_eq!(back.id, c.entity_id, "{v:?}: re-add entity on return");

        drop(c);
        peer.collect(Duration::from_millis(150)).await.unwrap();
    }
}

/// The server list shows every supported client its own version; others read which ones work.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_and_refusal_name_the_supported_versions() {
    use mc_proto::packets::handshake::Intent;
    use meteus_testkit::first_answer;
    let addr = common::start(ServerConfig::dev(free_addr(), data_dir(), false)).await;
    let status = async |protocol: i32| -> serde_json::Value {
        let text = first_answer(addr, protocol, Intent::Status).await.unwrap();
        serde_json::from_str(&text).unwrap()
    };
    for v in ProtocolVersion::ALL {
        assert_eq!(status(v.number()).await["version"]["protocol"], v.number());
    }
    for protocol in [47, 764, 780, 1_073_742_100] {
        let version = &status(protocol).await["version"];
        assert_eq!(version["protocol"], 779, "{protocol}");
        let name = version["name"].as_str().unwrap();
        assert!(name.contains("1.20.4") && name.contains("26.4.1"), "{name}");
        let reason = first_answer(addr, protocol, Intent::Login).await.unwrap();
        assert!(
            reason.contains("지원하지 않는 버전") && reason.contains("1.20.4 ~ 26.4.1"),
            "{protocol}: {reason}"
        );
    }
}

#[test]
fn protocol_fallbacks_and_ui_matrix() {
    let data = data_dir();
    let blocks = BlockTable::load(&data).unwrap();
    let check_blocks = [
        "minecraft:heavy_core",
        "minecraft:pale_oak_planks",
        "minecraft:copper_grate",
        "minecraft:tuff_bricks",
    ];

    for v in ProtocolVersion::ALL {
        let p = v.number();
        let remap = blocks.remap_to_with_fallbacks(&data, p).unwrap();
        for name in check_blocks {
            let sid = blocks.state(name, &[]).unwrap().0 as usize;
            assert_ne!(remap[sid], 0, "{name} remapped to air on {v:?}");
        }
        if p <= 773 {
            let via = ViaBackwards::load(&data, p).unwrap();
            assert_eq!(via.blockstates.len(), blocks.state_count());
        }

        let want_menu = if v >= ProtocolVersion::V771 {
            MenuPresentation::Dialog
        } else {
            MenuPresentation::ChestGui
        };
        assert_eq!(presentation_for(v), want_menu, "menu for {v:?}");

        let want_npc = if v >= ProtocolVersion::V773 {
            NpcEntityKind::Mannequin
        } else {
            NpcEntityKind::FakePlayer
        };
        assert_eq!(npc_entity_kind(v), want_npc, "npc for {v:?}");

        let head_nbt = Component::player_head("Alex", true, "[Alex]")
            .to_nbt(p)
            .to_string();
        if v >= ProtocolVersion::V773 {
            assert!(head_nbt.contains("object") && head_nbt.contains("Alex"));
        } else {
            assert!(head_nbt.contains("[Alex]") && !head_nbt.contains("object"));
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pvp_ui_and_underwater_matrix() {
    use mc_proto::packets::inventory::OpenScreen;

    let mut instances = vec![("lobby-1".into(), game_lobby::setup())];
    instances.extend(game_pvp::setups());
    let mut cfg = ServerConfig::dev(free_addr(), data_dir(), false);
    cfg.instances = instances;
    cfg = cfg.with_guard(meteus_guard::GuardMode::Enforce);
    let srv = meteus_server::start_embedded(cfg).await.unwrap();

    let mut peer = Client::join(srv.addr, "PvpPeer", ProtocolVersion::LATEST)
        .await
        .unwrap();
    peer.command("pvp").await.unwrap();
    let _ = peer.expect::<Respawn>(T).await.unwrap();
    peer.collect(Duration::from_millis(200)).await.unwrap();
    peer.command("동의").await.unwrap();

    for v in ProtocolVersion::ALL {
        let name = format!("PvpMat{}", v.number());
        let mut c = Client::join(srv.addr, &name, v)
            .await
            .unwrap_or_else(|e| panic!("join failed on {v:?}: {e}"));
        c.collect(Duration::from_millis(150)).await.unwrap();

        c.command("pvp").await.unwrap();
        let r_lobby = c.expect::<Respawn>(T).await.unwrap();
        // The rules gate opens its menu on every first visit; the lobby works after `/동의`.
        c.expect::<OpenScreen>(T).await.unwrap();
        c.command("동의").await.unwrap();
        c.collect(Duration::from_millis(200)).await.unwrap();

        for cmd in ["menu", "requestsettings"] {
            c.command(cmd).await.unwrap();
            let screen = c.expect::<OpenScreen>(T).await.unwrap();
            let menu_pkts = c.collect(Duration::from_millis(150)).await.unwrap();
            assert!(
                screen.container_id > 0
                    && menu_pkts
                        .iter()
                        .any(|(k, _)| *k == K::PlayClientboundContainerSetContent),
                "{v:?}: `{cmd}` missing ContainerSetContent"
            );
        }

        // Open anvil duel request input and verify live RenameItem -> ContainerSetSlot head sync.
        c.command("결투").await.unwrap();
        let anvil = c.expect::<OpenScreen>(T).await.unwrap();
        let anvil_init = c.collect(Duration::from_millis(150)).await.unwrap();
        assert!(
            anvil.container_id > 0
                && anvil_init
                    .iter()
                    .any(|(k, _)| *k == K::PlayClientboundContainerSetContent),
            "{v:?}: anvil missing initial ContainerSetContent"
        );
        c.send(&RenameItem("PvpPeer".into())).await.unwrap();
        let pkts = c.collect(Duration::from_millis(200)).await.unwrap();
        let has_slot2_head = pkts.iter().any(|(k, b)| {
            *k == K::PlayClientboundContainerSetSlot
                && decode_slot_update(b, v).is_some_and(|(slot, id, count)| slot == 2 && id > 0 && count == 1)
        });
        assert!(
            has_slot2_head,
            "{v:?}: expected slot 2 player_head update after RenameItem"
        );

        // Enter shared pvp_underwater and move cleanly under MeteusGuard Enforce.
        c.command("수중전").await.unwrap();
        let r_uw = c.expect::<Respawn>(T).await.unwrap();
        assert_ne!(
            r_uw.spawn.dimension, r_lobby.spawn.dimension,
            "{v:?}: underwater dim"
        );
        let uw_init = c.collect(Duration::from_millis(250)).await.unwrap();
        assert!(
            uw_init
                .iter()
                .any(|(k, _)| *k == K::PlayClientboundLevelChunkWithLight),
            "{v:?}: missing underwater chunks"
        );
        let p = c.position;
        c.send(&MovePlayerPos(MovePlayer {
            pos: Some([p[0] + 0.12, p[1], p[2]]),
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        }))
        .await
        .unwrap();
        let _ = c.collect(Duration::from_millis(150)).await.unwrap();

        drop(c);
        peer.collect(Duration::from_millis(100)).await.unwrap();
    }
    srv.sim.shutdown();
}
