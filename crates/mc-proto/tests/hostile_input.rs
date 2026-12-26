//! Every serverbound decoder in every supported protocol against hostile bytes: random
//! bodies, every truncation and mutations of valid packets. Nothing may panic, and memory use
//! must stay in proportion to the bytes the client really sent.

use mc_nbt::{Compound, List, Tag};
use mc_proto::ids::{ALL, PacketKind};
use mc_proto::packets::combat::*;
use mc_proto::packets::config::*;
use mc_proto::packets::handshake::*;
use mc_proto::packets::inventory::*;
use mc_proto::packets::login::*;
use mc_proto::packets::play::*;
use mc_proto::packets::status::*;
use mc_proto::packets::{CustomPayload, Packet, round_trip};
use mc_proto::{Direction, ProtocolVersion};
use mc_types::BlockPos;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashSet;

/// Counts live and peak heap bytes of the current thread.
struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn track(delta: isize) {
    let _ = LIVE.try_with(|live| {
        live.set(live.get() + delta);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(live.get())));
    });
}

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        track(l.size() as isize);
        // SAFETY: same contract as ours.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        track(-(l.size() as isize));
        // SAFETY: same contract as ours.
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Peak heap growth while `f` runs.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let start = LIVE.with(Cell::get);
    PEAK.with(|p| p.set(start));
    let out = f();
    (out, (PEAK.with(Cell::get) - start).max(0) as usize)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn item_nbt() -> Tag {
    let mut display = Compound::new();
    display.insert("Name", r#"{"text":"검"}"#);
    let mut lore = List::new();
    lore.push("a".into());
    lore.push("b".into());
    display.insert("Lore", lore);
    let mut root = Compound::new();
    root.insert("display", display);
    root.insert("Damage", 3i32);
    root.insert("ids", Tag::IntArray(vec![1, 2, 3]));
    Tag::Compound(root)
}

fn item(v: ProtocolVersion) -> ClientStack {
    ClientStack::Item {
        id: 830,
        count: 5,
        patch: if v < ProtocolVersion::V766 {
            ClientPatch::Nbt(item_nbt())
        } else {
            ClientPatch::None
        },
    }
}

/// A valid payload of every serverbound packet METEUS decodes.
fn samples(v: ProtocolVersion) -> Vec<(PacketKind, Vec<u8>)> {
    let mut out: Vec<(PacketKind, Vec<u8>)> = Vec::new();
    macro_rules! add {
        ($($p:expr),* $(,)?) => {
            $({
                let p = $p;
                let k = p.wire_kind(v);
                if k.id(v).is_some() {
                    let mut body = Vec::new();
                    p.write(&mut body, v).unwrap();
                    out.push((k, body));
                }
            })*
        };
    }
    let info = ClientInformation {
        language: "ko_kr".into(),
        ..Default::default()
    };
    let payload = CustomPayload {
        channel: "minecraft:brand".into(),
        data: b"\x07vanilla".to_vec(),
    };
    let moved = |pos: bool, rot: bool| MovePlayer {
        pos: pos.then_some([1.5, -64.0, 3e7]),
        rot: rot.then_some((90.0, -45.0)),
        on_ground: true,
        horizontal_collision: v >= ProtocolVersion::V768,
    };
    let clicked = if v >= ProtocolVersion::V770 {
        ClientStack::Item {
            id: 830,
            count: 5,
            patch: ClientPatch::Hashed {
                added: vec![(1, -7), (300, 9)],
                removed: vec![4],
            },
        }
    } else {
        item(v)
    };
    let pos = BlockPos::new(-30_000_000, -64, 29_999_999);
    add!(
        Intention {
            protocol: v.number(),
            host: "mc.example.net".into(),
            port: 25565,
            intent: Intent::Login,
        },
        StatusRequest,
        PingRequest(-1),
        Hello {
            name: "Notch".into(),
            uuid: uuid::Uuid::from_u128(7),
        },
        if v >= ProtocolVersion::V778 {
            Key::X25519 {
                public_key: vec![1; 44],
                digest: [2; 32],
            }
        } else {
            Key::Rsa {
                shared_secret: vec![1; 128],
                challenge: vec![2; 128],
            }
        },
        LoginAcknowledged,
        OptionsApplied,
        CustomQueryAnswer {
            transaction: 3,
            data: Some(vec![1, 2, 3]),
        },
        ConfigClientInformation(info.clone()),
        ConfigCustomPayloadIn(payload.clone()),
        SelectKnownPacksIn(vec![KnownPack {
            namespace: "minecraft".into(),
            id: "core".into(),
            version: v.release_name().into(),
        }]),
        FinishConfigurationIn,
        ConfigKeepAliveIn(5),
        SignUpdate {
            pos,
            front: true,
            lines: ["가".into(), "b".into(), String::new(), "d".into()],
        },
        ChunkBatchReceived {
            desired_chunks_per_tick: 9.5,
        },
        KeepAliveIn(i64::MIN),
        AcceptTeleportation {
            id: 77,
            at: (v >= ProtocolVersion::V777).then_some(([1.5, -64.0, 3e7], (90.0, -45.0))),
        },
        MovePlayerPos(moved(true, false)),
        MovePlayerPosRot(moved(true, true)),
        MovePlayerRot(moved(false, true)),
        MovePlayerStatusOnly(moved(false, false)),
        Chat {
            message: "안녕하세요".into(),
            timestamp: 1,
            salt: 2,
            signature: Some(vec![9; 256]),
            last_seen_offset: 1,
            last_seen_acknowledged: [1, 2, 3],
            checksum: 7,
        },
        ChatCommand {
            command: "party invite Bob".into(),
            // Timestamp, salt, no signatures, offset, acknowledged bits.
            legacy_signed_tail: vec![0; 8 + 8 + 1 + 1 + 3],
        },
        ClientTickEnd,
        PlayerLoaded,
        PlayClientInformation(info),
        PlayCustomPayloadIn(payload),
        PlayerAbilitiesIn { flying: true },
        PlayerCommand {
            entity_id: 1,
            action: PlayerAction::StartFallFlying,
            data: 0,
        },
        PlayerInput { flags: 0x7F },
        Swing {
            hand: (v < ProtocolVersion::V777) as i32,
        },
        CommandSuggestion {
            id: 1,
            command: "/파티 B".into(),
        },
        ContainerButtonClick {
            container_id: 3,
            button: 2,
        },
        RenameItem("검".into()),
        InteractEntity {
            entity_id: 9,
            action: InteractAction::InteractAt {
                pos: [0.5, 1.0, 0.25],
                hand: 1,
            },
            sneaking: true,
        },
        InteractEntity {
            entity_id: 9,
            action: InteractAction::Attack,
            sneaking: false,
        },
        SpectateEntity { entity_id: Some(9) },
        ClientCommand(0),
        ConfigurationAcknowledged,
        PlayPong(-5),
        ContainerCloseIn(4),
        ContainerClick {
            container_id: 4,
            state_id: 300,
            slot: -999,
            button: 1,
            click: ClickType::QuickCraft,
            changed: Decoded::Known(vec![(1, clicked.clone()), (2, ClientStack::Empty)]),
            carried: Decoded::Known(clicked),
        },
        SetCarriedItemIn(8),
        SetCreativeModeSlot {
            slot: 36,
            item: Decoded::Known(item(v)),
        },
        PlayerActionIn {
            action: DigAction::SwapHands,
            pos,
            face: 5,
            sequence: 12,
        },
        PlayerActionIn {
            action: match v {
                v if v >= ProtocolVersion::V778 => DigAction::CancelUseItem,
                ProtocolVersion::V777 => DigAction::ChangeDestroyDirection,
                _ => DigAction::ReleaseUseItem,
            },
            pos,
            face: 5,
            sequence: 12,
        },
        UseItemOn {
            hand: 0,
            pos,
            face: 1,
            cursor: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: 130,
        },
        UseItem {
            hand: 0,
            sequence: 1,
            yaw: 10.0,
            pitch: 0.0,
        },
    );
    out
}

/// Decodes (and re-encodes) `payload`; fails on a panic or on memory use that is not in
/// proportion to the input.
fn check(kind: PacketKind, v: ProtocolVersion, payload: &[u8]) {
    let (_, peak) = peak_of(|| round_trip(kind, v, payload));
    // Worst real ratio: one-byte NBT list elements, which take a whole `Tag` each while the
    // list doubles its buffer.
    let bound = 64 * 1024 + payload.len() * 160;
    assert!(
        peak <= bound,
        "{} {v:?}: {peak} bytes of heap for {} bytes: {:02x?}",
        kind.name(),
        payload.len(),
        &payload[..payload.len().min(64)]
    );
}

#[test]
fn samples_cover_every_decoder_and_round_trip() {
    for v in ProtocolVersion::ALL {
        let samples = samples(v);
        let covered: HashSet<PacketKind> = samples.iter().map(|(k, _)| *k).collect();
        for kind in ALL {
            if kind.direction() == Direction::Serverbound
                && kind.id(v).is_some()
                && round_trip(kind, v, &[]).is_some()
            {
                assert!(covered.contains(&kind), "no sample for {} {v:?}", kind.name());
            }
        }
        for (kind, body) in &samples {
            assert_eq!(
                round_trip(*kind, v, body),
                Some(Ok(true)),
                "{} {v:?}: {body:02x?}",
                kind.name()
            );
        }
    }
}

#[test]
fn hostile_bodies_never_panic_and_stay_bounded() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for v in ProtocolVersion::ALL {
        for (kind, valid) in samples(v) {
            for cut in 0..valid.len() {
                check(kind, v, &valid[..cut]);
            }
            for _ in 0..400 {
                let mut b = valid.clone();
                for _ in 0..1 + rng.below(4) {
                    let r = rng.next();
                    let at = rng.below(b.len());
                    match r % 4 {
                        _ if b.is_empty() => b.push(r as u8),
                        0 => b[at] = (r >> 8) as u8,
                        1 => b[at] ^= 1 << ((r >> 8) & 7),
                        2 => b.insert(at, [0, 1, 0x7F, 0x80, 0xFF][(r >> 8) as usize % 5]),
                        _ => {
                            b.remove(at);
                        }
                    }
                }
                check(kind, v, &b);
            }
            for _ in 0..400 {
                let n = rng.below(120);
                let small = rng.below(2) == 0;
                let b: Vec<u8> = (0..n)
                    .map(|_| {
                        let r = rng.next();
                        // Mostly small numbers get further into the length-prefixed formats.
                        if small && !r.is_multiple_of(5) {
                            (r >> 8) as u8 % 13
                        } else {
                            (r >> 8) as u8
                        }
                    })
                    .collect();
                check(kind, v, &b);
            }
        }
    }
}

