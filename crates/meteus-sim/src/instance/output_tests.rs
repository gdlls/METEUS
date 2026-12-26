//! The batched output path must hand every client exactly the packets, in exactly the order,
//! of the plain "one send per packet and viewer" path.
use super::tests::context;
use super::*;
use crate::{CarryCore, SimContext};
use mc_proto::frame::{Compression, FrameDecoder, encode_plain};
use mc_proto::packets::encode_to_vec;
use mc_proto::packets::play::{MovePlayer, MovePlayerPosRot};
use meteus_net::{FrameFormat, Next, OutItem, OutMsg, OutQueue, SessionTx};
use tokio::sync::mpsc::UnboundedReceiver;

/// Asks for transactions like the real guard.
struct TransactionGuard;

impl crate::guard::Guard for TransactionGuard {
    fn wants_transactions(&self) -> bool {
        true
    }
}

enum Client {
    Channel(UnboundedReceiver<OutMsg>),
    Queue(OutQueue, FrameFormat, Vec<u8>),
}

impl Client {
    /// Packet bodies the client gets, in order.
    fn drain(&mut self, into: &mut Vec<Vec<u8>>) {
        match self {
            Client::Channel(rx) => {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        OutMsg::Body(b) => into.push(b.to_vec()),
                        OutMsg::Flush => {}
                        OutMsg::Close(b) => into.push(b),
                    }
                }
            }
            Client::Queue(q, format, wire) => {
                // What the socket writer does, then what the client does.
                let mut codec = format.compression.map(|(t, l)| Compression::new(t, l));
                let mut put = |b: &[u8], wire: &mut Vec<u8>| match &mut codec {
                    Some(c) => c.encode(b, wire),
                    None => encode_plain(b, wire),
                };
                let mut items = Vec::new();
                while let Some(next) = q.try_take(&mut items) {
                    for item in items.drain(..) {
                        q.written(item.queued_bytes());
                        match item {
                            OutItem::Body(b) => put(&b, wire),
                            OutItem::Cached(c) => put(c.body(), wire),
                            OutItem::Frames(b, r) => wire.extend_from_slice(&b[r]),
                        }
                    }
                    if let Next::Close(b) = next {
                        if !b.is_empty() {
                            put(&b, wire);
                        }
                        break;
                    }
                }
                let mut d = FrameDecoder::default();
                d.extend(wire);
                wire.clear();
                while let Some(f) = d.next_frame().unwrap() {
                    into.push(match &mut codec {
                        Some(c) => c.decode(f).unwrap(),
                        None => f.to_vec(),
                    });
                }
            }
        }
    }
}

struct Run {
    inst: Instance,
    ctx: SimContext,
    clients: Vec<(Uuid, ProtocolVersion, Client, Vec<Vec<u8>>)>,
}

const VERSIONS: [ProtocolVersion; 5] = [
    ProtocolVersion::V774,
    ProtocolVersion::V773,
    ProtocolVersion::V770,
    ProtocolVersion::V767,
    ProtocolVersion::V765,
];

fn uuid(k: usize) -> Uuid {
    Uuid::from_u128(0xC0DE_0000 + k as u128)
}

