//! Experience: levels and points (`Player.giveExperiencePoints/Levels`), experience orbs
//! (`ExperienceOrb.award` with the 40-group merge on spawn, gravity, following the nearest
//! player, Mending repair on pickup), and where experience comes from here: ores, furnaces,
//! grindstones, death, bottles o' enchanting. The METEUS servers pick up orbs with no delay
//! (Paper `exp-pickup-delay-ticks: 0`): a touched orb gives all its merged value at once.

use super::Instance;
use crate::item::{Comp, CompKind};
use crate::living::enchantments;
use crate::physics;
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_proto::ProtocolVersion;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use uuid::Uuid;

/// Spigot `entity-tracking-range.misc`.
const ORB_RANGE: i32 = 96;
const ORB_LIFETIME: i32 = 6000;

pub struct Orb {
    pub id: i32,
    uuid: Uuid,
    pub pos: [f64; 3],
    pub(super) vel: [f64; 3],
    value: i32,
    /// Orbs merged into this one on spawn (`count`).
    pub(super) count: i32,
    age: i32,
    /// `Entity.tickCount`: incremented before the tick body (the merge scan runs at 1, 21, 41...).
    tick_count: i32,
    on_ground: bool,
    following: Option<Uuid>,
    pub(super) removed: bool,
    tracker: EntityTracker,
    pub(super) seen_by: super::Viewers,
}

/// `ExperienceOrb.getExperienceValue`: the largest standard orb size up to `amount`.
fn orb_size(amount: i32) -> i32 {
    for s in [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3] {
        if amount >= s {
            return s;
        }
    }
    1
}

/// `Player.getXpNeededForNextLevel`.
pub fn xp_needed(level: i32) -> i32 {
    if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}

impl Instance {
    pub(super) fn send_experience(&self, i: usize) {
        let x = &self.players[i].carry.xp;
        self.players[i].send(&SetExperience {
            progress: x.progress,
            level: x.level,
            total: x.total,
        });
    }

    /// `Player.giveExperiencePoints`.
    pub fn give_experience_points(&mut self, player: Uuid, points: i32) {
        let Some(i) = self.index(player) else { return };
        let tick = self.ticks;
        // `giveExperienceLevels(1)` runs for every level in the loop, so a 4 -> 6 jump plays
        // the level 5 sound; the 100-tick cooldown keeps it to at most one sound per call.
        let mut sound_level: Option<i32> = None;
        {
            let x = &mut self.players[i].carry.xp;
            x.progress += points as f32 / xp_needed(x.level) as f32;
            x.total = x.total.saturating_add(points).max(0);
            while x.progress < 0.0 {
                let f = x.progress * xp_needed(x.level) as f32;
                x.level -= 1;
                if x.level < 0 {
                    // `giveExperienceLevels(-1)` at level 0 resets progress and total.
                    x.level = 0;
                    x.progress = 0.0;
                    x.total = 0;
                } else {
                    x.progress = 1.0 + f / xp_needed(x.level) as f32;
                }
            }
            while x.progress >= 1.0 {
                x.progress = (x.progress - 1.0) * xp_needed(x.level) as f32;
                x.level += 1;
                if x.level % 5 == 0 && x.last_level_up < tick.saturating_sub(100) {
                    x.last_level_up = tick;
                    sound_level = Some(x.level);
                }
                x.progress /= xp_needed(x.level) as f32;
            }
        }
        if let Some(level) = sound_level {
            let f = if level > 30 { 1.0 } else { level as f32 / 30.0 };
            let pos = self.players[i].pos;
            self.play_sound(pos, "minecraft:entity.player.levelup", 7, f * 0.75, 1.0);
        }
        self.send_experience(i);
    }

