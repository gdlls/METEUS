//! `ServerEntity.sendChanges` for players: what changed is decided once per player, encoded
//! and framed once per protocol, and every viewer gets ranges of those shared bytes.
//!
//! Each viewer's packet order is the one of the plain loop "for every player in slot order,
//! send its packets": a viewer receives the other players' packets in slot order with its own
//! (velocity, transaction, metadata) at its own slot.

use super::*;
use crate::tracker::Changes;
use meteus_net::{FrameRun, OutItem};

/// One player with something to send this tick.
struct Changed {
    slot: usize,
    /// `hurtMarked` velocity and the guard transaction that follows it for the player itself.
    hurt: Option<([f64; 3], Option<i32>)>,
    equipment: bool,
    /// Metadata for the player itself.
    own_data: bool,
    changes: Changes,
}

/// The packets of all changed players for one protocol and framing.
struct Group {
    version: ProtocolVersion,
    run: FrameRun,
    /// Where the packets of `changed[k]` start; one more entry for the end.
    starts: Vec<usize>,
    used: bool,
}

#[derive(Default)]
pub(super) struct ChangeBuffers {
    changed: Vec<Changed>,
    groups: Vec<Group>,
    /// Bit `viewer` of row `k`: that viewer tracks `changed[k]`.
    seen: Vec<u64>,
    items: Vec<OutItem>,
    scratch: Vec<u8>,
}

/// Encodes `p` and appends its frame to `run`.
pub(super) fn frame<P: Packet>(run: &mut FrameRun, scratch: &mut Vec<u8>, v: ProtocolVersion, p: &P) {
    scratch.clear();
    match encode(p, v, scratch) {
        Ok(()) => run.push(scratch),
        Err(e) => tracing::warn!("not sent {}: {e}", P::KIND.name()),
    }
}

fn own<P: Packet>(items: &mut Vec<OutItem>, v: ProtocolVersion, p: &P) {
    let mut body = Vec::with_capacity(32);
    match encode(p, v, &mut body) {
        Ok(()) => items.push(OutItem::Body(Arc::new(body))),
        Err(e) => tracing::warn!("not sent {}: {e}", P::KIND.name()),
    }
}

impl Instance {
    pub(super) fn send_player_changes(&mut self) {
        let mut b = std::mem::take(&mut self.changes);
        self.collect_changes(&mut b.changed);
        if !b.changed.is_empty() {
            self.write_changes(&mut b);
        }
        b.changed.clear();
        self.changes = b;
    }

    /// Advances every player's tracker and lists the players with something to send.
    fn collect_changes(&mut self, changed: &mut Vec<Changed>) {
        for slot in 0..self.players.len() {
            let hurt = std::mem::take(&mut self.players[slot].living.hurt_marked).then(|| {
                let velocity = self.players[slot].living.velocity;
                (velocity, self.guard_velocity(slot, velocity))
            });
            let p = &mut self.players[slot];
            let equipment = std::mem::take(&mut p.equipment_dirty);
            let own_data = p.data_dirty;
            let changes = if p.seen_slots.is_empty() {
                p.tracker.idle(p.pos, p.yaw, p.pitch, p.yaw);
                p.data_dirty = false;
                Changes::NONE
            } else {
                let ch = p
                    .tracker
                    .send_changes(p.pos, p.yaw, p.pitch, p.yaw, p.on_ground, p.data_dirty);
                if ch.send_data {
                    p.data_dirty = false;
                }
                ch
            };
            if hurt.is_some() || equipment || own_data || !changes.is_none() {
                changed.push(Changed {
                    slot,
                    hurt,
                    equipment,
                    own_data,
                    changes,
                });
            }
        }
    }

