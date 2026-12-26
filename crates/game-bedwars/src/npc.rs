//! Client-side NPCs and holograms: the `bwlobby` mode NPCs and boards, and the shop keepers of a
//! running match. They exist only as packets, so nothing in the world can hurt or push them;
//! clicks arrive through the `EntityInteract` hook.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::{AddEntity, DataEntry, DataValue, RemoveEntities, SetEntityData};
use mc_text::Component;
use meteus_sim::instance::Instance;
use platform_ui::npc::{NpcBody, SkinTexture, Unlisting, npc_uuid, respawn_body, spawn_body};
use platform_ui::skins::Skins;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

/// Above every id the global allocator hands out in practice.
const ENTITY_BASE: i32 = 1_900_000_000;
/// How often new skins are looked for.
const SKIN_CHECK_TICKS: u64 = 20;

#[derive(Clone, Debug)]
struct Npc {
    id: i32,
    key: String,
    pos: [f64; 3],
    yaw: f32,
    skin: Option<Arc<SkinTexture>>,
}

impl Npc {
    fn uuid(&self) -> Uuid {
        npc_uuid(&self.key)
    }

    fn body(&self) -> NpcBody<'_> {
        NpcBody {
            entity_id: self.id,
            uuid: self.uuid(),
            name: &self.key,
            pos: self.pos,
            yaw: self.yaw,
            pitch: 0.0,
            skin: self.skin.as_deref(),
        }
    }
}

#[derive(Clone, Debug)]
struct Text {
    id: i32,
    pos: [f64; 3],
    text: Component,
    scale: f32,
}

#[derive(Debug, Default)]
pub struct NpcSet {
    npcs: Vec<Npc>,
    texts: Vec<Text>,
    seen: HashSet<Uuid>,
    unlisting: Unlisting,
    skins_seen: u64,
    last_click: HashMap<Uuid, u64>,
    next: i32,
}

impl NpcSet {
    fn alloc(&mut self) -> i32 {
        self.next += 1;
        ENTITY_BASE + self.next
    }

    /// Adds an NPC and returns its entity id. Call before anyone sees the set. The skins of
    /// `platform_ui::skins` go round the NPCs in this order.
    pub fn add_npc(&mut self, key: &str, pos: [f64; 3], yaw: f32) -> i32 {
        let id = self.alloc();
        self.npcs.push(Npc {
            id,
            key: key.to_owned(),
            pos,
            yaw,
            skin: None,
        });
        self.skins_seen = 0;
        id
    }

    pub fn add_text(&mut self, pos: [f64; 3], text: Component) -> i32 {
        self.add_scaled_text(pos, text, 1.0)
    }

    /// A text `scale` times the usual size whose lower edge is at `pos`.
    pub fn add_scaled_text(&mut self, pos: [f64; 3], text: Component, scale: f32) -> i32 {
        let id = self.alloc();
        self.texts.push(Text { id, pos, text, scale });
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

    /// Whether the player stands close enough to an NPC of the set to click it.
    pub fn in_reach(&self, inst: &Instance, player: Uuid, id: i32) -> bool {
        self.position(id).is_some_and(|pos| inst.reaches(player, pos))
    }

    pub fn position(&self, id: i32) -> Option<[f64; 3]> {
        self.npcs.iter().find(|n| n.id == id).map(|n| n.pos)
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
        if self.skins_seen == 0 || inst.ticks().is_multiple_of(SKIN_CHECK_TICKS) {
            self.refresh_skins(inst);
        }
        for u in inst.players() {
            if !self.seen.insert(u) {
                continue;
            }
            let Some(v) = inst.player_version(u) else { continue };
            for n in &self.npcs {
                if spawn_body(inst, u, v, &n.body()) {
                    self.unlisting.schedule(inst, u, n.uuid());
                }
            }
            for t in &self.texts {
                spawn_text(inst, u, v, t);
            }
        }
        self.unlisting.tick(inst);
    }

    /// Gives every NPC the skin its place has now; those on screen appear anew with it.
    fn refresh_skins(&mut self, inst: &Instance) {
        let skins = Skins::of(inst);
        if std::mem::replace(&mut self.skins_seen, skins.version()) == skins.version() {
            return;
        }
        for (place, npc) in self.npcs.iter_mut().enumerate() {
            let skin = skins.cast(place);
            if npc.skin == skin {
                continue;
            }
            npc.skin = skin;
            for &viewer in &self.seen {
                if let Some(v) = inst.player_version(viewer)
                    && respawn_body(inst, viewer, v, &npc.body())
                {
                    self.unlisting.schedule(inst, viewer, npc.uuid());
                }
            }
        }
    }

    pub fn forget(&mut self, inst: &Instance, player: Uuid) {
        self.seen.remove(&player);
        self.last_click.remove(&player);
        self.unlisting.finish(inst, player);
    }

    /// Removes everything for every viewer.
    pub fn clear(&mut self, inst: &Instance) {
        let ids: Vec<i32> = self
            .npcs
            .iter()
            .map(|n| n.id)
            .chain(self.texts.iter().map(|t| t.id))
            .collect();
        for &u in &self.seen {
            self.unlisting.finish(inst, u);
            if !ids.is_empty() {
                inst.send_packet_to(u, &RemoveEntities(ids.clone()));
            }
        }
        self.npcs.clear();
        self.texts.clear();
        self.seen.clear();
        self.last_click.clear();
    }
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
                entry(
                    12,
                    mc_proto::entity_data::vector3(v),
                    DataValue::Vector3([t.scale; 3]),
                ),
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

#[cfg(test)]
impl NpcSet {
    /// The skin of each NPC, in order.
    pub(crate) fn skins(&self) -> Vec<Option<Arc<SkinTexture>>> {
        self.npcs.iter().map(|npc| npc.skin.clone()).collect()
    }
}
