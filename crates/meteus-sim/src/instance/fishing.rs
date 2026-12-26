//! Fishing rod (`FishingRodItem`) and bobber (`FishingHook`): casting, water bobbing,
//! hooking players (`DATA_HOOKED_ENTITY` = `entity_id + 1`), reeling pull, and durability.

use super::{Instance, Player};
use crate::hooks as hk;
use crate::menu::OFFHAND;
use crate::physics::{self, Aabb};
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_proto::ProtocolVersion;
use mc_proto::buf::pack_degrees;
use mc_proto::packets::combat::*;
use mc_proto::packets::play::*;
use mc_types::ChunkPos;
use std::collections::HashSet;
use uuid::Uuid;

const BOBBER_RANGE: i32 = 64;
const BOBBER_MAX_DIST2: f64 = 1024.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BobberState {
    Flying,
    Bobbing,
    Hooked,
}

pub(super) struct FishingBobber {
    pub(super) id: i32,
    uuid: Uuid,
    pub(super) owner: Uuid,
    origin: Option<hk::CombatScope>,
    owner_id: i32,
    pub(super) pos: [f64; 3],
    pub(super) vel: [f64; 3],
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    on_ground: bool,
    horizontal_collision: bool,
    state: BobberState,
    pub(super) hooked: Option<Uuid>,
    hooked_id: i32,
    life: i32,
    out_of_water_time: i32,
    pub(super) removed: bool,
    data_dirty: bool,
    tracker: EntityTracker,
    pub(super) seen_by: HashSet<Uuid>,
}

/// `Projectile.lerpRotation` (`Mth.lerp(0.2F, rotO, rot)` after wrapping to -180..180).
fn lerp_rotation(mut rot_o: f32, rot: f32) -> f32 {
    while rot - rot_o < -180.0 {
        rot_o -= 360.0;
    }
    while rot - rot_o >= 180.0 {
        rot_o += 360.0;
    }
    rot_o + 0.2 * (rot - rot_o)
}

impl FishingBobber {
    fn bbox(pos: [f64; 3]) -> Aabb {
        physics::entity_box(pos, 0.25, 0.25)
    }

    pub(super) fn metadata(&self) -> SetEntityData {
        let val = if self.hooked.is_some() && self.hooked_id > 0 {
            self.hooked_id + 1
        } else {
            0
        };
        SetEntityData {
            entity_id: self.id,
            entries: vec![DataEntry {
                index: 8,
                serializer: 1,
                value: DataValue::Int(val),
            }],
        }
    }
}

fn triangle(rng: &mut super::Rng, mean: f64, dev: f64) -> f64 {
    mean + dev * (rng.next_f64() - rng.next_f64())
}

impl Instance {
    fn holds_fishing_rod(p: &Player, g: &crate::globals::Globals) -> bool {
        let is_rod = |slot: usize| {
            let s = &p.inventory.items[slot];
            !s.is_empty() && g.items.info(s.item).name == "minecraft:fishing_rod"
        };
        is_rod(p.inventory.selected) || is_rod(OFFHAND)
    }

