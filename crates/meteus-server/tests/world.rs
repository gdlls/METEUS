//! P4: world rules end to end: block drops from loot tables, buckets, flowing water, lava
//! meeting water, fire from flint and steel and what it does to a player.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::ids::PacketKind as K;
use mc_proto::packets::inventory::*;
use mc_proto::packets::play::*;
use mc_types::BlockPos;
use meteus_server::ServerConfig;
use meteus_sim::hooks::Setup;
use meteus_sim::profile::SimProfile;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

async fn start() -> SocketAddr {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    common::start(ServerConfig::dev(addr, data, false)).await;
    addr
}

fn random_tick_init(instance: &mut meteus_sim::instance::Instance) {
    let leaves = instance
        .block_table()
        .state(
            "minecraft:oak_leaves",
            &[
                ("distance".into(), "7".into()),
                ("persistent".into(), "false".into()),
                ("waterlogged".into(), "false".into()),
            ],
        )
        .unwrap();
    let lava = instance
        .block_table()
        .state("minecraft:lava", &[("level".into(), "0".into())])
        .unwrap();
    let stone = instance.block_table().state("minecraft:stone", &[]).unwrap();
    let wet_leaves = instance
        .block_table()
        .state(
            "minecraft:oak_leaves",
            &[
                ("distance".into(), "7".into()),
                ("persistent".into(), "false".into()),
                ("waterlogged".into(), "true".into()),
            ],
        )
        .unwrap();
    for x in 0..16 {
        for z in 0..16 {
            instance.place(BlockPos::new(x, 70, z), leaves);
            instance.place(BlockPos::new(x, 73, z), stone);
            instance.place(BlockPos::new(x, 74, z), wet_leaves);
            // A lava/stone checkerboard has sturdy surfaces, but nothing ignitable.
            // Lava must never create fire here merely because stone supports fire.
            instance.place(
                BlockPos::new(x, 90, z),
                if (x + z) % 2 == 0 { lava } else { stone },
            );
        }
    }
}

async fn start_random_ticks() -> SocketAddr {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let mut setup = Setup::dev();
    setup.profile = SimProfile::uhc();
    setup.profile.default_game_mode = 1;
    setup.init = random_tick_init;
    config.instances = vec![("random-ticks".into(), setup)];
    common::start(config).await;
    addr
}

fn state(name: &str, props: &[(&str, &str)]) -> i32 {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let t = mc_data::blocks::BlockTable::load(&data).unwrap();
    let p: Vec<(String, String)> = props
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    t.state(name, &p).unwrap().0 as i32
}