    fn write_changes(&self, b: &mut ChangeBuffers) {
        let words = self.players.len().div_ceil(64);
        b.seen.clear();
        for c in &b.changed {
            let row = &self.players[c.slot].seen_slots.words;
            b.seen
                .extend((0..words).map(|w| row.get(w).copied().unwrap_or(0)));
        }
        for g in &mut b.groups {
            g.used = false;
        }
        for (vi, viewer) in self.players.iter().enumerate() {
            let tx = &viewer.carry.tx;
            let (word, bit) = (vi >> 6, vi & 63);
            // The shared bytes `[from, to)` not yet handed to this viewer.
            let mut open: Option<(usize, usize)> = None;
            let mut group = None;
            for (k, c) in b.changed.iter().enumerate() {
                if c.slot == vi {
                    if let (Some(g), Some((from, to))) = (group, open.take()) {
                        let g: &Group = &b.groups[g];
                        b.items.push(OutItem::Frames(g.run.bytes().clone(), from..to));
                    }
                    Self::own_changes(viewer, c, &mut b.items);
                    continue;
                }
                if (b.seen[k * words + word] >> bit) & 1 == 0 {
                    continue;
                }
                let g = *group.get_or_insert_with(|| {
                    let (v, format) = (viewer.carry.version, tx.format());
                    let known = b
                        .groups
                        .iter()
                        .position(|g| g.version == v && g.run.format() == format);
                    let g = known.unwrap_or_else(|| {
                        b.groups.push(Group {
                            version: v,
                            run: FrameRun::new(format),
                            starts: Vec::new(),
                            used: false,
                        });
                        b.groups.len() - 1
                    });
                    if !b.groups[g].used {
                        self.encode_changes(&b.changed, &mut b.groups[g], &mut b.scratch);
                    }
                    g
                });
                let starts = &b.groups[g].starts;
                let (from, to) = (starts[k], starts[k + 1]);
                match &mut open {
                    Some((_, end)) if *end == from => *end = to,
                    Some((a, z)) => {
                        b.items
                            .push(OutItem::Frames(b.groups[g].run.bytes().clone(), *a..*z));
                        open = Some((from, to));
                    }
                    None => open = Some((from, to)),
                }
            }
            if let (Some(g), Some((from, to))) = (group, open) {
                b.items
                    .push(OutItem::Frames(b.groups[g].run.bytes().clone(), from..to));
            }
            tx.send_items(&mut b.items);
        }
    }

    /// What a changed player is told about itself.
    fn own_changes(p: &Player, c: &Changed, items: &mut Vec<OutItem>) {
        let v = p.carry.version;
        if let Some((velocity, transaction)) = c.hurt {
            let id = p.carry.entity_id;
            own(items, v, &SetEntityMotion { id, velocity });
            if let Some(id) = transaction {
                own(items, v, &PlayPing(id));
            }
        }
        if c.own_data
            && let Some(data) = Self::player_data(p, v)
        {
            own(items, v, &data);
        }
    }

    /// Encodes everything viewers of `g`'s protocol are told about the changed players.
    fn encode_changes(&self, changed: &[Changed], g: &mut Group, scratch: &mut Vec<u8>) {
        let v = g.version;
        g.used = true;
        g.run.restart();
        g.starts.clear();
        for c in changed {
            g.starts.push(g.run.position());
            let p = &self.players[c.slot];
            if p.seen_slots.is_empty() {
                continue;
            }
            let id = p.carry.entity_id;
            let run = &mut g.run;
            if let Some((velocity, _)) = c.hurt {
                frame(run, scratch, v, &SetEntityMotion { id, velocity });
            }
            if c.equipment {
                let slots = self.player_equipment_slots(p, v);
                frame(run, scratch, v, &SetEquipment { entity_id: id, slots });
            }
            let step = |delta, rot| MoveEntity {
                id,
                delta,
                rot,
                on_ground: p.on_ground,
            };
            match c.changes.movement {
                Movement::None => {}
                Movement::Pos(d) => frame(run, scratch, v, &MoveEntityPos(step(Some(d), None))),
                Movement::Rot(y, x) => frame(run, scratch, v, &MoveEntityRot(step(None, Some((y, x))))),
                Movement::PosRot(d, y, x) => {
                    frame(run, scratch, v, &MoveEntityPosRot(step(Some(d), Some((y, x)))));
                }
                Movement::Sync if v >= ProtocolVersion::V768 => {
                    let sync = EntityPositionSync {
                        id,
                        pos: p.pos,
                        delta: [0.0; 3],
                        yaw: p.yaw,
                        pitch: p.pitch,
                        head_yaw: p.yaw,
                        on_ground: p.on_ground,
                    };
                    frame(run, scratch, v, &sync);
                }
                Movement::Sync => {
                    let sync = TeleportEntityLegacy {
                        id,
                        pos: p.pos,
                        yaw: pack_degrees(p.yaw),
                        pitch: pack_degrees(p.pitch),
                        on_ground: p.on_ground,
                    };
                    frame(run, scratch, v, &sync);
                }
            }
            if c.changes.send_data
                && let Some(data) = Self::player_data(p, v)
            {
                frame(run, scratch, v, &data);
            }
            if let Some(head_yaw) = c.changes.head {
                frame(run, scratch, v, &RotateHead { id, head_yaw });
            }
        }
        g.starts.push(g.run.position());
    }
}
