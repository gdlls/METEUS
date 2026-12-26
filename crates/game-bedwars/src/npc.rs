//! Client-side NPCs and holograms: the `bwlobby` mode NPCs and boards, and the shop keepers of a
//! running match. They exist only as packets, so nothing in the world can hurt or push them;
//! clicks arrive through the `EntityInteract` hook.

use mc_proto::ProtocolVersion;
use mc_proto::buf::Writer;
use mc_proto::packets::login::{GameProfile, Property};
use mc_proto::packets::play::{
    AddEntity, DataEntry, DataValue, PlayerInfoEntry, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities,
    RotateHead, SetEntityData, info_action,
};
use mc_text::Component;
use meteus_sim::instance::Instance;
use platform_ui::npc::{NpcEntityKind, SkinTexture, npc_entity_kind, npc_uuid};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Above every id the global allocator hands out in practice.
const ENTITY_BASE: i32 = 1_900_000_000;
const UNLIST_DELAY_TICKS: u64 = 20;

#[derive(Clone, Debug)]
pub enum Body {
    Player(Option<SkinTexture>),
    Villager,
}

#[derive(Clone, Debug)]
struct Npc {
    id: i32,
    key: String,
    pos: [f64; 3],
    yaw: f32,
    body: Body,
}

#[derive(Clone, Debug)]
struct Text {
    id: i32,
    pos: [f64; 3],
    text: Component,
}

#[derive(Debug, Default)]
pub struct NpcSet {
    npcs: Vec<Npc>,
    texts: Vec<Text>,
    seen: HashSet<Uuid>,
    unlist: Vec<(Uuid, Uuid, u64)>,
    last_click: HashMap<Uuid, u64>,
    next: i32,
}

impl NpcSet {
    fn alloc(&mut self) -> i32 {
        self.next += 1;
        ENTITY_BASE + self.next
    }

    /// Adds an NPC and returns its entity id. Call before anyone sees the set.
    pub fn add_npc(&mut self, key: &str, pos: [f64; 3], yaw: f32, body: Body) -> i32 {
        let id = self.alloc();
        self.npcs.push(Npc {
            id,
            key: key.to_owned(),
            pos,
            yaw,
            body,
        });
        id
    }

    pub fn add_text(&mut self, pos: [f64; 3], text: Component) -> i32 {
        let id = self.alloc();
        self.texts.push(Text { id, pos, text });
        id
    }

    pub fn is_empty(&self) -> bool {
        self.npcs.is_empty() && self.texts.is_empty()
    }

    pub fn set_text(&mut self, inst: &Instance, id: i32, text: Component) {
        let Some(t) = self.texts.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if t.text == text {
            return;
        }
        t.text = text;
        for &u in &self.seen {
            if let Some(v) = inst.player_version(u) {
                inst.send_packet_to(
                    u,
                    &SetEntityData {
                        entity_id: id,
                        entries: vec![text_entry(v, &t.text)],
                    },
                );
            }
        }
    }

    /// Whether this click is a new one: clients send `Interact` and `InteractAt` together.
    pub fn click(&mut self, player: Uuid, tick: u64) -> bool {
        let last = self.last_click.insert(player, tick);
        last.is_none_or(|t| tick > t + 1)
    }

    /// Shows the set to players who do not see it yet, and finishes legacy fake players.
    pub fn sync(&mut self, inst: &Instance) {
        if self.is_empty() {
            return;
        }
        for u in inst.players() {
            if !self.seen.insert(u) {
                continue;
            }
            let Some(v) = inst.player_version(u) else { continue };
            for n in &self.npcs {
                if let Some(uuid) = spawn_npc(inst, u, v, n) {
                    self.unlist.push((u, uuid, inst.ticks() + UNLIST_DELAY_TICKS));
                }
            }
            for t in &self.texts {
                spawn_text(inst, u, v, t);
            }
        }
        let now = inst.ticks();
        self.unlist.retain(|(viewer, uuid, at)| {
            if now >= *at {
                inst.send_packet_to(*viewer, &PlayerInfoRemove(vec![*uuid]));
            }
            now < *at
        });
    }

    pub fn forget(&mut self, player: Uuid) {
        self.seen.remove(&player);
        self.last_click.remove(&player);
        self.unlist.retain(|(viewer, _, _)| *viewer != player);
    }

