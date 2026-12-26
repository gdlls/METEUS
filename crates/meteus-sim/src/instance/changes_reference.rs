//! The straightforward pairing and `sendChanges` loops: one decision per pair, one send per
//! packet and viewer. They are the
//! reference that `batched_output_equals_the_unbatched_reference` compares `pairing.rs` and
//! `changes.rs` against.
use super::*;

impl Instance {
    /// Leaves nothing to do for `pair_items`.
    pub(super) fn pair_items_unbatched(&mut self) {
        let uuids: Vec<Uuid> = self.players.iter().map(Player::uuid).collect();
        for k in 0..self.items.len() {
            let chunk = ChunkPos::new(
                (self.items[k].pos[0].floor() as i32) >> 4,
                (self.items[k].pos[2].floor() as i32) >> 4,
            );
            for (vi, &vu) in uuids.iter().enumerate() {
                let (e, viewer) = (&self.items[k], &self.players[vi]);
                let tracked = e.seen_by.contains(&vu);
                let should = in_range(viewer.pos, e.pos, ITEM_TRACKING_RANGE, self.view_distance)
                    && viewer.view.sent.contains(&chunk);
                let v = viewer.carry.version;
                if should && !tracked {
                    viewer.send(&AddEntity {
                        id: e.id,
                        uuid: e.uuid,
                        entity_type: self.globals.ids[&v].item_entity,
                        pos: e.pos,
                        velocity: e.vel,
                        pitch: 0,
                        yaw: 0,
                        head_yaw: 0,
                        data: 0,
                    });
                    viewer.send(&Self::item_data(&self.globals, e, v));
                    self.items[k].seen_by.insert(vu);
                } else if !should && tracked {
                    viewer.send(&RemoveEntities(vec![e.id]));
                    self.items[k].seen_by.remove(&vu);
                }
            }
        }
    }

    pub(super) fn pair_players_unbatched(&mut self) {
        const PLAYER_RANGE: i32 = 128; // spigot entity-tracking-range.players
        let n = self.players.len();
        // 1. Pairing / unpairing.
        // The squared tracking radius is the same for every pair.
        let r = PLAYER_RANGE.min(self.view_distance * 16) as f64;
        let r2 = r * r;
        // Target fields that do not depend on the viewer: read them once per player.
        let mut positions: Vec<[f64; 3]> = Vec::with_capacity(n);
        let mut chunks: Vec<ChunkPos> = Vec::with_capacity(n);
        let mut death_hidden: Vec<bool> = Vec::with_capacity(n);
        for p in &self.players {
            positions.push(p.pos);
            chunks.push(ChunkPos::new(
                (p.pos[0].floor() as i32) >> 4,
                (p.pos[2].floor() as i32) >> 4,
            ));
            death_hidden.push(p.living.dead && p.living.death_ticks >= 20);
        }
        // Viewer outer, target inner: a viewer's "chunk is sent" lookup is then hoisted across
        // targets that share a chunk (everyone at one spawn), and each viewer still receives
        // its packets in ascending target order exactly as before.
        for vi in 0..n {
            let viewer_pos = self.players[vi].pos;
            let viewer_uuid = self.players[vi].uuid();
            let viewer_version = self.players[vi].carry.version;
            let mut cached_chunk = ChunkPos::new(i32::MIN, i32::MIN);
            let mut cached_sent = false;
            for t in 0..n {
                if t == vi {
                    continue;
                }
                let (dx, dz) = (viewer_pos[0] - positions[t][0], viewer_pos[2] - positions[t][2]);
                let in_range = dx * dx + dz * dz <= r2;
                // Cheapest predicates first: out-of-range or dead pairs skip the lookups.
                let should = in_range
                    && !death_hidden[t]
                    && {
                        let target = &self.players[t];
                        target.hidden_from.is_empty() || !target.hidden_from.contains(&viewer_uuid)
                    }
                    && {
                        let chunk = chunks[t];
                        if chunk != cached_chunk {
                            cached_chunk = chunk;
                            cached_sent = self.players[vi].view.sent.contains(&chunk);
                        }
                        cached_sent
                    };
                let tracked =
                    !self.players[t].seen_slots.is_empty() && self.players[t].seen_slots.contains(vi);
                if should && !tracked {
                    let (add, data, slots, entity_id) = {
                        let target = &self.players[t];
                        (
                            self.add_entity_for(target, viewer_version),
                            Self::player_data(target, viewer_version),
                            self.player_equipment_slots(target, viewer_version),
                            target.carry.entity_id,
                        )
                    };
                    let viewer = &self.players[vi];
                    viewer.send(&add);
                    if let Some(d) = data {
                        viewer.send(&d);
                    }
                    viewer.send(&SetEquipment { entity_id, slots });
                    self.players[t].seen_slots.insert(vi);
                    self.players[t].seen_by.insert(viewer_uuid);
                    self.players[vi].tracks.insert(t);
                } else if !should && tracked {
                    self.players[vi].send(&RemoveEntities(vec![self.players[t].carry.entity_id]));
                    self.players[t].seen_slots.remove(vi);
                    self.players[t].seen_by.remove(&viewer_uuid);
                    self.players[vi].tracks.remove(t);
                }
            }
        }
    }

