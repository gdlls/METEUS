//! P1 scenario: two players see each other, movement replicates, and one player moves
//! between instances 100 times (respawn flow) without leaking state. Runs the real server
//! in-process on an ephemeral port, offline mode.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::*;
use meteus_server::ServerConfig;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap()
}

async fn start() -> SocketAddr {
    let addr = free_addr();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    common::start(ServerConfig::dev(addr, data, false)).await;
    addr
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn instance_time_is_frozen_or_advances_and_resynchronizes_on_transfer() {
    use meteus_sim::{hooks::Setup, profile::SimProfile};
    let addr = free_addr();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let lobby = Setup::dev();
    let mut uhc = Setup::dev();
    uhc.profile = SimProfile::uhc();
    config.instances = vec![("lobby-1".into(), lobby), ("lobby-2".into(), uhc)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkClockNew", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkClockOld", ProtocolVersion::V765)
        .await
        .unwrap();
    for client in [&mut a, &mut b] {
        let first = client.expect::<SetTime>(T).await.unwrap();
        assert_eq!(first.day_time, 6000);
        assert!(!first.tick_day_time);
        let next = client.expect::<SetTime>(T).await.unwrap();
        assert!(next.game_time > first.game_time);
        assert_eq!(next.day_time, first.day_time);
        assert!(!next.tick_day_time);
    }
    b.command("server lobby-2").await.unwrap();
    b.expect::<Respawn>(T).await.unwrap();
    let first = b.expect::<SetTime>(T).await.unwrap();
    assert!(first.tick_day_time);
    assert!(first.day_time >= 1000);
    let next = b.expect::<SetTime>(T).await.unwrap();
    assert!(next.game_time > first.game_time);
    assert_eq!(next.day_time - first.day_time, next.game_time - first.game_time);

    // Transferring to the same live instance adopts its clock rather than starting
    // the player's day again. The legacy and latest clients see the same progression.
    a.command("server lobby-2").await.unwrap();
    a.expect::<Respawn>(T).await.unwrap();
    let joined = a.expect::<SetTime>(T).await.unwrap();
    assert!(joined.tick_day_time);
    assert!(joined.day_time >= next.day_time);
    assert_eq!(joined.day_time - next.day_time, joined.game_time - next.game_time);
    b.command("server lobby-1").await.unwrap();
    b.expect::<Respawn>(T).await.unwrap();
    let back = b.expect::<SetTime>(T).await.unwrap();
    assert_eq!(back.day_time, 6000);
    assert!(!back.tick_day_time);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn visibility_movement_and_100_instance_moves() {
    let addr = start().await;
    let mut a = Client::join(addr, "TkA", ProtocolVersion::V765).await.unwrap();
    let mut b = Client::join(addr, "TkB", ProtocolVersion::LATEST).await.unwrap();

    // B sees A: tab entry and entity.
    let spawn = b.expect::<AddEntity>(T).await.unwrap();
    assert_eq!(spawn.id, a.entity_id);

    // A moves; B receives a relative move for A's entity.
    a.collect(Duration::from_millis(300)).await.unwrap(); // let A's teleport be confirmed
    let p = a.position;
    a.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0] + 1.0, p[1], p[2]]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    let m = b.expect::<MoveEntityPos>(T).await.unwrap();
    assert_eq!(m.0.id, a.entity_id);
    assert_eq!(m.0.delta, Some([4096, 0, 0]));

    for i in 0..100 {
        let target = if i % 2 == 0 { "lobby-2" } else { "lobby-1" };
        a.command(&format!("server {target}")).await.unwrap();
        let r = a.expect::<Respawn>(T).await.unwrap();
        let expect_dim = if i % 2 == 0 {
            "meteus:overworld_b"
        } else {
            "minecraft:overworld"
        };
        assert_eq!(r.spawn.dimension, expect_dim, "move {i}");
        if target == "lobby-2" {
            let gone = b.expect::<RemoveEntities>(T).await.unwrap();
            assert_eq!(gone.0, vec![a.entity_id], "move {i}");
        } else {
            let back = b.expect::<AddEntity>(T).await.unwrap();
            assert_eq!(back.id, a.entity_id, "move {i}");
        }
    }

    // After the moves A is back with B; chat reaches B.
    a.send(&Chat {
        message: "after moves".into(),
        timestamp: 0,
        salt: 0,
        signature: None,
        last_seen_offset: 0,
        last_seen_acknowledged: [0; 3],
        checksum: 0,
    })
    .await
    .unwrap();
    let msg = b.expect::<SystemChat>(T).await.unwrap();
    assert!(msg.content.to_string().contains("after moves"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sneak_metadata_and_swing_replicate() {
    use mc_proto::ids::PacketKind;
    let addr = start().await;
    let mut a = Client::join(addr, "TkSneak", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkWatch", ProtocolVersion::LATEST)
        .await
        .unwrap();
    assert_eq!(b.expect::<AddEntity>(T).await.unwrap().id, a.entity_id);
    a.collect(Duration::from_millis(300)).await.unwrap();
    b.collect(Duration::from_millis(300)).await.unwrap();

    // Sneak: flags 0x02 (byte, serializer 0), living flags 0 (index 8) and pose CROUCHING
    // (5, serializer 20).
    a.send(&PlayerInput {
        flags: PlayerInput::SHIFT,
    })
    .await
    .unwrap();
    let mut id = Vec::new();
    mc_proto::buf::Writer::put_varint(&mut id, a.entity_id);
    let want: Vec<u8> = [id.clone(), vec![0, 0, 0x02, 8, 0, 0, 6, 20, 5, 0xFF]].concat();
    let got = b.collect(Duration::from_millis(500)).await.unwrap();
    assert!(
        // `collect` payloads still carry the packet id (one byte here).
        got.iter()
            .any(|(k, p)| *k == PacketKind::PlayClientboundSetEntityData && p[1..] == want[..]),
        "no sneak metadata"
    );

    // Off-hand swing -> animate action 3 for the watcher, `swing_animation` since 26.3.
    // 26.3 clients only report punches; older ones tell the hand.
    let mut old = Client::join(addr, "TkSwing", ProtocolVersion::V776)
        .await
        .unwrap();
    old.collect(Duration::from_millis(300)).await.unwrap();
    b.collect(Duration::from_millis(100)).await.unwrap();
    old.send(&Swing { hand: 1 }).await.unwrap();
    let swing = b.expect::<SwingAnimation>(T).await.unwrap();
    assert_eq!((swing.entity_id, swing.hand), (old.entity_id, 1));
    a.send(&Swing { hand: 0 }).await.unwrap();
    let anim = old.expect::<Animate>(T).await.unwrap();
    assert_eq!((anim.entity_id, anim.action), (a.entity_id, 0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn command_tree_errors_and_completion() {
    use mc_proto::ids::PacketKind;
    let addr = start().await;
    for v in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let name = format!("TkCmd{}", v.number());
        let mut a = Client::join(addr, &name, v).await.unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        assert!(
            got.iter().any(|(k, _)| *k == PacketKind::PlayClientboundCommands),
            "{v:?}: no command tree"
        );

        // Incomplete command: Brigadier's "unknown command" with the context line.
        a.command("server").await.unwrap();
        let msg = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
        assert!(
            msg.contains("command.unknown.command") && msg.contains("command.context.here"),
            "{msg}"
        );

        // Tab completion of a root literal.
        a.send(&CommandSuggestion {
            id: 7,
            command: "/se".into(),
        })
        .await
        .unwrap();
        let s = a.expect::<CommandSuggestions>(T).await.unwrap();
        assert_eq!((s.id, s.start, s.length), (7, 1, 2));
        assert_eq!(s.matches, vec![("server".to_owned(), None)]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn inventory_give_click_close() {
    use mc_proto::ids::PacketKind;
    use mc_proto::packets::inventory::*;
    let addr = start().await;
    for v in [
        ProtocolVersion::V765,
        ProtocolVersion::V768,
        ProtocolVersion::LATEST,
    ] {
        let name = format!("TkInv{}", v.number());
        let mut a = Client::join(addr, &name, v).await.unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        assert!(
            got.iter()
                .any(|(k, _)| *k == PacketKind::PlayClientboundContainerSetContent),
            "{v:?}: no initial inventory"
        );

        // /give puts the stack in hotbar slot 0 (menu slot 36); the next tick syncs it.
        a.command("give stone 10").await.unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        let slots: Vec<&Vec<u8>> = got
            .iter()
            .filter(|(k, _)| *k == PacketKind::PlayClientboundContainerSetSlot)
            .map(|(_, b)| b)
            .collect();
        assert_eq!(slots.len(), 1, "{v:?}: one slot update expected");

        // Pick the stack up with a correct client prediction: the server sends nothing back.
        let state_id = 1; // initial content (state 1), then the slot update (state 2)
        let carried = match v >= ProtocolVersion::V770 {
            true => ClientStack::Item {
                id: stone_id(v),
                count: 10,
                patch: ClientPatch::Hashed {
                    added: vec![],
                    removed: vec![],
                },
            },
            false => ClientStack::Item {
                id: stone_id(v),
                count: 10,
                patch: ClientPatch::None,
            },
        };
        a.send(&ContainerClick {
            container_id: 0,
            state_id: state_id + 1,
            slot: 36,
            button: 0,
            click: ClickType::Pickup,
            changed: Decoded::Known(vec![(36, ClientStack::Empty)]),
            carried: Decoded::Known(carried),
        })
        .await
        .unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        let sync_kinds = [
            PacketKind::PlayClientboundContainerSetSlot,
            PacketKind::PlayClientboundContainerSetContent,
            PacketKind::PlayClientboundSetCursorItem,
        ];
        assert!(
            !got.iter().any(|(k, _)| sync_kinds.contains(k)),
            "{v:?}: unexpected resync"
        );

        // Closing the inventory puts the cursor stack back: slot 36 and the cursor resync.
        a.send(&ContainerCloseIn(0)).await.unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        assert!(
            got.iter()
                .any(|(k, _)| *k == PacketKind::PlayClientboundContainerSetSlot),
            "{v:?}: no slot after close"
        );
    }
}

fn stone_id(v: ProtocolVersion) -> i32 {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let d = mc_data::VersionData::load(&data, v.number()).unwrap();
    d.static_id("minecraft:item", "minecraft:stone").unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn break_and_place_blocks() {
    use mc_proto::packets::inventory::*;
    use mc_types::BlockPos;
    let addr = start().await;
    let mut a = Client::join(addr, "TkDig", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkDigWatch", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    let p = a.position;
    let below = BlockPos::new(p[0].floor() as i32, p[1].floor() as i32 - 1, p[2].floor() as i32);

    // Adventure (the default): breaking is refused; the client gets the block back and the ack.
    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: below,
        face: 1,
        sequence: 3,
    })
    .await
    .unwrap();
    let fix = a.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!(fix.pos, below);
    assert_ne!(fix.state, 0, "the block under the spawn must be solid");
    assert_eq!(a.expect::<BlockChangedAck>(T).await.unwrap().0, 3);

    // Creative: instant break, broadcast to the watcher (1.20.4 here), then the ack.
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: below,
        face: 1,
        sequence: 4,
    })
    .await
    .unwrap();
    let up = a.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!((up.pos, up.state), (below, 0));
    assert_eq!(a.expect::<BlockChangedAck>(T).await.unwrap().0, 4);
    let seen = b.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!((seen.pos, seen.state), (below, 0));

    // Place stone back on the block under the hole (top face).
    a.command("give stone 1").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    let floor = BlockPos::new(below.x, below.y - 1, below.z);
    a.send(&UseItemOn {
        hand: 0,
        pos: floor,
        face: 1,
        cursor: [0.5, 1.0, 0.5],
        inside: false,
        world_border_hit: false,
        sequence: 5,
    })
    .await
    .unwrap();
    let mut placed = None;
    for _ in 0..4 {
        let u = a.expect::<BlockUpdate>(T).await.unwrap();
        if u.pos == below && u.state != 0 {
            placed = Some(u.state);
            break;
        }
    }
    assert!(placed.is_some(), "stone was not placed");
    let seen = b.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!(seen.pos, below);
    assert_ne!(seen.state, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dropped_items_are_seen_and_picked_up() {
    use mc_proto::packets::inventory::*;
    let addr = start().await;
    let mut a = Client::join(addr, "TkDrop", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkDropSee", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    a.command("give stone 10").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();

    // Look straight down so the stone lands at the feet, then Q drops one: both players get
    // the item entity.
    a.send(&MovePlayerRot(MovePlayer {
        pos: None,
        rot: Some((0.0, 90.0)),
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    a.send(&PlayerActionIn {
        action: DigAction::DropItem,
        pos: mc_types::BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 0,
    })
    .await
    .unwrap();
    let seen = b.expect::<AddEntity>(T).await.unwrap();
    assert_ne!(seen.id, a.entity_id);
    let mine = a.expect::<AddEntity>(T).await.unwrap();
    assert_eq!(mine.id, seen.id);
    assert!(
        mine.velocity[1] < -0.05,
        "the item is thrown downwards: {:?}",
        mine.velocity
    );

    // After the 40-tick pickup delay someone standing there collects it.
    let take = a.expect::<TakeItemEntity>(Duration::from_secs(6)).await.unwrap();
    assert_eq!((take.item, take.amount), (seen.id, 1));
    let gone = b.expect::<RemoveEntities>(Duration::from_secs(2)).await.unwrap();
    assert!(gone.0.contains(&seen.id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hud_is_cleared_on_instance_move() {
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::display::*;
    let addr = start().await;
    for v in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut a = Client::join(addr, &format!("TkHud{}", v.number()), v)
            .await
            .unwrap();
        a.collect(Duration::from_millis(300)).await.unwrap();
        a.command("devhud").await.unwrap();
        let got = a.collect(Duration::from_millis(300)).await.unwrap();
        let count = |k: K| got.iter().filter(|(kind, _)| *kind == k).count();
        assert_eq!(count(K::PlayClientboundSetObjective), 1, "{v:?}");
        assert_eq!(count(K::PlayClientboundSetScore), 3, "{v:?}: three sidebar lines");
        assert_eq!(
            count(K::PlayClientboundSetPlayerTeam),
            2,
            "{v:?}: team add + join"
        );
        assert_eq!(count(K::PlayClientboundBossEvent), 1, "{v:?}");
        assert_eq!(count(K::PlayClientboundTabList), 1, "{v:?}");
        assert_eq!(count(K::PlayClientboundSetTitleText), 1, "{v:?}");

        // Moving to the other instance removes everything before the respawn.
        a.command("server lobby-2").await.unwrap();
        let got = a.collect(Duration::from_millis(500)).await.unwrap();
        let respawn = got
            .iter()
            .position(|(k, _)| *k == K::PlayClientboundRespawn)
            .expect("respawn");
        let before: Vec<K> = got[..respawn].iter().map(|(k, _)| *k).collect();
        for k in [
            K::PlayClientboundSetObjective,
            K::PlayClientboundSetPlayerTeam,
            K::PlayClientboundBossEvent,
            K::PlayClientboundTabList,
            K::PlayClientboundClearTitles,
        ] {
            assert!(before.contains(&k), "{v:?}: {k:?} not cleared before the respawn");
        }
        let decode = |k: K| {
            let (_, body) = got.iter().find(|(kind, _)| *kind == k).unwrap();
            let (_, r) =
                mc_proto::packets::split(body, v, mc_proto::State::Play, mc_proto::Direction::Clientbound)
                    .unwrap();
            r
        };
        let obj =
            mc_proto::packets::decode::<SetObjective>(decode(K::PlayClientboundSetObjective), v).unwrap();
        assert_eq!(obj.action, ObjectiveAction::Remove);
        let team =
            mc_proto::packets::decode::<SetPlayerTeam>(decode(K::PlayClientboundSetPlayerTeam), v).unwrap();
        assert_eq!(team.action, TeamAction::Remove);
    }
}
