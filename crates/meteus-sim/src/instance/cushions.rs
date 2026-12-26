//! Cushions (26.3): small coloured seats on any flat surface. A click sits down, sneaking
//! gets up, a punch takes the cushion away. While seated the client sends no position; the
//! server puts the player next to the seat with a teleport afterwards, so the guard sees
//! ordinary moves only.
//!
//! Clients before 26.3 get an `interaction` entity to click and sit on, with a carpet of the
//! same colour as a block display in it.

use super::Instance;
use crate::item::ItemStack;
use crate::tracker::in_range;
use mc_data::blocks::BlockState;
use mc_proto::ProtocolVersion;
use mc_proto::entity_data;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use std::collections::HashSet;
use uuid::Uuid;

/// `clientTrackingRange` of cushions in blocks.
const RANGE: i32 = 160;
const WIDTH: f64 = 0.875;
const HEIGHT: f64 = 0.25;

/// `DyeColor` in ordinal order.
pub const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

pub struct Cushion {
    pub id: i32,
    /// Block display of old clients.
    cover: i32,
    uuid: Uuid,
    pub pos: [f64; 3],
    /// The block it lies on; it goes when that block does.
    support: BlockPos,
    /// Index into [`DYES`].
    pub color: usize,
    /// Part of the map: players can sit on it but not take it.
    pub fixed: bool,
    pub rider: Option<Uuid>,
    pub removed: bool,
    seen_by: HashSet<Uuid>,
    /// Viewers who know that the rider sits here.
    told: HashSet<Uuid>,
}

impl Cushion {
    pub(super) fn forget(&mut self, u: &Uuid) {
        self.seen_by.remove(u);
        self.told.remove(u);
    }
}

fn native(v: ProtocolVersion) -> bool {
    v >= ProtocolVersion::V777
}

impl Instance {
    /// Lays a cushion on the ground at `pos`; `None` when the colour is unknown or another
    /// cushion lies there.
    pub fn place_cushion(&mut self, pos: [f64; 3], color: &str, fixed: bool) -> Option<i32> {
        let color = DYES.iter().position(|c| *c == color)?;
        let taken = self.cushions.iter().any(|c| {
            !c.removed
                && (c.pos[0] - pos[0]).abs() < WIDTH
                && (c.pos[2] - pos[2]).abs() < WIDTH
                && (c.pos[1] - pos[1]).abs() < HEIGHT
        });
        if taken || !pos.iter().all(|c| c.is_finite()) {
            return None;
        }
        let id = self.globals.allocate_entity_ids(2);
        self.cushions.push(Cushion {
            id,
            cover: id + 1,
            uuid: self.next_entity_uuid(id),
            pos,
            support: BlockPos::new(
                pos[0].floor() as i32,
                (pos[1] - 0.01).floor() as i32,
                pos[2].floor() as i32,
            ),
            color,
            fixed,
            rider: None,
            removed: false,
            seen_by: HashSet::new(),
            told: HashSet::new(),
        });
        Some(id)
    }

    pub fn cushions(&self) -> impl Iterator<Item = &Cushion> {
        self.cushions.iter().filter(|c| !c.removed)
    }

    /// Where the cushion with this entity id lies; `None` when it is something else.
    pub fn cushion_at(&self, entity_id: i32) -> Option<[f64; 3]> {
        self.cushions()
            .find(|c| c.id == entity_id || c.cover == entity_id)
            .map(|c| c.pos)
    }

    /// The cushion `u` sits on.
    pub fn seat_of(&self, u: Uuid) -> Option<i32> {
        self.players[self.index(u)?].seat
    }