impl Run {
    fn new(unbatched: bool) -> Self {
        let shared = context();
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        // An own id counter: both runs give their entities the same ids.
        let ctx = SimContext {
            sched: shared.sched.clone(),
            globals: Arc::new(Globals::load(&data).unwrap()),
            maps: shared.maps.clone(),
            hub: crossbeam_channel::unbounded().0,
        };
        let mut setup = Setup::dev();
        setup.profile = SimProfile::lobby();
        setup.profile.default_game_mode = 0;
        setup.install = |_| {};
        setup.init = |_| {};
        setup.guard = || Box::new(TransactionGuard);
        let dim = mc_world::chunk::Dimension::OVERWORLD;
        let template = Arc::new(Template {
            name: "output-void".into(),
            dim,
            chunks: Arc::new(
                (-2..=2)
                    .flat_map(|x| (-2..=2).map(move |z| ChunkPos::new(x, z)))
                    .map(|pos| (pos, Arc::new(ctx.maps.void_chunk(pos, dim))))
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        });
        let mut inst = Instance::new(&ctx, "output", template, ([0.5, 70.0, 0.5], 0.0), &setup);
        inst.unbatched = unbatched;
        Self {
            inst,
            ctx,
            clients: Vec::new(),
        }
    }

    fn join(&mut self, k: usize, format: Option<FrameFormat>) {
        let v = VERSIONS[k % VERSIONS.len()];
        let (tx, client) = match format {
            None => {
                let (tx, rx) = SessionTx::channel(v);
                (tx, Client::Channel(rx))
            }
            Some(f) => {
                let (tx, q) = SessionTx::queue(v, f);
                (tx, Client::Queue(q, f, Vec::new()))
            }
        };
        let core = CarryCore {
            profile: GameProfile {
                id: uuid(k),
                name: format!("P{k}"),
                properties: vec![],
            },
            version: v,
            client_info: Default::default(),
            tx,
            entity_id: self.ctx.globals.allocate_entity_ids(1),
            perms: 0,
        };
        self.inst
            .queue
            .push(InMsg::Attach(Box::new(PlayerCarry::fresh(&core))));
        self.inst.drain();
        let p = self.inst.players.last_mut().unwrap();
        p.pending_teleport = None;
        p.load_timer = 0;
        self.clients.push((uuid(k), v, client, Vec::new()));
    }

    fn step(&mut self, k: usize, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
        let pkt = MovePlayerPosRot(MovePlayer {
            pos: Some(pos),
            rot: Some((yaw, pitch)),
            on_ground,
            horizontal_collision: false,
        });
        let body = encode_to_vec(&pkt, VERSIONS[k % VERSIONS.len()]).unwrap();
        self.inst.queue.push(InMsg::Packet {
            player: uuid(k),
            body,
        });
        self.inst.drain();
    }

    fn index(&self, k: usize) -> usize {
        self.inst.index(uuid(k)).unwrap()
    }

    fn collect(&mut self) {
        for (_, _, client, got) in &mut self.clients {
            client.drain(got);
        }
    }
}

/// Joins, walks, knockback, equipment, visibility, items, a death, a leave and a rejoin.
fn scenario(unbatched: bool, format: Option<FrameFormat>) -> Run {
    const N: usize = 70; // more than one bit-set word
    let mut w = Run::new(unbatched);
    for k in 0..N {
        w.join(k, format);
        if k % 16 == 15 {
            w.inst.tick();
            w.collect();
        }
    }
    let sword = w.ctx.globals.items.get("diamond_sword").unwrap();
    let helmet = w.ctx.globals.items.get("iron_helmet").unwrap();
    for t in 0..90usize {
        for k in 0..w.clients.len() {
            if w.inst.index(uuid(k)).is_none() || (t + k) % 3 == 2 {
                continue;
            }
            // Some stay, some walk apart (out of tracking range and back), some only turn.
            let far = if k % 7 == 0 {
                (t as f64 * 5.0).min(260.0)
            } else {
                0.0
            };
            let pos = [
                0.5 + far + (k % 5) as f64 * 0.2 * (t % 11) as f64,
                70.0 + if (t + k) % 9 == 0 { 0.4 } else { 0.0 },
                0.5 + (k % 3) as f64 * 0.1 * t as f64,
            ];
            let i = w.index(k);
            let pos = if k % 4 == 1 { w.inst.players[i].pos } else { pos };
            w.inst.players[i].pending_teleport = None;
            w.step(
                k,
                pos,
                (k * 13 + t * 5) as f32 % 360.0 - 180.0,
                (t % 7) as f32,
                (t + k) % 9 != 0,
            );
        }
        if t % 4 == 0 {
            let i = w.index(1 + t % 5);
            w.inst.players[i].living.velocity = [0.1 * t as f64, 0.4, -0.2];
            w.inst.players[i].living.hurt_marked = true;
        }
        match t {
            5 | 40 => {
                for k in [2, 3, 33, 66] {
                    let i = w.index(k);
                    w.inst.players[i].inventory.items[36] =
                        ItemStack::new(if t == 5 { sword } else { helmet }, 1);
                    w.inst.players[i].equipment_dirty = true;
                }
            }
            10 => w.inst.set_visible(uuid(3), uuid(4), false),
            20 => w.inst.set_visible(uuid(3), uuid(4), true),
            12 => {
                for d in 0..6 {
                    w.inst.spawn_item(
                        [0.5 + d as f64, 74.0, 0.5],
                        [0.02 * d as f64, 0.1, 0.0],
                        ItemStack::new(sword, 1),
                        1000,
                    );
                }
            }
            25 => {
                let i = w.index(9);
                w.inst.players[i].sneaking = true;
                w.inst.players[i].glowing = true;
            }
            // `swap_remove` moves the last player into the hole.
            30 => {
                w.inst.queue.push(InMsg::Disconnected { player: uuid(6) });
                w.inst.drain();
            }
            35 => {
                w.inst.set_health(uuid(11), 0.0);
            }
            50 => w.join(N, format),
            60 => w.inst.kick_player(uuid(8), &mc_text::Component::text("bye")),
            _ => {}
        }
        w.inst.tick();
        w.collect();
    }
    w
}

/// A real queue closes behind a disconnect; the recording channel goes on.
fn end_at_disconnect(run: &mut Run) {
    for (_, v, _, got) in &mut run.clients {
        let is_disconnect = |p: &Vec<u8>| {
            split(p, *v, State::Play, Direction::Clientbound).unwrap().0 == K::PlayClientboundDisconnect
        };
        if let Some(at) = got.iter().position(is_disconnect) {
            got.truncate(at + 1);
        }
    }
}

#[test]
fn batched_output_equals_the_unbatched_reference() {
    // Compression at 64 bytes, so equipment and metadata cross the threshold inside a run.
    let compressed = FrameFormat {
        compression: Some((64, 2)),
    };
    let mut want = scenario(true, None);
    end_at_disconnect(&mut want);
    let total: usize = want.clients.iter().map(|c| c.3.len()).sum();
    assert!(total > 200_000, "the scenario must be busy: {total}");
    let mut kinds_seen = HashSet::new();
    for (_, v, _, got) in &want.clients {
        for p in got {
            kinds_seen.insert(split(p, *v, State::Play, Direction::Clientbound).unwrap().0);
        }
    }
    for kind in [
        K::PlayClientboundSetEntityMotion,
        K::PlayClientboundPing,
        K::PlayClientboundSetEquipment,
        K::PlayClientboundSetEntityData,
        K::PlayClientboundMoveEntityPos,
        K::PlayClientboundMoveEntityRot,
        K::PlayClientboundMoveEntityPosRot,
        K::PlayClientboundEntityPositionSync,
        K::PlayClientboundTeleportEntity,
        K::PlayClientboundRotateHead,
        K::PlayClientboundAddEntity,
        K::PlayClientboundRemoveEntities,
        K::PlayClientboundDisconnect,
    ] {
        assert!(kinds_seen.contains(&kind), "not exercised: {kind:?}");
    }
    for format in [None, Some(FrameFormat::default()), Some(compressed)] {
        let mut got = scenario(false, format);
        if format.is_none() {
            end_at_disconnect(&mut got);
        }
        assert_eq!(want.clients.len(), got.clients.len());
        for (a, b) in want.clients.iter().zip(&got.clients) {
            let kinds = |s: &[Vec<u8>]| -> Vec<K> {
                s.iter()
                    .map(|p| split(p, a.1, State::Play, Direction::Clientbound).unwrap().0)
                    .collect()
            };
            if let Some(at) = (0..a.3.len().max(b.3.len())).find(|&i| a.3.get(i) != b.3.get(i)) {
                let near = at.saturating_sub(3)..;
                panic!(
                    "{format:?} {} ({:?}) differs at packet {at}: {:?} vs {:?}",
                    a.0,
                    a.1,
                    &kinds(&a.3[near.clone()])[..6.min(a.3.len() - near.start)],
                    &kinds(&b.3[near.clone()])[..6.min(b.3.len() - near.start)],
                );
            }
        }
    }
}