    /// `FishingRodItem.use`: casts a new bobber or retrieves an existing one.
    /// Returns `true` if the held item was `minecraft:fishing_rod`.
    pub(super) fn use_fishing_rod(&mut self, i: usize, hand: i32) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        if p.living.dead || p.game_mode == 3 {
            return false;
        }
        let slot = if hand == 1 { OFFHAND } else { p.inventory.selected };
        let stack = p.inventory.items[slot].clone();
        if stack.is_empty() || g.items.info(stack.item).name != "minecraft:fishing_rod" {
            return false;
        }
        let owner = p.uuid();
        if let Some(k) = self
            .fishing_bobbers
            .iter()
            .position(|b| b.owner == owner && !b.removed)
        {
            self.retrieve_bobber(i, k, slot);
            return true;
        }
        self.cast_bobber(i, hand, &stack);
        true
    }

    fn retrieve_bobber(&mut self, i: usize, k: usize, slot: usize) {
        let owner = self.players[i].uuid();
        let owner_pos = self.players[i].pos;
        let creative = self.players[i].game_mode == 1;
        let b_id = self.fishing_bobbers[k].id;
        let b_pos = self.fishing_bobbers[k].pos;
        let hooked = self.fishing_bobbers[k].hooked;
        let on_ground = self.fishing_bobbers[k].on_ground;
        let seen = self.fishing_bobbers[k].seen_by.clone();
        let mut durability = 0;
        if let Some(target_uuid) = hooked
            && let Some(t) = self.index(target_uuid)
        {
            let delta = [
                (owner_pos[0] - b_pos[0]) * 0.1,
                (owner_pos[1] - b_pos[1]) * 0.1,
                (owner_pos[2] - b_pos[2]) * 0.1,
            ];
            let tp = &mut self.players[t];
            tp.living.velocity = [
                tp.living.velocity[0] + delta[0],
                tp.living.velocity[1] + delta[1],
                tp.living.velocity[2] + delta[2],
            ];
            tp.living.hurt_marked = true;
            tp.send(&SetEntityMotion {
                id: tp.carry.entity_id,
                velocity: tp.living.velocity,
            });
            let ev = EntityEvent {
                entity_id: b_id,
                event: 31, // EntityEvent.FISHING_ROD_REEL_IN
            };
            for o in &self.players {
                if seen.contains(&o.uuid()) {
                    o.send(&ev);
                }
            }
            durability = 5;
        }
        // `retrieve`: a bobber resting on the ground always costs 2, even when hooked.
        if on_ground {
            durability = 2;
        }
        self.fishing_bobbers[k].removed = true;
        if let Some(i) = self.index(owner) {
            if !creative && durability > 0 {
                self.damage_slot(i, slot, durability);
            }
            let pitch = 0.4 / (self.rng.next_f32() * 0.4 + 0.8);
            self.play_sound(
                self.players[i].pos,
                "minecraft:entity.fishing_bobber.retrieve",
                6,
                1.0,
                pitch,
            );
        }
    }

    fn cast_bobber(&mut self, i: usize, hand: i32, stack: &crate::item::ItemStack) {
        let p = &self.players[i];
        let (owner, owner_id) = (p.uuid(), p.carry.entity_id);
        let (yaw, pitch, px, pz, eye_y) = (p.yaw, p.pitch, p.pos[0], p.pos[2], p.pos[1] + p.eye_height());
        let cos_y =
            mc_types::mth::cos((-yaw * mc_types::mth::DEG_TO_RAD - std::f32::consts::PI) as f64) as f64;
        let sin_y =
            mc_types::mth::sin((-yaw * mc_types::mth::DEG_TO_RAD - std::f32::consts::PI) as f64) as f64;
        let neg_cos_x = -(mc_types::mth::cos((-pitch * mc_types::mth::DEG_TO_RAD) as f64) as f64);
        let sin_x = mc_types::mth::sin((-pitch * mc_types::mth::DEG_TO_RAD) as f64) as f64;
        let pos = [px - sin_y * 0.3, eye_y, pz - cos_y * 0.3];
        let vx = -sin_y;
        let vy = (-(sin_x / neg_cos_x)).clamp(-5.0, 5.0);
        let vz = -cos_y;
        let len = (vx * vx + vy * vy + vz * vz).sqrt().max(1.0E-9);
        let vel = [
            vx * (0.6 / len + triangle(&mut self.rng, 0.5, 0.0103365)),
            vy * (0.6 / len + triangle(&mut self.rng, 0.5, 0.0103365)),
            vz * (0.6 / len + triangle(&mut self.rng, 0.5, 0.0103365)),
        ];
        let h = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        let byaw = vel[0].atan2(vel[2]).to_degrees() as f32;
        let bpitch = vel[1].atan2(h).to_degrees() as f32;
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        let mut ev = hk::PlayerLaunchProjectile {
            player: owner,
            projectile: id,
            hand,
            item: stack.clone(),
            velocity: vel,
            consume: false,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled || self.index(owner).is_none() || !ev.velocity.iter().all(|v| v.is_finite()) {
            return;
        }
        let mut launch = hk::ProjectileLaunch {
            projectile: id,
            owner: Some(owner),
            entity_type: "minecraft:fishing_bobber",
            pos,
            velocity: ev.velocity,
            cancelled: false,
        };
        self.fire(&mut launch);
        if launch.cancelled || self.index(owner).is_none() {
            return;
        }
        let vel = launch.velocity;
        let origin = self.combat_scope(owner);
        self.fishing_bobbers.push(FishingBobber {
            id,
            uuid,
            owner,
            origin,
            owner_id,
            pos: launch.pos,
            vel,
            yaw: byaw,
            pitch: bpitch,
            on_ground: false,
            horizontal_collision: false,
            state: BobberState::Flying,
            hooked: None,
            hooked_id: 0,
            life: 0,
            out_of_water_time: 0,
            removed: false,
            data_dirty: false,
            tracker: EntityTracker::new(5, launch.pos, byaw, bpitch, 0.0, false).tracking_delta(vel),
            seen_by: HashSet::new(),
        });
        let idx = self.fishing_bobbers.len() - 1;
        self.track_fishing_bobber(idx);
        let pitch_s = 0.4 / (self.rng.next_f32() * 0.4 + 0.8);
        self.play_sound(
            self.players[self.index(owner).unwrap()].pos,
            "minecraft:entity.fishing_bobber.throw",
            6,
            0.5,
            pitch_s,
        );
    }

    pub(super) fn tick_fishing_bobbers(&mut self) {
        let g = self.globals.clone();
        let blocks = self.maps.blocks.clone();
        for k in 0..self.fishing_bobbers.len() {
            if self.fishing_bobbers[k].removed {
                continue;
            }
            let owner_uuid = self.fishing_bobbers[k].owner;
            let Some(oi) = self.index(owner_uuid) else {
                self.fishing_bobbers[k].removed = true;
                continue;
            };
            let op = &self.players[oi];
            if op.living.dead
                || op.game_mode == 3
                || !Self::holds_fishing_rod(op, &g)
                || (0..3)
                    .map(|a| (op.pos[a] - self.fishing_bobbers[k].pos[a]).powi(2))
                    .sum::<f64>()
                    > BOBBER_MAX_DIST2
            {
                self.fishing_bobbers[k].removed = true;
                continue;
            }
            if self.fishing_bobbers[k].on_ground {
                self.fishing_bobbers[k].life += 1;
                if self.fishing_bobbers[k].life >= 1200 {
                    self.fishing_bobbers[k].removed = true;
                    continue;
                }
            } else {
                self.fishing_bobbers[k].life = 0;
            }
            match self.fishing_bobbers[k].state {
                BobberState::Hooked => {
                    let target = self.fishing_bobbers[k]
                        .hooked
                        .and_then(|u| self.index(u))
                        .filter(|&ti| {
                            let tp = &self.players[ti];
                            !tp.living.dead && tp.game_mode != 3 && !tp.hidden_from.contains(&owner_uuid)
                        });
                    if let Some(ti) = target {
                        let tp = &self.players[ti];
                        let b = &mut self.fishing_bobbers[k];
                        b.pos = [tp.pos[0], tp.pos[1] + tp.height() * 0.8, tp.pos[2]];
                        b.vel = [0.0; 3];
                        b.tracker.needs_sync = true;
                    } else {
                        // `setHookedEntity(null); state = FLYING; return;` (physics resumes next tick).
                        let b = &mut self.fishing_bobbers[k];
                        b.hooked = None;
                        b.hooked_id = 0;
                        b.data_dirty = true;
                        b.state = BobberState::Flying;
                    }
                    continue;
                }
                BobberState::Flying => {
                    // `if (hookedIn != null) { setDeltaMovement(ZERO); state = HOOKED; return; }`
                    if self.fishing_bobbers[k].hooked.is_some() {
                        let b = &mut self.fishing_bobbers[k];
                        b.vel = [0.0; 3];
                        b.state = BobberState::Hooked;
                        continue;
                    }
                    let bp = [
                        self.fishing_bobbers[k].pos[0].floor() as i32,
                        self.fishing_bobbers[k].pos[1].floor() as i32,
                        self.fishing_bobbers[k].pos[2].floor() as i32,
                    ];
                    let fluid_h = blocks
                        .info(self.world.block(bp[0], bp[1], bp[2]))
                        .fluid
                        .filter(|f| !f.lava)
                        .map_or(0.0f32, |f| f.height);
                    if fluid_h > 0.0 {
                        // Entering water: damp the movement, switch to BOBBING and skip the rest
                        // of this tick.
                        let b = &mut self.fishing_bobbers[k];
                        b.vel = [b.vel[0] * 0.3, b.vel[1] * 0.2, b.vel[2] * 0.3];
                        b.state = BobberState::Bobbing;
                        continue;
                    }
                    // `checkCollision()` in FLYING runs before gravity is applied this tick.
                    let from = self.fishing_bobbers[k].pos;
                    let vel = self.fishing_bobbers[k].vel;
                    let to = [from[0] + vel[0], from[1] + vel[1], from[2] + vel[2]];
                    let origin = self.fishing_bobbers[k].origin;
                    let mut hit_target: Option<(Uuid, i32, f64)> = None;
                    for o in &self.players {
                        if o.uuid() == owner_uuid
                            || o.living.dead
                            || o.game_mode == 3
                            || o.hidden_from.contains(&owner_uuid)
                            || !self.can_affect(Some(owner_uuid), origin, o.uuid(), false)
                        {
                            continue;
                        }
                        let box_ = physics::entity_box(o.pos, 0.6, o.height());
                        let inside = (0..3).all(|a| from[a] >= box_[a] && from[a] <= box_[a + 3]);
                        let f = if inside {
                            Some(0.0)
                        } else {
                            physics::segment_box(from, to, &box_).map(|(f, _)| f)
                        };
                        if let Some(f) = f
                            && hit_target.is_none_or(|(_, _, bf)| f < bf)
                        {
                            hit_target = Some((o.uuid(), o.carry.entity_id, f));
                        }
                    }
                    let block_hit = physics::clip_blocks(&self.world, &blocks, from, to);
                    let block_f = block_hit.map(|(pt, _, _)| {
                        let d2 = (0..3).map(|a| (pt[a] - from[a]).powi(2)).sum::<f64>();
                        let tot2 = (0..3).map(|a| (to[a] - from[a]).powi(2)).sum::<f64>();
                        if tot2 < 1.0E-12 { 1.0 } else { (d2 / tot2).sqrt() }
                    });
                    if let Some((tu, tid, ef)) = hit_target
                        && block_f.is_none_or(|bf| ef <= bf)
                    {
                        // The hook records the entity; FLYING movement still runs this tick.
                        let b = &mut self.fishing_bobbers[k];
                        b.hooked = Some(tu);
                        b.hooked_id = tid;
                        b.data_dirty = true;
                    }
                }
                BobberState::Bobbing => {
                    let b = &mut self.fishing_bobbers[k];
                    let bp = [
                        b.pos[0].floor() as i32,
                        b.pos[1].floor() as i32,
                        b.pos[2].floor() as i32,
                    ];
                    let fluid_h = blocks
                        .info(self.world.block(bp[0], bp[1], bp[2]))
                        .fluid
                        .filter(|f| !f.lava)
                        .map_or(0.0f32, |f| f.height);
                    let mut d = b.pos[1] + b.vel[1] - bp[1] as f64 - fluid_h as f64;
                    if d.abs() < 0.01 {
                        d += d.signum() * 0.1;
                    }
                    let r = self.rng.next_f32() as f64;
                    b.vel = [b.vel[0] * 0.9, b.vel[1] - d * r * 0.2, b.vel[2] * 0.9];
                    if fluid_h > 0.0 {
                        b.out_of_water_time = b.out_of_water_time.saturating_sub(1);
                    } else {
                        b.out_of_water_time = (b.out_of_water_time + 1).min(10);
                    }
                }
            }
            let b = &mut self.fishing_bobbers[k];
            let bp = [
                b.pos[0].floor() as i32,
                b.pos[1].floor() as i32,
                b.pos[2].floor() as i32,
            ];
            let water_block = blocks
                .info(self.world.block(bp[0], bp[1], bp[2]))
                .fluid
                .is_some_and(|f| !f.lava);
            if !water_block && !b.on_ground && b.hooked.is_none() {
                b.vel[1] -= 0.03;
            }
            let want = b.vel;
            let mv = physics::collide(&self.world, &blocks, FishingBobber::bbox(b.pos), want);
            b.pos = [b.pos[0] + mv[0], b.pos[1] + mv[1], b.pos[2] + mv[2]];
            b.on_ground = (mv[1] - want[1]).abs() > 1.0E-7 && want[1] < 0.0;
            b.horizontal_collision = (mv[0] - want[0]).abs() > 1.0E-7 || (mv[2] - want[2]).abs() > 1.0E-7;
            // `Entity.move`: the colliding horizontal axes are zeroed before `updateRotation`.
            if (mv[0] - want[0]).abs() > 1.0E-7 {
                b.vel[0] = 0.0;
            }
            if (mv[2] - want[2]).abs() > 1.0E-7 {
                b.vel[2] = 0.0;
            }
            let h = (b.vel[0] * b.vel[0] + b.vel[2] * b.vel[2]).sqrt();
            let target_pitch = (b.vel[1].atan2(h) as f32) * (180.0 / std::f32::consts::PI);
            let target_yaw = (b.vel[0].atan2(b.vel[2]) as f32) * (180.0 / std::f32::consts::PI);
            b.pitch = lerp_rotation(b.pitch, target_pitch);
            b.yaw = lerp_rotation(b.yaw, target_yaw);
            if b.state == BobberState::Flying && (b.on_ground || b.horizontal_collision) {
                b.vel = [0.0; 3];
            }
            b.vel = [b.vel[0] * 0.92, b.vel[1] * 0.92, b.vel[2] * 0.92];
        }
    }

    fn track_fishing_bobber(&mut self, k: usize) {
        for vi in 0..self.players.len() {
            let b = &self.fishing_bobbers[k];
            let viewer = &self.players[vi];
            let chunk = ChunkPos::new((b.pos[0].floor() as i32) >> 4, (b.pos[2].floor() as i32) >> 4);
            let should = in_range(viewer.pos, b.pos, BOBBER_RANGE, self.view_distance)
                && viewer.view.sent.contains(&chunk);
            let tracked = b.seen_by.contains(&viewer.uuid());
            if should && !tracked {
                let v = viewer.carry.version;
                let et = self.entity_type_id(v, "minecraft:fishing_bobber");
                viewer.send(&AddEntity {
                    id: b.id,
                    uuid: b.uuid,
                    entity_type: et,
                    pos: b.pos,
                    velocity: b.vel,
                    pitch: pack_degrees(b.pitch),
                    yaw: pack_degrees(b.yaw),
                    head_yaw: pack_degrees(b.yaw),
                    data: b.owner_id,
                });
                if b.hooked.is_some() {
                    viewer.send(&b.metadata());
                }
                let u = viewer.uuid();
                self.fishing_bobbers[k].seen_by.insert(u);
            } else if !should && tracked {
                viewer.send(&RemoveEntities(vec![b.id]));
                let u = viewer.uuid();
                self.fishing_bobbers[k].seen_by.remove(&u);
            }
        }
    }

    pub(super) fn track_fishing_bobbers(&mut self) {
        let mut k = 0;
        while k < self.fishing_bobbers.len() {
            if self.fishing_bobbers[k].removed {
                let b = self.fishing_bobbers.swap_remove(k);
                let gone = RemoveEntities(vec![b.id]);
                for o in &self.players {
                    if b.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.fishing_bobbers.len() {
            self.track_fishing_bobber(k);
        }
        for k in 0..self.fishing_bobbers.len() {
            let b = &mut self.fishing_bobbers[k];
            if b.seen_by.is_empty() {
                let (pos, vel, yaw, pitch) = (b.pos, b.vel, b.yaw, b.pitch);
                b.tracker.idle_moving(pos, yaw, pitch, yaw, vel);
                b.data_dirty = false;
                continue;
            }
            let dirty = std::mem::take(&mut b.data_dirty);
            let ch = b
                .tracker
                .send_changes_moving(b.pos, b.yaw, b.pitch, b.yaw, b.on_ground, dirty, b.vel);
            let b = &self.fishing_bobbers[k];
            let meta = ch.send_data.then(|| b.metadata());
            for o in &self.players {
                if !b.seen_by.contains(&o.uuid()) {
                    continue;
                }
                let id = b.id;
                if let Some(m) = ch.motion {
                    o.send(&SetEntityMotion { id, velocity: m });
                }
                match ch.movement {
                    Movement::None => {}
                    Movement::Pos(d) => o.send(&MoveEntityPos(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: None,
                        on_ground: b.on_ground,
                    })),
                    Movement::Rot(y, x) => o.send(&MoveEntityRot(MoveEntity {
                        id,
                        delta: None,
                        rot: Some((y, x)),
                        on_ground: b.on_ground,
                    })),
                    Movement::PosRot(d, y, x) => o.send(&MoveEntityPosRot(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: Some((y, x)),
                        on_ground: b.on_ground,
                    })),
                    Movement::Sync => {
                        if o.carry.version >= ProtocolVersion::V768 {
                            o.send(&EntityPositionSync {
                                id,
                                pos: b.pos,
                                delta: b.vel,
                                yaw: b.yaw,
                                pitch: b.pitch,
                                on_ground: b.on_ground,
                            });
                        } else {
                            o.send(&TeleportEntityLegacy {
                                id,
                                pos: b.pos,
                                yaw: pack_degrees(b.yaw),
                                pitch: pack_degrees(b.pitch),
                                on_ground: b.on_ground,
                            });
                        }
                    }
                }
                if let Some(m) = &meta {
                    o.send(m);
                }
            }
        }
    }
}