    /// `Player.giveExperienceLevels` (negative = spend).
    pub fn give_experience_levels(&mut self, player: Uuid, levels: i32) {
        let Some(i) = self.index(player) else { return };
        {
            let x = &mut self.players[i].carry.xp;
            x.level = x.level.saturating_add(levels);
            if x.level < 0 {
                x.level = 0;
                x.progress = 0.0;
                x.total = 0;
            }
        }
        if levels > 0 {
            self.level_up_sound(i);
        }
        self.send_experience(i);
    }

    fn level_up_sound(&mut self, i: usize) {
        let p = &mut self.players[i];
        let level = p.carry.xp.level;
        if level % 5 == 0 && (p.carry.xp.last_level_up as i64) < self.ticks as i64 - 100 {
            p.carry.xp.last_level_up = self.ticks;
            let f = if level > 30 { 1.0 } else { level as f32 / 30.0 };
            let pos = p.pos;
            self.play_sound(pos, "minecraft:entity.player.levelup", 7, f * 0.75, 1.0);
        }
    }

    /// `ExperienceOrb.award`: standard orb sizes, merged into a nearby orb of the same
    /// value in the same group (`id % 40`) when there is one.
    pub fn award_experience(&mut self, pos: [f64; 3], mut amount: i32) {
        while amount > 0 {
            let v = orb_size(amount);
            amount -= v;
            let group = self.rng.next_int(40);
            let area = [
                pos[0] - 0.5,
                pos[1] - 0.5,
                pos[2] - 0.5,
                pos[0] + 0.5,
                pos[1] + 0.5,
                pos[2] + 0.5,
            ];
            if let Some(o) = self.orbs.iter_mut().find(|o| {
                !o.removed
                    && o.value == v
                    && (o.id - group).rem_euclid(40) == 0
                    && physics::intersects(&physics::entity_box(o.pos, 0.5, 0.5), &area)
            }) {
                o.count += 1;
                o.age = 0;
                continue;
            }
            let id = self.globals.allocate_entity_ids(1);
            let uuid = Uuid::from_u128(
                ((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_9000_0000_0000,
            );
            // `new ExperienceOrb(level, x, y, z, value)`: a random hop.
            let vel = [
                (self.rng.next_f64() * 0.2 - 0.1) * 2.0,
                self.rng.next_f64() * 0.2 * 2.0,
                (self.rng.next_f64() * 0.2 - 0.1) * 2.0,
            ];
            self.orbs.push(Orb {
                id,
                uuid,
                pos,
                vel,
                value: v,
                count: 1,
                age: 0,
                tick_count: 0,
                on_ground: false,
                following: None,
                removed: false,
                tracker: EntityTracker::new(20, pos, 0.0, 0.0, 0.0, false).tracking_delta(vel),
                seen_by: super::Viewers::default(),
            });
        }
    }

    /// `ExperienceOrb.tick` for every orb.
    pub(super) fn tick_orbs(&mut self) {
        let blocks = self.maps.blocks.clone();
        for k in 0..self.orbs.len() {
            if self.orbs[k].removed {
                continue;
            }
            self.orbs[k].tick_count += 1;
            let pos = self.orbs[k].pos;
            let bb = physics::entity_box(pos, 0.5, 0.5);
            let stuck = physics::colliding(&self.world, &blocks, bb);
            let feet = self.block_at(BlockPos::new(
                pos[0].floor() as i32,
                pos[1].floor() as i32,
                pos[2].floor() as i32,
            ));
            let fluid = blocks.info(feet).fluid;
            // `isEyeInFluid(WATER)`: `Entity.updateFluidOnEyes` tests the held fluid at the eye
            // position (height * 0.85 above the feet).
            let eye_y = pos[1] + 0.5 * 0.85;
            let eye_block_y = eye_y.floor() as i32;
            let eye_fluid = blocks
                .info(
                    self.world
                        .block(pos[0].floor() as i32, eye_block_y, pos[2].floor() as i32),
                )
                .fluid;
            let underwater =
                eye_fluid.is_some_and(|f| !f.lava && eye_block_y as f64 + f.height as f64 > eye_y);
            {
                let o = &mut self.orbs[k];
                physics::apply_fluid_current(&self.world, &blocks, bb, false, &mut o.vel);
                if underwater {
                    // `setUnderwaterMovement`.
                    o.vel = [o.vel[0] * 0.99, (o.vel[1] + 5.0E-4).min(0.06), o.vel[2] * 0.99];
                } else if !stuck {
                    o.vel[1] -= 0.03;
                }
                if fluid.is_some_and(|f| f.lava) {
                    o.vel = [
                        (self.rng.next_f32() - self.rng.next_f32()) as f64 * 0.2,
                        0.2,
                        (self.rng.next_f32() - self.rng.next_f32()) as f64 * 0.2,
                    ];
                }
            }
            // `scanForMerges`: at tickCount 1, 21, 41... absorb orbs of the same value in the
            // same id % 40 group within 0.5 blocks of this orb's bounding box.
            if self.orbs[k].tick_count % 20 == 1 {
                let id = self.orbs[k].id;
                let value = self.orbs[k].value;
                let area = physics::inflate(bb, 0.5, 0.5, 0.5);
                let mut count = self.orbs[k].count;
                let mut age = self.orbs[k].age;
                for j in 0..self.orbs.len() {
                    if j == k || self.orbs[j].removed {
                        continue;
                    }
                    if self.orbs[j].value == value
                        && (self.orbs[j].id - id) % 40 == 0
                        && physics::intersects(&area, &physics::entity_box(self.orbs[j].pos, 0.5, 0.5))
                    {
                        count += self.orbs[j].count;
                        age = age.min(self.orbs[j].age);
                        self.orbs[j].removed = true;
                    }
                }
                self.orbs[k].count = count;
                self.orbs[k].age = age;
            }
            // `followNearbyPlayer`: the nearest player within 8 blocks. A living chosen player
            // is kept while within 8 blocks even if it dies; only spectators and distance reset it.
            let following = self.orbs[k].following;
            let keep = following.and_then(|u| self.index(u)).filter(|&i| {
                let p = &self.players[i];
                p.game_mode != 3 && !p.invisible_override && dist2(p.pos, pos) <= 64.0
            });
            let target = keep.or_else(|| {
                self.players
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.game_mode != 3
                            && !p.invisible_override
                            && !p.living.dead
                            && dist2(p.pos, pos) < 64.0
                    })
                    .min_by(|a, b| dist2(a.1.pos, pos).total_cmp(&dist2(b.1.pos, pos)))
                    .map(|(i, _)| i)
            });
            self.orbs[k].following = target.map(|i| self.players[i].uuid());
            if let Some(i) = target {
                let p = &self.players[i];
                let eye = p.eye_height();
                let d = [
                    p.pos[0] - pos[0],
                    p.pos[1] + eye / 2.0 - pos[1],
                    p.pos[2] - pos[2],
                ];
                let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let len = len2.sqrt();
                if len > 1.0E-5 {
                    let f = 1.0 - len / 8.0;
                    let s = f * f * 0.1 / len;
                    let o = &mut self.orbs[k];
                    o.vel = [o.vel[0] + d[0] * s, o.vel[1] + d[1] * s, o.vel[2] + d[2] * s];
                }
            }
            // `Entity.moveTowardsClosestSpace`: push an orb that is buried in blocks towards the
            // closest face that is not a full collision block.
            if target.is_none() && stuck {
                let vel = self.orbs[k].vel;
                let next = [
                    bb[0] + vel[0],
                    bb[1] + vel[1],
                    bb[2] + vel[2],
                    bb[3] + vel[0],
                    bb[4] + vel[1],
                    bb[5] + vel[2],
                ];
                if physics::colliding(&self.world, &blocks, next) {
                    let x = pos[0];
                    let y = pos[1] + 0.25;
                    let z = pos[2];
                    let bx = x.floor() as i32;
                    let by = y.floor() as i32;
                    let bz = z.floor() as i32;
                    let delta = [x - bx as f64, y - by as f64, z - bz as f64];
                    let full = |dx: i32, dy: i32, dz: i32| {
                        blocks
                            .info(self.world.block(bx + dx, by + dy, bz + dz))
                            .collision_full_block
                    };
                    // NORTH, SOUTH, WEST, EAST, UP; UP is the fallback.
                    let (mut axis, mut step) = (1usize, 1.0f64);
                    let mut closest = f64::MAX;
                    if !full(0, 0, -1) && delta[2] < closest {
                        closest = delta[2];
                        (axis, step) = (2, -1.0);
                    }
                    if !full(0, 0, 1) && 1.0 - delta[2] < closest {
                        closest = 1.0 - delta[2];
                        (axis, step) = (2, 1.0);
                    }
                    if !full(-1, 0, 0) && delta[0] < closest {
                        closest = delta[0];
                        (axis, step) = (0, -1.0);
                    }
                    if !full(1, 0, 0) && 1.0 - delta[0] < closest {
                        closest = 1.0 - delta[0];
                        (axis, step) = (0, 1.0);
                    }
                    if !full(0, 1, 0) && 1.0 - delta[1] < closest {
                        (axis, step) = (1, 1.0);
                    }
                    let speed = self.rng.next_f32() as f64 * 0.2 + 0.1;
                    let o = &mut self.orbs[k];
                    let scaled = [o.vel[0] * 0.75, o.vel[1] * 0.75, o.vel[2] * 0.75];
                    o.vel = scaled;
                    o.vel[axis] = step * speed;
                    o.tracker.needs_sync = true;
                }
            }
            let o = &mut self.orbs[k];
            let want = o.vel;
            let fall_speed = want[1];
            let mv = physics::collide(&self.world, &blocks, physics::entity_box(o.pos, 0.5, 0.5), want);
            o.pos = [o.pos[0] + mv[0], o.pos[1] + mv[1], o.pos[2] + mv[2]];
            let vertical = (mv[1] - want[1]).abs() > 1.0E-7;
            o.on_ground = vertical && want[1] < 0.0;
            // `Entity.move` zeroes only the velocity component of a horizontal collision.
            if (mv[0] - want[0]).abs() > 1.0E-7 {
                o.vel[0] = 0.0;
            }
            if (mv[2] - want[2]).abs() > 1.0E-7 {
                o.vel[2] = 0.0;
            }
            let mut f = 0.98;
            if o.on_ground {
                let below = self.world.block(
                    o.pos[0].floor() as i32,
                    (o.pos[1] - 1.0).floor() as i32,
                    o.pos[2].floor() as i32,
                );
                f = blocks.block_of(below).friction as f64 * 0.98;
            }
            o.vel = [o.vel[0] * f, o.vel[1] * f, o.vel[2] * f];
            // `verticalCollisionBelow && fallSpeed < -getGravity()`: bounce to -fallSpeed * 0.4.
            if o.on_ground && fall_speed < -0.03 {
                o.vel[1] = -fall_speed * 0.4;
            }
            o.age += 1;
            if o.age >= ORB_LIFETIME || o.pos[1] < self.world.dim.min_y() as f64 - 64.0 {
                o.removed = true;
            }
        }
    }