    /// Removes everything for every viewer.
    pub fn clear(&mut self, inst: &Instance) {
        let ids: Vec<i32> = self
            .npcs
            .iter()
            .map(|n| n.id)
            .chain(self.texts.iter().map(|t| t.id))
            .collect();
        if !ids.is_empty() {
            for &u in &self.seen {
                inst.send_packet_to(u, &RemoveEntities(ids.clone()));
            }
        }
        self.npcs.clear();
        self.texts.clear();
        self.seen.clear();
        self.unlist.clear();
        self.last_click.clear();
    }
}

fn pack_degrees(deg: f32) -> u8 {
    ((deg.rem_euclid(360.0) * 256.0 / 360.0).round() as u32 & 0xFF) as u8
}

/// Spawns one NPC for one viewer; returns the tab-list uuid to remove later for fake players.
fn spawn_npc(inst: &Instance, viewer: Uuid, v: ProtocolVersion, n: &Npc) -> Option<Uuid> {
    let uuid = npc_uuid(&n.key);
    let yaw = pack_degrees(n.yaw);
    let add = |name: &str| {
        let Some(entity_type) = inst.entity_type_id_for(viewer, name) else {
            return false;
        };
        inst.send_packet_to(
            viewer,
            &AddEntity {
                id: n.id,
                uuid,
                entity_type,
                pos: n.pos,
                velocity: [0.0; 3],
                pitch: 0,
                yaw,
                head_yaw: yaw,
                data: 0,
            },
        );
        true
    };
    let mut unlist = None;
    match &n.body {
        Body::Villager => {
            if !add("minecraft:villager") {
                return None;
            }
        }
        Body::Player(skin) => {
            let profile = GameProfile {
                id: uuid,
                name: n.key.chars().take(16).collect(),
                properties: skin.as_ref().map_or_else(Vec::new, |s| {
                    vec![Property {
                        name: "textures".to_owned(),
                        value: s.value.clone(),
                        signature: s.signature.clone(),
                    }]
                }),
            };
            let entries = match npc_entity_kind(v) {
                NpcEntityKind::Mannequin => {
                    if !add("minecraft:mannequin") {
                        return None;
                    }
                    let mut raw = Vec::with_capacity(128);
                    raw.put_bool(true);
                    profile.write(&mut raw);
                    raw.extend([0; 4]);
                    vec![
                        entry(16, 0, DataValue::Byte(0x7F)),
                        entry(
                            17,
                            if v >= ProtocolVersion::V774 { 37 } else { 36 },
                            DataValue::Raw(raw),
                        ),
                        entry(18, 8, DataValue::Bool(true)),
                        entry(19, 6, DataValue::OptComponent(None)),
                    ]
                }
                NpcEntityKind::FakePlayer => {
                    inst.send_packet_to(
                        viewer,
                        &PlayerInfoUpdate {
                            actions: info_action::ADD_PLAYER | info_action::UPDATE_LISTED,
                            entries: vec![PlayerInfoEntry {
                                uuid,
                                profile: Some(profile),
                                game_mode: 2,
                                listed: false,
                                latency: 0,
                                display_name: None,
                                list_order: 0,
                                show_hat: true,
                            }],
                        },
                    );
                    unlist = Some(uuid);
                    if !add("minecraft:player") {
                        return unlist;
                    }
                    vec![entry(17, 0, DataValue::Byte(0x7F))]
                }
            };
            inst.send_packet_to(
                viewer,
                &SetEntityData {
                    entity_id: n.id,
                    entries,
                },
            );
        }
    }
    inst.send_packet_to(
        viewer,
        &RotateHead {
            id: n.id,
            head_yaw: yaw,
        },
    );
    unlist
}

fn entry(index: u8, serializer: i32, value: DataValue) -> DataEntry {
    DataEntry {
        index,
        serializer,
        value,
    }
}

fn spawn_text(inst: &Instance, viewer: Uuid, v: ProtocolVersion, t: &Text) {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:text_display") else {
        return;
    };
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: t.id,
            uuid: Uuid::from_u128(0x4257_5458_0000_4000_8000_0000_0000_0000 | t.id as u128),
            entity_type,
            pos: t.pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    inst.send_packet_to(
        viewer,
        &SetEntityData {
            entity_id: t.id,
            entries: vec![
                entry(15, 0, DataValue::Byte(3)), // billboard: center
                text_entry(v, &t.text),
                entry(25, 1, DataValue::Int(0)),
                entry(27, 0, DataValue::Byte(1)), // shadow
            ],
        },
    );
}

fn text_entry(v: ProtocolVersion, text: &Component) -> DataEntry {
    let mut buf = Vec::new();
    mc_proto::buf::put_nbt(&mut buf, Some(&text.to_nbt(v.number())));
    entry(23, 5, DataValue::Raw(buf))
}