/// Bodies built to cost far more memory than their size, up to the largest packet a client
/// may send (8 MiB uncompressed).
#[test]
fn amplification_through_item_nbt_is_capped() {
    let v = ProtocolVersion::V765;
    let kind = PacketKind::PlayServerboundSetCreativeModeSlot;
    let head = [0u8, 36, 1, 1, 1]; // slot 36, present, id 1, count 1
    let list_of = |elem: u8, elem_len: usize, bytes: usize| {
        let mut b = head.to_vec();
        b.extend([9, elem]);
        b.extend(((bytes / elem_len) as i32).to_be_bytes());
        b.resize(b.len() + bytes, 0);
        b
    };
    let mut bodies = vec![
        list_of(10, 1, 2_000_000), // empty compounds
        list_of(1, 1, 2_000_000),  // bytes
        list_of(8, 2, 2_000_000),  // empty strings
        list_of(9, 5, 2_000_000),  // empty lists
        list_of(7, 4, 2_000_000),  // empty byte arrays
        list_of(1, 1, 8_000_000),
        // The most elements that still fit the quota.
        list_of(1, 1, 161_000),
        list_of(10, 1, 40_000),
        list_of(8, 2, 104_000),
    ];
    // Lists nested to the depth limit, each claiming all the remaining bytes.
    let mut nested = head.to_vec();
    nested.push(9);
    for d in 0..510i32 {
        nested.push(9);
        nested.extend((8000 - 5 * d).to_be_bytes());
    }
    nested.resize(nested.len() + 8000, 1);
    bodies.push(nested);
    // One compound with distinct short keys.
    let mut keys = head.to_vec();
    keys.push(10);
    for i in 0..300_000u32 {
        let digit = |n: u32| b'0' + (n % 64) as u8;
        keys.extend([1, 0, 3, digit(i), digit(i / 64), digit(i / 4096), 1]);
    }
    keys.push(0);
    bodies.push(keys);
    for (i, b) in bodies.iter().enumerate() {
        let (_, peak) = peak_of(|| round_trip(kind, v, b));
        println!("body {i}: {} bytes, {peak} heap", b.len());
        assert!(peak <= 24 << 20, "body {i}: {peak} bytes of heap for {}", b.len());
    }
}