    /// `Player.touch` of orbs: one random touching orb per player and tick.
    pub(super) fn pickup_orbs(&mut self) {
        for i in 0..self.players.len() {
            let p = &self.players[i];
            if p.game_mode == 3 || p.invisible_override || p.living.dead {
                continue;
            }
            let h = p.height();
            let reach = physics::inflate(physics::entity_box(p.pos, 0.6, h), 1.0, 0.5, 1.0);
            let touching: Vec<usize> = (0..self.orbs.len())
                .filter(|&k| {
                    !self.orbs[k].removed
                        && physics::intersects(&reach, &physics::entity_box(self.orbs[k].pos, 0.5, 0.5))
                })
                .collect();
            if touching.is_empty() {
                continue;
            }
            let k = touching[self.rng.next_int(touching.len() as i32) as usize];
            let uuid = self.players[i].uuid();
            let collector = self.players[i].carry.entity_id;
            let (id, value, count) = (self.orbs[k].id, self.orbs[k].value, self.orbs[k].count);
            let take = TakeItemEntity {
                item: id,
                collector,
                amount: 1,
            };
            for o in &self.players {
                if self.orbs[k].seen_by.contains(&o.uuid()) || o.carry.entity_id == collector {
                    o.send(&take);
                }
            }
            self.orbs[k].removed = true;
            for _ in 0..count {
                let left = self.repair_with_xp(uuid, value);
                if left > 0 {
                    self.give_experience_points(uuid, left);
                }
            }
        }
    }

