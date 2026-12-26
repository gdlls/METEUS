//! P4: explosions end to end: TNT lit with flint and steel, end crystals, respawn anchors,
//! large fireballs; the `explode` packet in the 1.21.11 and 1.20.4 layouts.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::packets::combat::*;
use mc_proto::packets::inventory::{BlockUpdate, SetCarriedItemIn, UseItemOn};
use mc_proto::packets::play::*;
use mc_types::BlockPos;
use meteus_server::ServerConfig;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

async fn expect_removed(client: &mut Client, entity_id: i32) {
    // Explosion drops and tracking changes may remove unrelated entities first.
    tokio::time::timeout(T, async {
        loop {
            if client
                .expect::<RemoveEntities>(T)
                .await
                .unwrap()
                .0
                .contains(&entity_id)
            {
                break;
            }
        }
    })
    .await
    .expect("expected entity removed within deadline");
}

async fn start() -> SocketAddr {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    common::start(ServerConfig::dev(addr, data, false)).await;
    addr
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

/// `/give`, then selects the hotbar slot the item went into.
async fn give(c: &mut Client, what: &str) {
    use mc_proto::ids::PacketKind as K;
    fn varint(b: &[u8], at: &mut usize) -> i32 {
        let (mut v, mut shift) = (0i32, 0);
        loop {
            let x = b[*at];
            *at += 1;
            v |= ((x & 0x7F) as i32) << shift;
            if x & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    }
    c.command(&format!("give {what}")).await.unwrap();
    // Poll (a loaded host can be slow): up to 5 s for the hotbar slot update.
    let mut got = Vec::new();
    for _ in 0..50 {
        got.extend(c.collect(Duration::from_millis(100)).await.unwrap());
        if got.iter().any(|(k, _)| *k == K::PlayClientboundContainerSetSlot) {
            break;
        }
    }
    for (k, pl) in got {
        if k != K::PlayClientboundContainerSetSlot {
            continue;
        }
        // id, container, state id, slot (i16), item count.
        let mut at = 0;
        varint(&pl, &mut at);
        varint(&pl, &mut at);
        varint(&pl, &mut at);
        let slot = i16::from_be_bytes([pl[at], pl[at + 1]]);
        at += 2;
        if varint(&pl, &mut at) > 0 && (36..=44).contains(&slot) {
            select(c, slot - 36).await;
            return;
        }
    }
    panic!("/give {what}: no hotbar slot update");
}

/// Places the held block against `against` (top face); returns where it went.
async fn place(c: &mut Client, against: BlockPos, seq: i32) -> BlockPos {
    click(c, against, seq).await;
    let mut at = None;
    for _ in 0..2 {
        let u = c.expect::<BlockUpdate>(T).await.unwrap();
        if u.state != 0 {
            at = Some(u.pos);
        }
    }
    c.collect(Duration::from_millis(100)).await.unwrap();
    at.expect("block placed")
}

async fn select(c: &mut Client, slot: i16) {
    c.send(&SetCarriedItemIn(slot)).await.unwrap();
}

async fn move_to(c: &mut Client, pos: [f64; 3]) {
    c.send(&MovePlayerPos(MovePlayer {
        pos: Some(pos),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
}

async fn add_entity(c: &mut Client) -> AddEntity {
    c.expect::<AddEntity>(T).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tnt_crystals_anchors_and_fireballs() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkBoom", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkBoomWatch", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let floor_y = p[1].floor() as i32 - 1;
    let (x, z) = (p[0].floor() as i32, p[2].floor() as i32);
    // The watcher stands 8 blocks away in creative (no damage, still gets the packets).
    b.command("gamemode creative").await.unwrap();
    move_to(&mut b, [p[0] - 8.0, p[1], p[2]]).await;
    a.command("gamemode survival").await.unwrap();
    a.collect(Duration::from_millis(300)).await.unwrap();
    b.collect(Duration::from_millis(100)).await.unwrap();

    // TNT two blocks east, lit with flint and steel; A walks 4 blocks west first.
    give(&mut a, "tnt 1").await;
    click(&mut a, BlockPos::new(x + 2, floor_y, z), 1).await;
    a.collect(Duration::from_millis(200)).await.unwrap();
    give(&mut a, "flint_and_steel").await;
    click(&mut a, BlockPos::new(x + 2, floor_y + 1, z), 2).await;
    let tnt = add_entity(&mut b).await;
    move_to(&mut a, [p[0] - 4.0, p[1], p[2]]).await;
    // Since 26.4 the push comes in a packet of its own, right before the explosion.
    let push = a.expect::<AddEntityMotion>(Duration::from_secs(8)).await.unwrap();
    assert_eq!(push.id, a.entity_id);
    let ex = a.expect::<Explode>(T).await.unwrap();
    assert_eq!(ex.radius, 4.0);
    assert!(ex.block_count > 0, "the floor around the TNT breaks");
    let mut hp = 20.0;
    for _ in 0..6 {
        hp = a.expect::<SetHealth>(T).await.unwrap().health;
        if hp < 20.0 {
            break;
        }
    }
    assert!(
        hp < 20.0 && hp > 0.0,
        "explosion damage at 6.5 blocks: health {hp}"
    );
    let old = b.expect::<Explode>(T).await.unwrap();
    assert_eq!(old.radius, 4.0);
    assert_eq!(
        old.blocks.len() as i32,
        ex.block_count,
        "1.20.4 gets the destroyed blocks"
    );
    expect_removed(&mut b, tnt.id).await;

    // End crystal on obsidian, broken by a creative player: a power-6 explosion.
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(300)).await.unwrap();
    b.collect(Duration::from_millis(100)).await.unwrap();
    let ax = x - 4;
    give(&mut a, "obsidian 1").await;
    let obsidian = place(&mut a, BlockPos::new(ax, floor_y, z + 3), 3).await;
    give(&mut a, "end_crystal 1").await;
    click(&mut a, obsidian, 4).await;
    let crystal = add_entity(&mut a).await;
    let got = a.collect(Duration::from_millis(200)).await.unwrap();
    assert!(
        got.iter()
            .any(|(k, _)| *k == mc_proto::ids::PacketKind::PlayClientboundSetEntityData),
        "show_bottom = false is sent with the crystal"
    );
    a.send(&InteractEntity {
        entity_id: crystal.id,
        action: InteractAction::Attack,
        sneaking: false,
    })
    .await
    .unwrap();
    let ex = a.expect::<Explode>(T).await.unwrap();
    assert_eq!(ex.radius, 6.0);
    expect_removed(&mut a, crystal.id).await;
    b.collect(Duration::from_millis(200)).await.unwrap();

    // Respawn anchor: one glowstone charge, then an empty-hand click: power 5 with fire.
    give(&mut a, "respawn_anchor 1").await;
    let anchor = place(&mut a, BlockPos::new(ax, floor_y, z - 3), 5).await;
    give(&mut a, "glowstone 1").await;
    click(&mut a, anchor, 6).await;
    let charged = a.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!(charged.pos, anchor);
    select(&mut a, 8).await;
    click(&mut a, anchor, 7).await;
    let ex = a.expect::<Explode>(T).await.unwrap();
    assert_eq!(ex.radius, 5.0);

    // A large fireball shot straight down explodes on the ground (power 1: small particle).
    a.collect(Duration::from_millis(200)).await.unwrap();
    b.collect(Duration::from_millis(100)).await.unwrap();
    a.send(&MovePlayerRot(MovePlayer {
        pos: None,
        rot: Some((0.0, 90.0)),
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    a.command("devfireball").await.unwrap();
    // Items dropped by the earlier blasts may spawn first: wait for the fireball itself.
    let fireball = {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        mc_data::VersionData::load(&data, ProtocolVersion::V765.number())
            .unwrap()
            .static_id("minecraft:entity_type", "minecraft:fireball")
            .unwrap()
    };
    let fb = loop {
        let e = add_entity(&mut b).await;
        if e.entity_type == fireball {
            break e;
        }
    };
    let ex = a.expect::<Explode>(T).await.unwrap();
    assert_eq!(ex.radius, 1.0);
    expect_removed(&mut b, fb.id).await;
}