/// `/give`, then selects the hotbar slot it went into.
async fn give(c: &mut Client, what: &str) {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let ids = mc_data::VersionData::load(&data, c.version.number()).unwrap();
    let item_name = what.split_ascii_whitespace().next().expect("give item argument");
    let name = if item_name.contains(':') {
        item_name.to_owned()
    } else {
        format!("minecraft:{item_name}")
    };
    let wanted = ids.static_id("minecraft:item", &name).unwrap();
    let version = c.version;
    c.command(&format!("give {what}")).await.unwrap();
    // Pickups and older commands may have queued other slot updates. Wait for the
    // requested item id, rather than selecting whichever hotbar stack arrives first.
    let slot = tokio::time::timeout(T, async {
        loop {
            let (kind, body) = c.recv().await.unwrap();
            if kind != K::PlayClientboundContainerSetSlot {
                continue;
            }
            let mut r = mc_proto::buf::Reader::new(&body);
            r.varint().unwrap(); // packet id
            let container = if version >= ProtocolVersion::V768 {
                r.varint().unwrap()
            } else {
                r.i8().unwrap() as i32
            };
            r.varint().unwrap(); // state id
            let slot = r.i16().unwrap();
            if container != 0 || !(36..=44).contains(&slot) {
                continue;
            }
            let present = if version == ProtocolVersion::V765 {
                r.bool().unwrap()
            } else {
                r.varint().unwrap() > 0
            };
            if present && r.varint().unwrap() == wanted {
                break slot;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("/give {what}: requested item did not arrive in a hotbar slot"));
    c.send(&SetCarriedItemIn(slot - 36)).await.unwrap();
}

async fn click(c: &mut Client, pos: BlockPos, seq: i32) {
    c.send(&UseItemOn {
        hand: 0,
        pos,
        face: 1,
        cursor: [0.5, 1.0, 0.5],
        inside: false,
        world_border_hit: false,
        sequence: seq,
    })
    .await
    .unwrap();
}

async fn look(c: &mut Client, pos: [f64; 3], pitch: f32) {
    look_yaw(c, pos, 0.0, pitch).await;
}

async fn look_yaw(c: &mut Client, pos: [f64; 3], yaw: f32, pitch: f32) {
    c.send(&MovePlayerPosRot(MovePlayer {
        pos: Some(pos),
        rot: Some((yaw, pitch)),
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
}

async fn use_item(c: &mut Client, seq: i32) {
    use_item_rot(c, seq, 0.0, 90.0).await;
}

async fn use_item_rot(c: &mut Client, seq: i32, yaw: f32, pitch: f32) {
    c.send(&UseItem {
        hand: 0,
        sequence: seq,
        yaw,
        pitch,
    })
    .await
    .unwrap();
}

/// Every single block change seen within `d`: (pos, state).
async fn changes(c: &mut Client, d: Duration) -> Vec<(BlockPos, i32)> {
    block_changes(&c.collect(d).await.unwrap())
}

fn block_changes(packets: &[(K, Vec<u8>)]) -> Vec<(BlockPos, i32)> {
    let mut out = Vec::new();
    for (k, pl) in packets {
        if *k == K::PlayClientboundBlockUpdate {
            let mut r = mc_proto::buf::Reader::new(pl);
            let _ = r.varint();
            if let Ok(u) = <BlockUpdate as mc_proto::packets::Packet>::read(&mut r, ProtocolVersion::LATEST) {
                out.push((u.pos, u.state));
            }
        } else if *k == K::PlayClientboundSectionBlocksUpdate {
            let mut r = mc_proto::buf::Reader::new(pl);
            let _ = r.varint();
            if let Ok(u) =
                <SectionBlocksUpdate as mc_proto::packets::Packet>::read(&mut r, ProtocolVersion::LATEST)
            {
                let [sx, sy, sz] = u.section;
                for (packed, s) in u.blocks {
                    let (lx, lz, ly) = ((packed >> 8) & 0xF, (packed >> 4) & 0xF, packed & 0xF);
                    out.push((
                        BlockPos::new(sx * 16 + lx as i32, sy * 16 + ly as i32, sz * 16 + lz as i32),
                        s,
                    ));
                }
            }
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn drops_buckets_fluids_and_fire() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkWorld", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    a.command("gamemode survival").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();

    // Stone mined with a pickaxe drops cobblestone (an item entity appears).
    give(&mut a, "stone 1").await;
    click(&mut a, BlockPos::new(x + 2, y - 1, z), 1).await;
    a.collect(Duration::from_millis(200)).await.unwrap();
    give(&mut a, "diamond_pickaxe").await;
    let stone = BlockPos::new(x + 2, y, z);
    for (action, seq) in [(DigAction::StartDestroy, 2), (DigAction::StopDestroy, 3)] {
        a.send(&PlayerActionIn {
            action,
            pos: stone,
            face: 1,
            sequence: seq,
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    let item = a.expect::<AddEntity>(T).await.unwrap();
    assert!(item.velocity[1] > 0.0, "popResource hop");

    // A water bucket emptied straight down at a spot 3 blocks west: the source, then
    // flowing water around it a few ticks later.
    let spot = [p[0] - 3.0, p[1], p[2]];
    // Leave the movement rotation horizontal: the `use_item` packet's own 90-degree pitch
    // is authoritative for this ray cast (vanilla `handleUseItem`).
    look(&mut a, spot, 0.0).await;
    give(&mut a, "water_bucket").await;
    use_item(&mut a, 4).await;
    let water = state("minecraft:water", &[("level", "0")]);
    let seen = changes(&mut a, Duration::from_millis(1500)).await;
    let feet = BlockPos::new(x - 3, y, z);
    assert!(seen.contains(&(feet, water)), "water source placed: {seen:?}");
    assert!(
        seen.iter()
            .any(|(q, s)| *q != feet && *s == state("minecraft:water", &[("level", "1")])),
        "water flows to the sides"
    );

    // The empty bucket picks the source back up; the flow then dries out.
    use_item(&mut a, 5).await;
    let seen = changes(&mut a, Duration::from_millis(1500)).await;
    assert!(seen.contains(&(feet, 0)), "source picked up");

    // Water back at the spot, then lava poured next to it from two blocks east (aimed at
    // the top of the floor block west of the start): obsidian or cobblestone forms.
    use_item(&mut a, 6).await; // the bucket is a water bucket again
    a.collect(Duration::from_millis(400)).await.unwrap();
    let from = [x as f64 + 1.5, p[1], z as f64 + 0.5];
    let pitch = (1.62f64 / 2.0).atan().to_degrees() as f32;
    look_yaw(&mut a, from, 90.0, pitch).await;
    give(&mut a, "lava_bucket").await;
    use_item_rot(&mut a, 7, 90.0, pitch).await;
    let seen = changes(&mut a, Duration::from_millis(2500)).await;
    let (obsidian, cobble) = (
        state("minecraft:obsidian", &[]),
        state("minecraft:cobblestone", &[]),
    );
    assert!(
        seen.iter().any(|(_, s)| *s == obsidian || *s == cobble),
        "lava meets water: {seen:?}"
    );

    // Fire lit on the floor 2 blocks south hurts the player who steps into it.
    give(&mut a, "flint_and_steel").await;
    let floor = BlockPos::new(x, y - 1, z + 2);
    click(&mut a, floor, 8).await;
    let seen = changes(&mut a, Duration::from_millis(400)).await;
    let fire = BlockPos::new(x, y, z + 2);
    assert!(
        seen.iter().any(|(q, s)| *q == fire && *s != 0),
        "fire placed: {seen:?}"
    );
    look(&mut a, [fire.x as f64 + 0.5, y as f64, fire.z as f64 + 0.5], 0.0).await;
    let mut hp = 20.0;
    for _ in 0..8 {
        hp = a.expect::<SetHealth>(T).await.unwrap().health;
        if hp < 20.0 {
            break;
        }
    }
    assert!(hp < 20.0, "standing in fire hurts");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chests_pair_supports_break_and_creative_doors() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkBuild", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    a.command("gamemode creative").await.unwrap();
    // Look south: chests face north (toward the player).
    look(&mut a, p, 0.0).await;
    a.collect(Duration::from_millis(200)).await.unwrap();

    // Two chests side by side pair up: the new one right, the old one left.
    give(&mut a, "chest").await;
    click(&mut a, BlockPos::new(x - 1, y - 1, z + 2), 1).await;
    a.collect(Duration::from_millis(200)).await.unwrap();
    click(&mut a, BlockPos::new(x, y - 1, z + 2), 2).await;
    let seen = changes(&mut a, Duration::from_millis(400)).await;
    let chest = |ty: &str| {
        state(
            "minecraft:chest",
            &[("facing", "north"), ("type", ty), ("waterlogged", "false")],
        )
    };
    assert!(
        seen.contains(&(BlockPos::new(x, y, z + 2), chest("right"))),
        "{seen:?}"
    );
    assert!(
        seen.contains(&(BlockPos::new(x - 1, y, z + 2), chest("left"))),
        "{seen:?}"
    );

    // A torch on a stone block pops off (with its item) when the stone goes.
    give(&mut a, "stone").await;
    let stone = BlockPos::new(x + 2, y, z);
    click(&mut a, BlockPos::new(x + 2, y - 1, z), 3).await;
    a.collect(Duration::from_millis(200)).await.unwrap();
    give(&mut a, "torch").await;
    click(&mut a, stone, 4).await;
    let seen = changes(&mut a, Duration::from_millis(300)).await;
    let torch = BlockPos::new(x + 2, y + 1, z);
    assert!(seen.contains(&(torch, state("minecraft:torch", &[]))), "{seen:?}");
    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: stone,
        face: 1,
        sequence: 5,
    })
    .await
    .unwrap();
    let mut item = false;
    let mut gone = false;
    for (k, pl) in a.collect(Duration::from_millis(600)).await.unwrap() {
        if k == K::PlayClientboundAddEntity {
            item = true;
        }
        if k == K::PlayClientboundSectionBlocksUpdate || k == K::PlayClientboundBlockUpdate {
            gone |= !pl.is_empty();
        }
    }
    assert!(item && gone, "the torch dropped (item {item}, updates {gone})");

    // A door broken from the top in creative leaves nothing: both halves, no item.
    // Leave a different item's update pending to exercise item-specific selection.
    a.command("give torch").await.unwrap();
    give(&mut a, "oak_door").await;
    click(&mut a, BlockPos::new(x - 2, y - 1, z), 6).await;
    let placed = changes(&mut a, Duration::from_millis(300)).await;
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let blocks = mc_data::blocks::BlockTable::load(&data).unwrap();
    for pos in [BlockPos::new(x - 2, y, z), BlockPos::new(x - 2, y + 1, z)] {
        assert!(
            placed.iter().any(|(at, state)| *at == pos
                && blocks.block_of(mc_data::blocks::BlockState(*state as u16)).name == "minecraft:oak_door"),
            "door placement missing at {pos:?}: {placed:?}"
        );
    }
    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: BlockPos::new(x - 2, y + 1, z),
        face: 1,
        sequence: 7,
    })
    .await
    .unwrap();
    let got = a.collect(Duration::from_millis(1200)).await.unwrap();
    assert!(
        !got.iter().any(|(k, _)| *k == K::PlayClientboundAddEntity),
        "no door item in creative"
    );
    let mut seen = Vec::new();
    for (k, pl) in &got {
        if *k == K::PlayClientboundBlockUpdate {
            let mut r = mc_proto::buf::Reader::new(pl);
            let _ = r.varint();
            if let Ok(u) = <BlockUpdate as mc_proto::packets::Packet>::read(&mut r, ProtocolVersion::LATEST) {
                seen.push((u.pos, u.state));
            }
        } else if *k == K::PlayClientboundSectionBlocksUpdate {
            let mut r = mc_proto::buf::Reader::new(pl);
            let _ = r.varint();
            if let Ok(u) =
                <SectionBlocksUpdate as mc_proto::packets::Packet>::read(&mut r, ProtocolVersion::LATEST)
            {
                let [sx, sy, sz] = u.section;
                for (packed, s) in u.blocks {
                    let (lx, lz, ly) = ((packed >> 8) & 0xF, (packed >> 4) & 0xF, packed & 0xF);
                    seen.push((
                        BlockPos::new(sx * 16 + lx as i32, sy * 16 + ly as i32, sz * 16 + lz as i32),
                        s,
                    ));
                }
            }
        }
    }
    assert!(
        seen.contains(&(BlockPos::new(x - 2, y, z), 0)),
        "lower half gone: {seen:?}"
    );
    assert!(
        seen.contains(&(BlockPos::new(x - 2, y + 1, z), 0)),
        "upper half gone: {seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn placed_sign_opens_editor_and_broadcasts_submitted_text() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkSign", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    a.command("gamemode creative").await.unwrap();
    look(&mut a, p, 0.0).await;
    a.collect(Duration::from_millis(200)).await.unwrap();

    give(&mut a, "oak_sign").await;
    let pos = BlockPos::new(x + 2, y, z);
    click(&mut a, BlockPos::new(x + 2, y - 1, z), 1).await;
    let editor = a.expect::<OpenSignEditor>(T).await.unwrap();
    assert_eq!(editor.pos, pos);

    // Another player must not steal an editor that is still open or forge its submission.
    let mut other = Client::join(addr, "TkSignOther", ProtocolVersion::LATEST)
        .await
        .unwrap();
    other.collect(Duration::from_millis(400)).await.unwrap();
    other.command("gamemode creative").await.unwrap();
    other.collect(Duration::from_millis(200)).await.unwrap();
    click(&mut other, pos, 2).await;
    let attempts = other.collect(Duration::from_millis(250)).await.unwrap();
    assert!(
        !attempts
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundOpenSignEditor)
    );
    other
        .send(&SignUpdate {
            pos,
            front: editor.front,
            lines: std::array::from_fn(|_| "forged".to_owned()),
        })
        .await
        .unwrap();
    let attempts = a.collect(Duration::from_millis(250)).await.unwrap();
    assert!(
        !attempts
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundBlockEntityData)
    );

    let lines = [
        "METEUS".to_owned(),
        "Rust server".to_owned(),
        "line three".to_owned(),
        "done".to_owned(),
    ];
    a.send(&SignUpdate {
        pos,
        front: editor.front,
        lines: lines.clone(),
    })
    .await
    .unwrap();
    let update = a.expect::<BlockEntityData>(T).await.unwrap();
    assert_eq!(update.pos, pos);
    let side = if editor.front { "front_text" } else { "back_text" };
    let seen: Vec<&str> = update
        .data
        .get_compound(side)
        .unwrap()
        .get_list("messages")
        .unwrap()
        .strings()
        .collect();
    assert_eq!(seen, lines.iter().map(String::as_str).collect::<Vec<_>>());

    give(&mut a, "blue_dye").await;
    click(&mut a, pos, 3).await;
    let update = a.expect::<BlockEntityData>(T).await.unwrap();
    assert_eq!(
        update.data.get_compound(side).unwrap().get_str("color"),
        Some("blue")
    );
    give(&mut a, "glow_ink_sac").await;
    click(&mut a, pos, 4).await;
    let update = a.expect::<BlockEntityData>(T).await.unwrap();
    assert_eq!(
        update
            .data
            .get_compound(side)
            .unwrap()
            .get_i32("has_glowing_text"),
        Some(1)
    );
    give(&mut a, "honeycomb").await;
    click(&mut a, pos, 5).await;
    let update = a.expect::<BlockEntityData>(T).await.unwrap();
    assert_eq!(update.data.get_i32("is_waxed"), Some(1));
    click(&mut a, pos, 6).await;
    assert!(
        !a.collect(Duration::from_millis(250))
            .await
            .unwrap()
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundOpenSignEditor)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scaffolding_tracks_support_distance_and_collapses() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkScaffold", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    give(&mut a, "scaffolding").await;

    let root = BlockPos::new(x + 3, y, z);
    let side = BlockPos::new(x + 4, y, z);
    click(&mut a, BlockPos::new(root.x, y - 1, z), 1).await;
    a.collect(Duration::from_millis(250)).await.unwrap();
    a.send(&UseItemOn {
        hand: 0,
        pos: root,
        face: 5,
        cursor: [1.0, 0.5, 0.5],
        inside: false,
        world_border_hit: false,
        sequence: 2,
    })
    .await
    .unwrap();
    let seen = changes(&mut a, Duration::from_millis(500)).await;
    assert!(
        seen.contains(&(
            side,
            state(
                "minecraft:scaffolding",
                &[("bottom", "true"), ("distance", "1"), ("waterlogged", "false")],
            ),
        )),
        "horizontal scaffold distance: {seen:?}"
    );

    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: BlockPos::new(root.x, y - 1, z),
        face: 1,
        sequence: 3,
    })
    .await
    .unwrap();
    let seen = changes(&mut a, Duration::from_millis(900)).await;
    assert!(seen.contains(&(root, 0)), "root collapses: {seen:?}");
    assert!(
        seen.contains(&(side, 0)),
        "unsupported extension collapses: {seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rails_and_redstone_recompute_connections() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkConnections", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();

    // Build one known platform first so pre-existing lobby decorations cannot affect the
    // connection test.
    give(&mut a, "stone").await;
    let root_stone = BlockPos::new(x + 2, y, z + 2);
    click(&mut a, BlockPos::new(root_stone.x, y - 1, root_stone.z), 1).await;
    for (pos, face, seq) in [
        (root_stone, 5, 2),
        (BlockPos::new(x + 3, y, z + 2), 3, 3),
        (root_stone, 4, 4),
        (BlockPos::new(x + 1, y, z + 2), 4, 5),
        (BlockPos::new(x, y, z + 2), 3, 6),
    ] {
        a.send(&UseItemOn {
            hand: 0,
            pos,
            face,
            cursor: [0.5, 0.5, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        })
        .await
        .unwrap();
    }
    a.collect(Duration::from_millis(400)).await.unwrap();

    give(&mut a, "rail").await;
    let corner = BlockPos::new(x + 3, y + 1, z + 2);
    click(&mut a, root_stone, 7).await;
    click(&mut a, BlockPos::new(x + 3, y, z + 2), 8).await;
    click(&mut a, BlockPos::new(x + 3, y, z + 3), 9).await;
    let seen = changes(&mut a, Duration::from_millis(700)).await;
    assert!(
        seen.contains(&(
            corner,
            state(
                "minecraft:rail",
                &[("shape", "south_west"), ("waterlogged", "false")]
            ),
        )),
        "rail corner: {seen:?}"
    );

    give(&mut a, "redstone").await;
    let wire_east = BlockPos::new(x + 1, y + 1, z + 2);
    let wire_corner = BlockPos::new(x, y + 1, z + 2);
    let wire_south = BlockPos::new(x, y + 1, z + 3);
    click(&mut a, BlockPos::new(wire_east.x, y, wire_east.z), 10).await;
    click(&mut a, BlockPos::new(wire_corner.x, y, wire_corner.z), 11).await;
    click(&mut a, BlockPos::new(wire_south.x, y, wire_south.z), 12).await;
    let seen = changes(&mut a, Duration::from_millis(700)).await;
    assert!(
        seen.contains(&(
            wire_corner,
            state(
                "minecraft:redstone_wire",
                &[
                    ("east", "side"),
                    ("north", "none"),
                    ("power", "0"),
                    ("south", "side"),
                    ("west", "none"),
                ],
            ),
        )),
        "redstone corner: {seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn uhc_random_ticks_decay_unpersistent_leaves() {
    let addr = start_random_ticks().await;
    let mut a = Client::join(addr, "TkRandom", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let packets = a.collect(Duration::from_secs(5)).await.unwrap();
    let seen = block_changes(&packets);
    assert!(
        seen.iter().any(|(pos, state)| pos.y == 70 && *state == 0),
        "a full random-ticking leaf layer should start decaying: {seen:?}"
    );
    let water = state("minecraft:water", &[("level", "0")]);
    assert!(
        seen.iter().any(|(pos, state)| pos.y == 74 && *state == water),
        "waterlogged leaves must leave source water after decay"
    );
    assert!(
        !packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundLevelEvent {
                return false;
            }
            let (_, reader) = mc_proto::packets::split(
                body,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            let event = mc_proto::packets::decode::<LevelEvent>(reader, a.version).unwrap();
            event.event == 2001 && [70, 74].contains(&event.pos.y)
        }),
        "natural leaf decay must not send player break particles or sounds"
    );
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let blocks = mc_data::blocks::BlockTable::load(&data).unwrap();
    assert!(
        !seen.iter().any(|(pos, state)| {
            (91..=93).contains(&pos.y)
                && blocks.block_of(mc_data::blocks::BlockState(*state as u16)).name == "minecraft:fire"
        }),
        "lava must not ignite nonflammable stone"
    );
}