    /// `ExperienceOrb.repairPlayerItems`: Mending repairs a random damaged item it is on,
    /// 2 durability per point; returns the points left.
    pub(super) fn repair_with_xp(&mut self, player: Uuid, value: i32) -> i32 {
        let Some(i) = self.index(player) else { return value };
        let slots: Vec<usize> = {
            let inv = &self.players[i].inventory;
            [inv.selected, crate::menu::OFFHAND, 36, 37, 38, 39]
                .into_iter()
                .filter(|&s| {
                    let st = &inv.items[s];
                    let dmg = match st.get(CompKind::Damage) {
                        Some(Comp::Damage(d)) => *d,
                        _ => 0,
                    };
                    !st.is_empty()
                        && dmg > 0
                        && enchantments(st).iter().any(|(k, _)| k == "minecraft:mending")
                })
                .collect()
        };
        if slots.is_empty() {
            return value;
        }
        let s = slots[self.rng.next_int(slots.len() as i32) as usize];
        let st = &mut self.players[i].inventory.items[s];
        let dmg = match st.get(CompKind::Damage) {
            Some(Comp::Damage(d)) => *d,
            _ => 0,
        };
        let durability = value * 2;
        let fixed = durability.min(dmg);
        st.set(Comp::Damage(dmg - fixed));
        if fixed > 0 && durability > 0 {
            let left = value - fixed * value / durability;
            if left > 0 {
                return self.repair_with_xp(player, left);
            }
        }
        0
    }