    /// `CushionItem.useOn`: the top of a block with a flat surface.
    pub(super) fn use_cushion(&mut self, i: usize, hand: i32, clicked: BlockPos, face: i32) -> bool {
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        let stack = self.players[i].inventory.items[slot].clone();
        if stack.is_empty() {
            return false;
        }
        let name = self.globals.items.info(stack.item).name.clone();
        let Some(color) = name
            .strip_prefix("minecraft:")
            .and_then(|n| n.strip_suffix("_cushion"))
        else {
            return false;
        };
        let Some(top) = self.flat_top(clicked).filter(|_| face == 1) else {
            return true;
        };
        let pos = [
            f64::from(clicked.x) + 0.5,
            f64::from(clicked.y) + top,
            f64::from(clicked.z) + 0.5,
        ];
        let player = self.players[i].uuid();
        let mut ev = crate::hooks::CushionPlace {
            player,
            pos: BlockPos::new(clicked.x, pos[1].floor() as i32, clicked.z),
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled || self.place_cushion(pos, color, false).is_none() {
            return true;
        }
        self.play_sound(pos, "minecraft:entity.cushion.place", 4, 1.0, 1.0);
        if let Some(i) = self.index(player)
            && self.players[i].game_mode != 1
        {
            self.players[i].inventory.items[slot].shrink(1);
        }
        true
    }

    /// Height of the highest box of a block that carries its middle.
    fn flat_top(&self, pos: BlockPos) -> Option<f64> {
        let t = &self.maps.blocks;
        t.shapes[t.info(self.block_at(pos)).collision as usize]
            .iter()
            .filter(|b| b[0] <= 0.25 && b[3] >= 0.75 && b[2] <= 0.25 && b[5] >= 0.75)
            .map(|b| b[4])
            .max_by(f64::total_cmp)
    }

    /// A click on a cushion: true when `entity_id` is one.
    pub(super) fn click_cushion(&mut self, i: usize, entity_id: i32, attack: bool) -> bool {
        let Some(k) = self
            .cushions
            .iter()
            .position(|c| (c.id == entity_id || c.cover == entity_id) && !c.removed)
        else {
            return false;
        };
        let p = &self.players[i];
        let reach: f64 = (0..3).map(|a| (p.pos[a] - self.cushions[k].pos[a]).powi(2)).sum();
        if p.game_mode == 3 || p.living.dead || reach > 6.0 * 6.0 {
            return true;
        }
        if attack {
            if !self.cushions[k].fixed && p.game_mode != 2 {
                let drop = p.game_mode != 1;
                self.break_cushion(k, drop);
            }
        } else if !p.sneaking {
            let u = p.uuid();
            self.sit_down(u, self.cushions[k].id);
        }
        true
    }

    fn break_cushion(&mut self, k: usize, drop: bool) {
        let c = &mut self.cushions[k];
        c.removed = true;
        let (pos, color) = (c.pos, c.color);
        self.play_sound(pos, "minecraft:entity.cushion.break", 4, 1.0, 1.0);
        if drop && let Some(item) = self.globals.items.get(&format!("{}_cushion", DYES[color])) {
            self.spawn_item(pos, [0.0, 0.1, 0.0], ItemStack::new(item, 1), 10);
        }
    }

    pub(super) fn cushion_support_changed(&mut self, p: BlockPos, _new: BlockState) {
        for k in 0..self.cushions.len() {
            let c = &self.cushions[k];
            if c.removed || c.support != p {
                continue;
            }
            let on = c.pos[1] - f64::from(p.y);
            if self.flat_top(p).is_none_or(|top| (top - on).abs() > 1.0E-3) {
                let drop = !c.fixed;
                self.break_cushion(k, drop);
            }
        }
    }

    /// Seats `u` on a free cushion.
    pub fn sit_down(&mut self, u: Uuid, cushion: i32) -> bool {
        let Some(i) = self.index(u) else { return false };
        if self.players[i].seat.is_some() || self.players[i].living.dead {
            return false;
        }
        let Some(c) = self
            .cushions
            .iter_mut()
            .find(|c| c.id == cushion && !c.removed && c.rider.is_none())
        else {
            return false;
        };
        c.rider = Some(u);
        let pos = c.pos;
        self.stop_using(i);
        let p = &mut self.players[i];
        p.seat = Some(cushion);
        p.pos = pos;
        p.on_ground = true;
        p.last_move = [0.0; 3];
        p.living.velocity = [0.0; 3];
        p.living.fall_distance = 0.0;
        self.play_sound(pos, "minecraft:entity.cushion.sit", 7, 1.0, 1.0);
        true
    }

    /// Gets `u` up and puts them on the cushion's place.
    pub fn stand_up(&mut self, u: Uuid) {
        let Some(i) = self.index(u) else { return };
        let Some(id) = self.players[i].seat else { return };
        let pos = self
            .cushions
            .iter()
            .find(|c| c.id == id)
            .map_or(self.players[i].pos, |c| c.pos);
        self.play_sound(pos, "minecraft:entity.cushion.get_up", 7, 1.0, 1.0);
        // Also ends the ride.
        self.teleport_index(i, pos, None);
    }

    /// Ends the ride without moving the player (the caller does).
    pub(super) fn leave_seat(&mut self, i: usize) {
        let Some(id) = self.players[i].seat.take() else {
            return;
        };
        let u = self.players[i].uuid();
        let Some(c) = self.cushions.iter_mut().find(|c| c.id == id) else {
            return;
        };
        c.rider = None;
        let told = std::mem::take(&mut c.told);
        let empty = SetPassengers {
            vehicle: id,
            passengers: Vec::new(),
        };
        for o in &self.players {
            if told.contains(&o.uuid()) || o.uuid() == u {
                o.send(&empty);
            }
        }
    }

    /// Players whose cushion went away or who died get up.
    pub(super) fn tick_cushions(&mut self) {
        if self.cushions.is_empty() {
            return;
        }
        let up: Vec<Uuid> = self
            .cushions
            .iter()
            .filter_map(|c| {
                let u = c.rider?;
                let dead = self
                    .index(u)
                    .is_none_or(|i| self.players[i].living.dead || self.players[i].game_mode == 3);
                (c.removed || dead).then_some(u)
            })
            .collect();
        for u in up {
            self.stand_up(u);
        }
    }

    pub(super) fn track_cushions(&mut self) {
        let mut k = 0;
        while k < self.cushions.len() {
            if !self.cushions[k].removed {
                k += 1;
                continue;
            }
            if let Some(u) = self.cushions[k].rider {
                self.stand_up(u);
            }
            let c = self.cushions.swap_remove(k);
            for o in self.players.iter().filter(|o| c.seen_by.contains(&o.uuid())) {
                o.send(&RemoveEntities(vec![c.id, c.cover]));
            }
        }
        for k in 0..self.cushions.len() {
            let c = &self.cushions[k];
            let chunk = ChunkPos::new((c.pos[0].floor() as i32) >> 4, (c.pos[2].floor() as i32) >> 4);
            let rider = c.rider.and_then(|u| self.index(u));
            let mut seen = Vec::new();
            let mut gone = Vec::new();
            let mut tell = Vec::new();
            for (vi, o) in self.players.iter().enumerate() {
                let u = o.uuid();
                let near = in_range(o.pos, c.pos, RANGE, self.view_distance) && o.view.sent.contains(&chunk);
                let knows = c.seen_by.contains(&u);
                if near && !knows {
                    self.show_cushion(o, c);
                    seen.push(u);
                } else if !near && knows {
                    o.send(&RemoveEntities(vec![c.id, c.cover]));
                    gone.push(u);
                    continue;
                }
                let Some(r) = rider.filter(|_| near) else { continue };
                let sees_rider = r == vi || self.players[r].seen_slots.contains(vi);
                if sees_rider && !c.told.contains(&u) {
                    o.send(&SetPassengers {
                        vehicle: c.id,
                        passengers: vec![self.players[r].carry.entity_id],
                    });
                    tell.push((u, true));
                } else if !sees_rider && c.told.contains(&u) {
                    tell.push((u, false));
                }
            }
            let c = &mut self.cushions[k];
            c.seen_by.extend(seen);
            for u in gone {
                c.forget(&u);
            }
            for (u, told) in tell {
                if told {
                    c.told.insert(u);
                } else {
                    c.told.remove(&u);
                }
            }
        }
    }

    fn show_cushion(&self, viewer: &super::Player, c: &Cushion) {
        let v = viewer.carry.version;
        let add = |id: i32, uuid: Uuid, name: &str| {
            viewer.send(&AddEntity {
                id,
                uuid,
                entity_type: self.entity_type_id(v, name),
                pos: c.pos,
                velocity: [0.0; 3],
                pitch: 0,
                yaw: 0,
                head_yaw: 0,
                data: 0,
            });
        };
        if native(v) {
            add(c.id, c.uuid, "minecraft:cushion");
            viewer.send(&SetEntityData {
                entity_id: c.id,
                entries: vec![DataEntry {
                    index: 8,
                    serializer: entity_data::DYE_COLOR,
                    value: DataValue::Int(c.color as i32),
                }],
            });
            return;
        }
        add(c.id, c.uuid, "minecraft:interaction");
        let float = |index, value: f64| DataEntry {
            index,
            serializer: 3,
            value: DataValue::Float(value as f32),
        };
        viewer.send(&SetEntityData {
            entity_id: c.id,
            entries: vec![float(8, WIDTH), float(9, HEIGHT)],
        });
        let cover = Uuid::from_u128(c.uuid.as_u128() ^ 1);
        add(c.cover, cover, "minecraft:block_display");
        let carpet = self
            .maps
            .blocks
            .state(&format!("minecraft:{}_carpet", DYES[c.color]), &[])
            .unwrap_or(BlockState::AIR);
        let w = WIDTH as f32;
        viewer.send(&SetEntityData {
            entity_id: c.cover,
            entries: vec![
                DataEntry {
                    index: 11,
                    serializer: entity_data::vector3(v),
                    value: DataValue::Vector3([-w / 2.0, 0.0, -w / 2.0]),
                },
                DataEntry {
                    index: 12,
                    serializer: entity_data::vector3(v),
                    value: DataValue::Vector3([w, HEIGHT as f32 * 16.0, w]),
                },
                DataEntry {
                    index: 23,
                    serializer: 14,
                    value: DataValue::Int(self.proto_state(carpet, v)),
                },
            ],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::containers::test_support::{attach_as, instance};
    use super::*;
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::Packet;
    use mc_proto::{Direction, State};
    use meteus_net::OutMsg;
    use meteus_runtime::Runnable;
    use tokio::sync::mpsc::UnboundedReceiver;

    fn kinds(rx: &mut UnboundedReceiver<OutMsg>, v: ProtocolVersion) -> Vec<K> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let OutMsg::Body(body) = m
                && let Ok((k, _)) = mc_proto::packets::split(&body, v, State::Play, Direction::Clientbound)
            {
                out.push(k);
            }
        }
        out
    }

    fn send(inst: &mut Instance, u: Uuid, v: ProtocolVersion, p: &impl Packet) {
        inst.handle_packet(u, &mc_proto::packets::encode_to_vec(p, v).unwrap());
    }

    #[test]
    fn sitting_ignores_positions_and_sneaking_gets_up_on_every_client() {
        for v in [
            ProtocolVersion::V765,
            ProtocolVersion::V768,
            ProtocolVersion::V779,
        ] {
            let mut inst = instance();
            let (u, mut rx) = attach_as(&mut inst, "Sitter", [0.5, 70.0, 3.5], 2, v);
            let (_w, mut other) = attach_as(&mut inst, "Watcher", [2.5, 70.0, 3.5], 2, v);
            let id = inst.place_cushion([0.5, 70.0, 2.5], "red", true).unwrap();
            assert!(
                inst.place_cushion([0.5, 70.0, 2.5], "blue", true).is_none(),
                "taken"
            );
            inst.tick();
            let seen = kinds(&mut rx, v);
            let shown = seen.iter().filter(|k| **k == K::PlayClientboundAddEntity).count();
            assert_eq!(
                shown,
                if native(v) { 2 } else { 3 },
                "{v:?}: player and cushion (two parts for old ones)"
            );
            assert!(inst.click_cushion(0, id, false));
            assert_eq!(inst.seat_of(u), Some(id));
            inst.tick();
            assert!(
                kinds(&mut rx, v).contains(&K::PlayClientboundSetPassengers),
                "{v:?}"
            );
            assert!(
                kinds(&mut other, v).contains(&K::PlayClientboundSetPassengers),
                "{v:?}"
            );
            // A client that says it moves away stays where it sits.
            let fly = MovePlayerPosRot(MovePlayer {
                pos: Some([5.0, 80.0, 5.0]),
                rot: Some((90.0, 0.0)),
                on_ground: false,
                horizontal_collision: false,
            });
            send(&mut inst, u, v, &fly);
            assert_eq!(inst.players[0].pos, [0.5, 70.0, 2.5]);
            assert_eq!(inst.players[0].yaw, 90.0);
            // Nobody else takes the seat, and a map's cushion cannot be broken.
            assert!(!inst.sit_down(inst.players[1].uuid(), id));
            inst.click_cushion(1, id, true);
            assert_eq!(inst.cushions().count(), 1);
            send(
                &mut inst,
                u,
                v,
                &PlayerInput {
                    flags: PlayerInput::SHIFT,
                },
            );
            assert_eq!(inst.seat_of(u), None, "{v:?}: sneaking gets up");
            assert!(
                inst.players[0].pending_teleport.is_some(),
                "back to ordinary movement by a teleport"
            );
            assert_eq!(inst.players[0].sneaking, v >= ProtocolVersion::V768);
            assert!(
                kinds(&mut other, v).contains(&K::PlayClientboundSetPassengers),
                "{v:?}: told"
            );
        }
    }

    #[test]
    fn placed_cushions_need_their_block_and_disappear_with_the_arena() {
        let mut inst = instance();
        let v = ProtocolVersion::V779;
        let (u, _rx) = attach_as(&mut inst, "Placer", [0.5, 70.0, 3.5], 0, v);
        let stone = inst.maps.blocks.state("minecraft:stone_slab", &[]).unwrap();
        let at = BlockPos::new(0, 70, 1);
        inst.set_block(at, stone);
        let item = inst.globals.items.get("lime_cushion").unwrap();
        inst.players[0].inventory.items[0] = ItemStack::new(item, 2);
        assert!(inst.use_cushion(0, 0, at, 1));
        assert_eq!(inst.players[0].inventory.items[0].count, 1);
        let c = inst.cushions().next().unwrap();
        assert_eq!(
            (c.pos, DYES[c.color]),
            ([0.5, 70.5, 1.5], "lime"),
            "on top of the slab"
        );
        let id = c.id;
        inst.sit_down(u, id);
        inst.set_block(at, BlockState::AIR);
        inst.tick();
        assert_eq!(inst.cushions().count(), 0, "gone with its block");
        assert_eq!(inst.seat_of(u), None);
        assert_eq!(inst.items.len(), 1, "the cushion dropped");
        inst.set_block(at, stone);
        assert!(inst.use_cushion(0, 0, at, 1));
        inst.clear_all_entities();
        inst.tick();
        assert!(inst.cushions.is_empty());
    }
}