    pub(super) fn send_player_changes_unbatched(&mut self) {
        let n = self.players.len();
        for t in 0..n {
            // `hurtMarked`: the velocity goes to the player and everyone tracking it.
            if std::mem::take(&mut self.players[t].living.hurt_marked) {
                let vel = self.players[t].living.velocity;
                let id = self.players[t].carry.entity_id;
                let pk = SetEntityMotion { id, velocity: vel };
                self.players[t].send(&pk);
                let mut cache = VersionBodies::default();
                for (vi, o) in self.players.iter().enumerate() {
                    if !self.players[t].seen_slots.contains(vi) {
                        continue;
                    }
                    if let Some(body) =
                        cache.get_with(o.carry.version, || SetEntityMotion { id, velocity: vel })
                    {
                        o.carry.tx.send_body_shared(body);
                    }
                }
                self.notify_guard_velocity(t, vel);
            }
            if std::mem::take(&mut self.players[t].equipment_dirty) {
                let target = &self.players[t];
                let id = target.carry.entity_id;
                let mut cache = VersionBodies::default();
                for (vi, o) in self.players.iter().enumerate() {
                    if !target.seen_slots.contains(vi) {
                        continue;
                    }
                    let v = o.carry.version;
                    if let Some(body) = cache.get_with(v, || SetEquipment {
                        entity_id: id,
                        slots: self.player_equipment_slots(target, v),
                    }) {
                        o.carry.tx.send_body_shared(body);
                    }
                }
            }
            let p = &mut self.players[t];
            if p.data_dirty
                && let Some(data) = Self::player_data(p, p.carry.version)
            {
                p.send(&data);
            }
            if p.seen_slots.is_empty() {
                let (pos, yaw, pitch) = (p.pos, p.yaw, p.pitch);
                p.tracker.idle(pos, yaw, pitch, yaw);
                p.data_dirty = false;
                continue;
            }
            let ch = p
                .tracker
                .send_changes(p.pos, p.yaw, p.pitch, p.yaw, p.on_ground, p.data_dirty);
            if ch.send_data {
                p.data_dirty = false;
            }
            // Nothing to tell anyone this tick: skip the viewer walk entirely.
            if ch.movement == Movement::None && !ch.send_data && ch.head.is_none() {
                continue;
            }
            let p = &self.players[t];
            let id = p.carry.entity_id;
            let mut data_cache = VersionBodies::default();
            let mut head_cache = VersionBodies::default();
            let mut move_cache = VersionBodies::default();
            let mut sync_cache = VersionBodies::default();
            for (vi, o) in self.players.iter().enumerate() {
                if !p.seen_slots.contains(vi) {
                    continue;
                }
                let v = o.carry.version;
                match ch.movement {
                    Movement::None => {}
                    Movement::Pos(d) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityPos(MoveEntity {
                                id,
                                delta: Some(d),
                                rot: None,
                                on_ground: p.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::Rot(y, x) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityRot(MoveEntity {
                                id,
                                delta: None,
                                rot: Some((y, x)),
                                on_ground: p.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::PosRot(d, y, x) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityPosRot(MoveEntity {
                                id,
                                delta: Some(d),
                                rot: Some((y, x)),
                                on_ground: p.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::Sync => {
                        if v >= ProtocolVersion::V768 {
                            if let Some(body) = sync_cache.get_with(v, || EntityPositionSync {
                                id,
                                pos: p.pos,
                                delta: [0.0; 3],
                                yaw: p.yaw,
                                pitch: p.pitch,
                                head_yaw: p.yaw,
                                on_ground: p.on_ground,
                            }) {
                                o.carry.tx.send_body_shared(body);
                            }
                        } else if let Some(body) = sync_cache.get_with(v, || TeleportEntityLegacy {
                            id,
                            pos: p.pos,
                            yaw: pack_degrees(p.yaw),
                            pitch: pack_degrees(p.pitch),
                            on_ground: p.on_ground,
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                }
                if ch.send_data
                    && let Some(d) = Self::player_data(p, v)
                    && let Some(body) = data_cache.get_with(v, || d)
                {
                    o.carry.tx.send_body_shared(body);
                }
                if let Some(h) = ch.head
                    && let Some(body) = head_cache.get_with(v, || RotateHead { id, head_yaw: h })
                {
                    o.carry.tx.send_body_shared(body);
                }
            }
        }
    }
}