    pub(super) fn track_orbs(&mut self) {
        let mut k = 0;
        while k < self.orbs.len() {
            if self.orbs[k].removed {
                let o = self.orbs.swap_remove(k);
                let gone = RemoveEntities(vec![o.id]);
                for p in &self.players {
                    if o.seen_by.contains(&p.uuid()) {
                        p.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.orbs.len() {
            for vi in 0..self.players.len() {
                let (o, viewer) = (&self.orbs[k], &self.players[vi]);
                let chunk = ChunkPos::new((o.pos[0].floor() as i32) >> 4, (o.pos[2].floor() as i32) >> 4);
                let should = in_range(viewer.pos, o.pos, ORB_RANGE, self.view_distance)
                    && viewer.view.sent.contains(&chunk);
                let tracked = o.seen_by.contains(&viewer.uuid());
                let v = viewer.carry.version;
                if should && !tracked {
                    if v >= ProtocolVersion::V770 {
                        viewer.send(&AddEntity {
                            id: o.id,
                            uuid: o.uuid,
                            entity_type: self.entity_type_id(v, "minecraft:experience_orb"),
                            pos: o.pos,
                            velocity: o.vel,
                            pitch: 0,
                            yaw: 0,
                            head_yaw: 0,
                            data: 0,
                        });
                        viewer.send(&SetEntityData {
                            entity_id: o.id,
                            entries: vec![DataEntry {
                                index: 8,
                                serializer: 1,
                                value: DataValue::Int(o.value),
                            }],
                        });
                    } else {
                        viewer.send(&AddExperienceOrb {
                            id: o.id,
                            pos: o.pos,
                            value: o.value.min(i16::MAX as i32) as i16,
                        });
                    }
                    let u = viewer.uuid();
                    self.orbs[k].seen_by.insert(u);
                } else if !should && tracked {
                    viewer.send(&RemoveEntities(vec![o.id]));
                    let u = viewer.uuid();
                    self.orbs[k].seen_by.remove(&u);
                }
            }
        }
        for k in 0..self.orbs.len() {
            let o = &mut self.orbs[k];
            if o.seen_by.is_empty() {
                let (pos, vel) = (o.pos, o.vel);
                o.tracker.idle_moving(pos, 0.0, 0.0, 0.0, vel);
                continue;
            }
            let ch = o
                .tracker
                .send_changes_moving(o.pos, 0.0, 0.0, 0.0, o.on_ground, false, o.vel);
            let o = &self.orbs[k];
            for p in &self.players {
                if !o.seen_by.contains(&p.uuid()) {
                    continue;
                }
                if let Some(m) = ch.motion {
                    p.send(&SetEntityMotion {
                        id: o.id,
                        velocity: m,
                    });
                }
                match ch.movement {
                    Movement::None | Movement::Rot(..) => {}
                    Movement::Pos(d) | Movement::PosRot(d, ..) => p.send(&MoveEntityPos(MoveEntity {
                        id: o.id,
                        delta: Some(d),
                        rot: None,
                        on_ground: o.on_ground,
                    })),
                    Movement::Sync => {
                        if p.carry.version >= ProtocolVersion::V768 {
                            p.send(&EntityPositionSync {
                                id: o.id,
                                pos: o.pos,
                                delta: o.vel,
                                yaw: 0.0,
                                pitch: 0.0,
                                head_yaw: 0.0,
                                on_ground: o.on_ground,
                            });
                        } else {
                            p.send(&TeleportEntityLegacy {
                                id: o.id,
                                pos: o.pos,
                                yaw: 0,
                                pitch: 0,
                                on_ground: o.on_ground,
                            });
                        }
                    }
                }
            }
        }
    }

    /// `DropExperienceBlock` / `RedStoneOreBlock.spawnAfterBreak`: ore experience for a
    /// player breaking without Silk Touch.
    pub(super) fn ore_experience(&mut self, pos: BlockPos, block: &str, tool: &crate::item::ItemStack) {
        if crate::mining::enchantment_level(tool, "minecraft:silk_touch") > 0 {
            return;
        }
        let name = block
            .trim_start_matches("minecraft:")
            .trim_start_matches("deepslate_");
        let (lo, hi) = match name {
            "coal_ore" => (0, 2),
            "diamond_ore" | "emerald_ore" => (3, 7),
            "lapis_ore" | "nether_quartz_ore" => (2, 5),
            "nether_gold_ore" => (0, 1),
            "redstone_ore" => (1, 5),
            "sculk" => (1, 1),
            "sculk_catalyst" | "sculk_shrieker" | "sculk_sensor" => (5, 5),
            "spawner" => {
                let n = 15 + self.rng.next_int(15) + self.rng.next_int(15);
                (n, n)
            }
            _ => return,
        };
        let n = lo + self.rng.next_int(hi - lo + 1);
        if n > 0 {
            self.award_experience([pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5], n);
        }
    }

    /// `AbstractFurnaceBlockEntity.createExperience`: whole points plus the fraction by chance.
    pub(super) fn award_fractional(&mut self, pos: [f64; 3], xp: f32) {
        let mut n = xp.floor() as i32;
        let frac = xp - xp.floor();
        if frac > 0.0 && self.rng.next_f32() < frac {
            n += 1;
        }
        self.award_experience(pos, n);
    }
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}
