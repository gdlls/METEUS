//! Ender Dragon (`EnderDragon`, `DragonFlightHistory`, 24-node flight graph,
//! phase machine, 8 multi-part hitboxes, `checkWalls` block destruction with `hk::Explode`,
//! and `DragonFireball` -> breath cloud attacks) for out-of-End arenas (BedWars Sudden Death).

use super::Instance;
use crate::hooks as hk;
use crate::physics::{self, Aabb};
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_data::blocks::BlockState;
use mc_proto::ProtocolVersion;
use mc_proto::buf::pack_degrees;
use mc_proto::packets::combat::DamageEvent;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use std::collections::HashSet;
use uuid::Uuid;
use vanilla_combat::DamageSource;

const TRACKING_RANGE: i32 = 160; // Spigot entity-tracking-range.other / dragon (10 chunks)
const NODE_ADJACENCY: [u32; 24] = [
    6146, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848, 525313, 1581057, 3166214,
    2138120, 6373424, 4358208, 12910976, 9044480, 9706496, 15216640, 13688832, 11763712, 8257536,
];

/// `EnderDragonPhase` ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DragonPhase {
    HoldingPattern = 0,
    StrafePlayer = 2,
    ChargingPlayer = 8,
    Dying = 9,
}

/// 64-entry flight ring buffer (`DragonFlightHistory`).
#[derive(Clone, Debug)]
pub struct FlightHistory {
    samples: [(f64, f32); 64],
    head: i32,
}

impl FlightHistory {
    fn new(y: f64, y_rot: f32) -> Self {
        Self {
            samples: [(y, y_rot); 64],
            head: -1,
        }
    }

    fn record(&mut self, y: f64, y_rot: f32) {
        if self.head < 0 {
            self.samples.fill((y, y_rot));
        }
        self.head = (self.head + 1) & 63;
        self.samples[self.head as usize] = (y, y_rot);
    }

    fn get(&self, delay: i32) -> (f64, f32) {
        if self.head < 0 {
            return self.samples[0];
        }
        self.samples[((self.head - delay) & 63) as usize]
    }
}

/// One of the 8 `EnderDragonPart` sub-entities (`head`, `neck`, `body`, `tail1..3`, `wing1..2`).
#[derive(Clone, Debug)]
pub struct DragonPart {
    pub id: i32,
    pub width: f64,
    pub height: f64,
    pub pos: [f64; 3],
}

impl DragonPart {
    pub fn bounding_box(&self) -> Aabb {
        physics::entity_box(self.pos, self.width, self.height)
    }
}

/// Active `EnderDragon` instance (occupies 9 consecutive entity ids: `id` + 8 sub-parts).
pub struct EnderDragon {
    pub id: i32,
    pub uuid: Uuid,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub y_rot_a: f32,
    pub health: f32,
    pub invuln_time: i32,
    pub last_hurt: f32,
    pub in_wall: bool,
    pub phase: DragonPhase,
    pub death_time: i32,
    pub team: Option<String>,
    pub center: BlockPos,
    pub nodes: Vec<[i32; 3]>,
    pub current_path: Vec<usize>,
    pub path_idx: usize,
    pub target_loc: Option<[f64; 3]>,
    pub attack_target: Option<Uuid>,
    pub fireball_charge: i32,
    pub charge_ticks: i32,
    pub clockwise: bool,
    pub flight_history: FlightHistory,
    /// `head, neck, body, tail1, tail2, tail3, wing1, wing2`.
    pub parts: [DragonPart; 8],
    pub removed: bool,
    pub data_dirty: bool,
    pub seen_by: HashSet<Uuid>,
    pub tracker: EntityTracker,
}

impl EnderDragon {
    pub fn part_by_id(&self, entity_id: i32) -> Option<usize> {
        if entity_id == self.id {
            return Some(2); // main body fallback
        }
        self.parts.iter().position(|p| p.id == entity_id)
    }
}

fn wrap_degrees(deg: f64) -> f64 {
    let mut d = deg % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

fn surface_y(world: &mc_world::chunk::World, blocks: &mc_data::blocks::BlockTable, x: i32, z: i32) -> i32 {
    let min_y = world.dim.min_y();
    let max_y = min_y + world.dim.height() - 1;
    for y in (min_y..=max_y).rev() {
        let s = world.block(x, y, z);
        if blocks.info(s).blocks_motion {
            return y + 1;
        }
    }
    min_y
}

fn node_dist(a: [i32; 3], b: [i32; 3]) -> f32 {
    let dx = (a[0] - b[0]) as f32;
    let dy = (a[1] - b[1]) as f32;
    let dz = (a[2] - b[2]) as f32;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn find_graph_path(nodes: &[[i32; 3]], start: usize, finish: usize) -> Vec<usize> {
    if start >= 24 || finish >= 24 {
        return Vec::new();
    }
    let mut g = [f32::INFINITY; 24];
    let mut f = [f32::INFINITY; 24];
    let mut parent = [usize::MAX; 24];
    let mut closed = [false; 24];
    let mut open = vec![start];
    g[start] = 0.0;
    f[start] = node_dist(nodes[start], nodes[finish]);
    let min_idx = 12; // out-of-End (crystalsAlive == 0): inner rings 12..24
    let mut best_fallback = start;

    while let Some((pos, _)) = open
        .iter()
        .enumerate()
        .min_by(|&(_, a), &(_, b)| f[*a].total_cmp(&f[*b]))
    {
        let cur = open.swap_remove(pos);
        if cur == finish {
            return reconstruct_graph(start, finish, &parent);
        }
        if node_dist(nodes[cur], nodes[finish]) < node_dist(nodes[best_fallback], nodes[finish]) {
            best_fallback = cur;
        }
        closed[cur] = true;
        for next in min_idx..24 {
            if (NODE_ADJACENCY[cur] & (1u32 << next)) == 0 || closed[next] {
                continue;
            }
            let cand_g = g[cur] + node_dist(nodes[cur], nodes[next]);
            if cand_g < g[next] {
                parent[next] = cur;
                g[next] = cand_g;
                f[next] = cand_g + node_dist(nodes[next], nodes[finish]);
                if !open.contains(&next) {
                    open.push(next);
                }
            }
        }
    }
    if best_fallback == start {
        vec![finish]
    } else {
        reconstruct_graph(start, best_fallback, &parent)
    }
}

fn reconstruct_graph(start: usize, mut cur: usize, parent: &[usize; 24]) -> Vec<usize> {
    let mut out = vec![cur];
    let mut guard = 0;
    while cur != start && parent[cur] != usize::MAX && guard < 32 {
        cur = parent[cur];
        out.push(cur);
        guard += 1;
    }
    out.reverse();
    out
}

/// `DragonHoldingPatternPhase.findNewTarget` out-of-End wrap:
/// `target = 12 + ((target - 12) & 7)` — the mask wraps negative values too, so stepping
/// backwards from ring node 12 (`target = 11`) finishes on node 19 instead of folding onto 12.
fn wrap_holding_target(target: usize) -> usize {
    12 + (target as i32 - 12).rem_euclid(8) as usize
}

impl Instance {
    /// Spawns an out-of-End `EnderDragon` orbiting `center`, returning its main body entity id
    /// (`base`, with sub-parts occupying `base + 1..=base + 8`).
    pub fn spawn_dragon(&mut self, pos: [f64; 3], center: BlockPos, team: Option<&str>) -> i32 {
        let base = self.globals.allocate_entity_ids(9);
        let uuid = self.next_entity_uuid(base);
        let specs: [(f64, f64); 8] = [
            (1.0, 1.0),
            (3.0, 3.0),
            (5.0, 3.0),
            (2.0, 2.0),
            (2.0, 2.0),
            (2.0, 2.0),
            (4.0, 2.0),
            (4.0, 2.0),
        ];
        let parts = std::array::from_fn(|i| DragonPart {
            id: base + 1 + i as i32,
            width: specs[i].0,
            height: specs[i].1,
            pos,
        });
        let mut nodes = Vec::with_capacity(24);
        for i in 0..24 {
            let mut y_off = 5;
            let (fx, fz) = if i < 12 {
                let ang = 2.0 * (-std::f32::consts::PI + (std::f32::consts::PI / 12.0) * i as f32);
                (
                    (60.0 * ang.cos()).floor() as i32,
                    (60.0 * ang.sin()).floor() as i32,
                )
            } else if i < 20 {
                let i2 = i - 12;
                let ang = 2.0 * (-std::f32::consts::PI + (std::f32::consts::PI / 8.0) * i2 as f32);
                y_off += 10;
                (
                    (40.0 * ang.cos()).floor() as i32,
                    (40.0 * ang.sin()).floor() as i32,
                )
            } else {
                let i3 = i - 20;
                let ang = 2.0 * (-std::f32::consts::PI + (std::f32::consts::PI / 4.0) * i3 as f32);
                (
                    (20.0 * ang.cos()).floor() as i32,
                    (20.0 * ang.sin()).floor() as i32,
                )
            };
            let nx = center.x + fx;
            let nz = center.z + fz;
            let surf = surface_y(&self.world, &self.maps.blocks, nx, nz);
            let ny = (center.y + y_off).max(surf + y_off);
            nodes.push([nx, ny, nz]);
        }
        let mut dragon = EnderDragon {
            id: base,
            uuid,
            pos,
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            y_rot_a: 0.0,
            health: 200.0,
            invuln_time: 0,
            last_hurt: 0.0,
            in_wall: false,
            phase: DragonPhase::HoldingPattern,
            death_time: 0,
            team: team.map(str::to_owned),
            center,
            nodes,
            current_path: Vec::new(),
            path_idx: 0,
            target_loc: None,
            attack_target: None,
            fireball_charge: 0,
            charge_ticks: 0,
            clockwise: false,
            flight_history: FlightHistory::new(pos[1], 0.0),
            parts,
            removed: false,
            data_dirty: false,
            seen_by: HashSet::new(),
            tracker: EntityTracker::new(3, pos, 0.0, 0.0, 0.0, true),
        };
        Self::update_dragon_parts(&mut dragon);
        self.dragons.push(dragon);
        self.track_dragon(self.dragons.len() - 1);
        base
    }

    pub fn dragon_health(&self, id: i32) -> Option<f32> {
        self.dragons
            .iter()
            .find(|d| d.id == id && !d.removed)
            .map(|d| d.health)
    }

    pub(super) fn tick_dragons(&mut self) {
        for d in 0..self.dragons.len() {
            if self.dragons[d].removed {
                continue;
            }
            self.tick_dragon(d);
        }
    }

    fn tick_dragon(&mut self, d: usize) {
        if self.dragons[d].invuln_time > 0 {
            self.dragons[d].invuln_time -= 1;
        }
        if self.dragons[d].phase == DragonPhase::Dying {
            self.tick_dragon_death(d);
            return;
        }

        let pos = self.dragons[d].pos;
        let yaw = wrap_degrees(self.dragons[d].yaw as f64) as f32;
        self.dragons[d].yaw = yaw;
        self.dragons[d].flight_history.record(pos[1], yaw);

        self.run_dragon_phase(d);
        self.move_dragon_toward_target(d);

        Self::update_dragon_parts(&mut self.dragons[d]);

        if self.dragons[d].invuln_time <= 10 {
            self.dragon_wing_and_head_attacks(d);
        }

        let head_bb = self.dragons[d].parts[0].bounding_box();
        let neck_bb = self.dragons[d].parts[1].bounding_box();
        let body_bb = self.dragons[d].parts[2].bounding_box();
        let w1 = self.check_dragon_walls(d, head_bb);
        let w2 = self.check_dragon_walls(d, neck_bb);
        let w3 = self.check_dragon_walls(d, body_bb);
        self.dragons[d].in_wall = w1 | w2 | w3;
    }

    fn tick_dragon_death(&mut self, d: usize) {
        self.dragons[d].death_time += 1;
        let dt = self.dragons[d].death_time;
        let step = [0.0, 0.1f32 as f64, 0.0];
        let dr = &mut self.dragons[d];
        for (k, &s) in step.iter().enumerate() {
            dr.pos[k] += s;
        }
        for part in &mut dr.parts {
            for (k, &s) in step.iter().enumerate() {
                part.pos[k] += s;
            }
        }
        let pos = dr.pos;
        if dt > 150 && dt % 5 == 0 {
            self.award_experience(pos, 40);
        }
        if dt >= 200 {
            self.award_experience(pos, 100);
            self.dragons[d].removed = true;
        }
    }

    fn nearest_dragon_enemy(&self, d: usize, origin: [f64; 3], max_r: f64) -> Option<Uuid> {
        let team = self.dragons[d].team.as_ref();
        let mut best = None;
        let mut best_d2 = max_r * max_r;
        for p in &self.players {
            if p.game_mode == 1 || p.game_mode == 3 || p.living.dead {
                continue;
            }
            if let Some(t) = team
                && p.team.as_ref() == Some(t)
            {
                continue;
            }
            let d2: f64 = (0..3).map(|k| (p.pos[k] - origin[k]).powi(2)).sum();
            if d2 < best_d2 {
                best_d2 = d2;
                best = Some(p.uuid());
            }
        }
        best
    }

    fn find_closest_node(nodes: &[[i32; 3]], x: f64, y: f64, z: f64) -> usize {
        let mut best_idx = 12;
        let mut best_d2 = f64::MAX;
        for (i, n) in nodes.iter().enumerate().skip(12) {
            let dx = n[0] as f64 - x;
            let dy = n[1] as f64 - y;
            let dz = n[2] as f64 - z;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = i;
            }
        }
        best_idx
    }

    fn pick_next_node_target(&mut self, d: usize) {
        let dr = &mut self.dragons[d];
        if dr.path_idx >= dr.current_path.len() {
            let start = Self::find_closest_node(&dr.nodes, dr.pos[0], dr.pos[1], dr.pos[2]);
            let mut next = start;
            if self.rng.next_int(8) == 0 {
                dr.clockwise = !dr.clockwise;
                next += 6;
            }
            if dr.clockwise {
                next += 1;
            } else {
                next = next.saturating_sub(1);
            }
            let finish = wrap_holding_target(next);
            dr.current_path = find_graph_path(&dr.nodes, start, finish);
            dr.path_idx = if dr.current_path.len() > 1 { 1 } else { 0 };
        }
        if let Some(&idx) = dr.current_path.get(dr.path_idx) {
            dr.path_idx += 1;
            let n = dr.nodes[idx];
            let y = n[1] as f64 + self.rng.next_f32() as f64 * 20.0;
            dr.target_loc = Some([n[0] as f64, y, n[2] as f64]);
        }
    }

    fn set_phase(&mut self, d: usize, phase: DragonPhase) {
        if self.dragons[d].phase != phase {
            self.dragons[d].phase = phase;
            self.dragons[d].data_dirty = true;
            if phase == DragonPhase::HoldingPattern {
                self.dragons[d].current_path.clear();
                self.dragons[d].path_idx = 0;
                self.dragons[d].target_loc = None;
                self.dragons[d].fireball_charge = 0;
                self.dragons[d].charge_ticks = 0;
            }
        }
    }

    fn run_dragon_phase(&mut self, d: usize) {
        let phase = self.dragons[d].phase;
        let pos = self.dragons[d].pos;
        match phase {
            DragonPhase::HoldingPattern => {
                let d2 = self.dragons[d]
                    .target_loc
                    .map_or(0.0, |t| (0..3).map(|k| (t[k] - pos[k]).powi(2)).sum::<f64>());
                if !(100.0..=22500.0).contains(&d2) {
                    let path_done = self.dragons[d].path_idx >= self.dragons[d].current_path.len();
                    if path_done
                        && let Some(enemy) = self.nearest_dragon_enemy(
                            d,
                            [
                                self.dragons[d].center.x as f64,
                                self.dragons[d].center.y as f64,
                                self.dragons[d].center.z as f64,
                            ],
                            160.0,
                        )
                    {
                        if self.rng.next_int(3) == 0 {
                            self.dragons[d].attack_target = Some(enemy);
                            self.set_phase(d, DragonPhase::StrafePlayer);
                            return;
                        } else if self.rng.next_int(5) == 0
                            && let Some(pi) = self.index(enemy)
                        {
                            self.dragons[d].target_loc = Some(self.players[pi].pos);
                            self.dragons[d].charge_ticks = 0;
                            self.set_phase(d, DragonPhase::ChargingPlayer);
                            return;
                        }
                    }
                    self.pick_next_node_target(d);
                }
            }
            DragonPhase::StrafePlayer => {
                let Some(tu) = self.dragons[d].attack_target else {
                    self.set_phase(d, DragonPhase::HoldingPattern);
                    return;
                };
                let Some(ti) = self.index(tu) else {
                    self.set_phase(d, DragonPhase::HoldingPattern);
                    return;
                };
                if self.players[ti].living.dead || self.players[ti].game_mode == 3 {
                    self.set_phase(d, DragonPhase::HoldingPattern);
                    return;
                }
                let tpos = self.players[ti].pos;
                let teye = tpos[1] + self.players[ti].eye_height();
                if self.dragons[d].path_idx >= self.dragons[d].current_path.len() {
                    let dx = tpos[0] - pos[0];
                    let dz = tpos[2] - pos[2];
                    let min = (0.4 + (dx * dx + dz * dz).sqrt() / 80.0 - 1.0).min(10.0);
                    self.dragons[d].target_loc = Some([tpos[0], tpos[1] + min, tpos[2]]);
                }
                let d2_target = self.dragons[d]
                    .target_loc
                    .map_or(0.0, |t| (0..3).map(|k| (t[k] - pos[k]).powi(2)).sum::<f64>());
                if !(100.0..=22500.0).contains(&d2_target) {
                    self.pick_next_node_target(d);
                }
                let dist_player2: f64 = (0..3).map(|k| (tpos[k] - pos[k]).powi(2)).sum();
                let los = physics::clip_blocks(
                    &self.world,
                    &self.maps.blocks,
                    self.dragons[d].parts[0].pos,
                    [tpos[0], teye, tpos[2]],
                )
                .is_none();
                if dist_player2 < 4096.0 && los {
                    self.dragons[d].fireball_charge += 1;
                    let charge = self.dragons[d].fireball_charge;
                    let yaw_rad = (self.dragons[d].yaw as f64) * std::f64::consts::PI / 180.0;
                    let fx = yaw_rad.sin();
                    let fz = -yaw_rad.cos();
                    let to_p = [tpos[0] - pos[0], 0.0, tpos[2] - pos[2]];
                    let norm = (to_p[0] * to_p[0] + to_p[2] * to_p[2]).sqrt().max(1.0E-9);
                    let dot = ((to_p[0] / norm) * fx + (to_p[2] / norm) * fz).clamp(-1.0, 1.0);
                    let angle_deg = dot.acos().to_degrees() + 0.5;
                    if charge >= 5 && angle_deg < 10.0 {
                        let head = self.dragons[d].parts[0].pos;
                        let view = mc_types::mth::view_vector(self.dragons[d].yaw, 0.0);
                        let sx = head[0] - view[0];
                        let sy = head[1] + 0.5;
                        let sz = head[2] - view[2];
                        let dir = [tpos[0] - sx, (tpos[1] + 0.9) - sy, tpos[2] - sz];
                        let did = self.dragons[d].id;
                        self.launch_dragon_fireball(did, [sx, sy, sz], dir);
                        let bpos = BlockPos::new(
                            pos[0].floor() as i32,
                            pos[1].floor() as i32,
                            pos[2].floor() as i32,
                        );
                        let ev = LevelEvent {
                            event: 1017, // SOUND_DRAGON_FIREBALL
                            pos: bpos,
                            data: 0,
                            global: false,
                        };
                        for o in &self.players {
                            if self.dragons[d].seen_by.contains(&o.uuid()) {
                                o.send(&ev);
                            }
                        }
                        self.set_phase(d, DragonPhase::HoldingPattern);
                    }
                } else if self.dragons[d].fireball_charge > 0 {
                    self.dragons[d].fireball_charge -= 1;
                }
            }
            DragonPhase::ChargingPlayer => {
                if self.dragons[d].target_loc.is_none() {
                    self.set_phase(d, DragonPhase::HoldingPattern);
                    return;
                }
                if self.dragons[d].charge_ticks > 0 {
                    self.dragons[d].charge_ticks += 1;
                    if self.dragons[d].charge_ticks > 10 {
                        self.set_phase(d, DragonPhase::HoldingPattern);
                    }
                    return;
                }
                let t = self.dragons[d].target_loc.unwrap();
                let d2: f64 = (0..3).map(|k| (t[k] - pos[k]).powi(2)).sum();
                if !(100.0..=22500.0).contains(&d2) {
                    self.dragons[d].charge_ticks += 1;
                }
            }
            DragonPhase::Dying => {}
        }
    }

    fn move_dragon_toward_target(&mut self, d: usize) {
        let dr = &mut self.dragons[d];
        let Some(target) = dr.target_loc else {
            return;
        };
        let dx = target[0] - dr.pos[0];
        let mut dy = target[1] - dr.pos[1];
        let dz = target[2] - dr.pos[2];
        let d3 = dx * dx + dy * dy + dz * dz;
        let fly_speed = if dr.phase == DragonPhase::ChargingPlayer {
            3.0
        } else {
            0.6
        };
        let horiz = (dx * dx + dz * dz).sqrt();
        if horiz > 0.0 {
            dy = (dy / horiz).clamp(-fly_speed, fly_speed);
        }
        dr.vel[1] += dy * 0.01;
        dr.yaw = wrap_degrees(dr.yaw as f64) as f32;

        let tlen = d3.sqrt().max(1.0E-9);
        let vec3 = [dx / tlen, dy / tlen, dz / tlen];
        let yaw_rad = (dr.yaw as f64) * std::f64::consts::PI / 180.0;
        let vx = yaw_rad.sin();
        let vy = dr.vel[1];
        let vz = -yaw_rad.cos();
        let vlen = (vx * vx + vy * vy + vz * vz).sqrt().max(1.0E-9);
        let vec31 = [vx / vlen, vy / vlen, vz / vlen];
        let dot = vec31[0] * vec3[0] + vec31[1] * vec3[1] + vec31[2] * vec3[2];
        let max = ((dot as f32 + 0.5) / 1.5).max(0.0);

        if dx.abs() > 1.0E-5 || dz.abs() > 1.0E-5 {
            let wanted = 180.0 - dx.atan2(dz).to_degrees();
            let diff = wrap_degrees(wanted - dr.yaw as f64).clamp(-50.0, 50.0) as f32;
            let turn_speed =
                1.0 / ((dr.vel[0] * dr.vel[0] + dr.vel[2] * dr.vel[2]).sqrt() as f32 + 1.0) * 0.7;
            dr.y_rot_a = dr.y_rot_a * 0.8 + diff * turn_speed;
            dr.yaw += dr.y_rot_a * 0.1;
        }
        let f3 = (2.0 / (d3 + 1.0)) as f32;
        let rel = 0.06 * (max * f3 + (1.0 - f3));
        // `moveRelative(rel, (0, 0, -1))`
        let yr = (dr.yaw as f64) * std::f64::consts::PI / 180.0;
        dr.vel[0] += yr.sin() * rel as f64;
        dr.vel[2] += -yr.cos() * rel as f64;

        let scale = if dr.in_wall { 0.8f32 as f64 } else { 1.0 };
        for k in 0..3 {
            dr.pos[k] += dr.vel[k] * scale;
        }
        let v_norm_len = (dr.vel[0] * dr.vel[0] + dr.vel[1] * dr.vel[1] + dr.vel[2] * dr.vel[2])
            .sqrt()
            .max(1.0E-9);
        let d_dot = (dr.vel[0] / v_norm_len) * vec31[0]
            + (dr.vel[1] / v_norm_len) * vec31[1]
            + (dr.vel[2] / v_norm_len) * vec31[2];
        let drag = 0.8 + 0.15 * (d_dot + 1.0) / 2.0;
        dr.vel[0] *= drag;
        dr.vel[1] *= 0.91f32 as f64;
        dr.vel[2] *= drag;
    }

    fn update_dragon_parts(dr: &mut EnderDragon) {
        let s5 = dr.flight_history.get(5);
        let s10 = dr.flight_history.get(10);
        let f5 = ((s5.0 - s10.0) as f32) * 10.0 * (std::f32::consts::PI / 180.0);
        let cos = f5.cos() as f64;
        let sin = f5.sin() as f64;
        let f6 = dr.yaw * (std::f32::consts::PI / 180.0);
        let sin1 = f6.sin() as f64;
        let cos1 = f6.cos() as f64;

        let base = dr.pos;
        let set_part = |p: &mut DragonPart, ox: f64, oy: f64, oz: f64| {
            p.pos = [base[0] + ox, base[1] + oy, base[2] + oz];
        };

        set_part(&mut dr.parts[2], sin1 * 0.5, 0.0, -cos1 * 0.5); // body
        set_part(&mut dr.parts[6], cos1 * 4.5, 2.0, sin1 * 4.5); // wing1
        set_part(&mut dr.parts[7], cos1 * -4.5, 2.0, sin1 * -4.5); // wing2

        let head_angle = dr.yaw * (std::f32::consts::PI / 180.0) - dr.y_rot_a * 0.01;
        let sin2 = head_angle.sin() as f64;
        let cos2 = head_angle.cos() as f64;
        let s0 = dr.flight_history.get(0);
        let head_y = (s5.0 - s0.0) as f32 as f64;
        set_part(
            &mut dr.parts[0],
            sin2 * 6.5 * cos,
            head_y + sin * 6.5,
            -cos2 * 6.5 * cos,
        ); // head
        set_part(
            &mut dr.parts[1],
            sin2 * 5.5 * cos,
            head_y + sin * 5.5,
            -cos2 * 5.5 * cos,
        ); // neck

        for i1 in 0..3 {
            let s_tail = dr.flight_history.get(12 + (i1 as i32) * 2);
            let f7 = f6 + (wrap_degrees((s_tail.1 - s5.1) as f64) as f32) * (std::f32::consts::PI / 180.0);
            let sin3 = f7.sin() as f64;
            let cos3 = f7.cos() as f64;
            let f4 = ((i1 + 1) * 2) as f64;
            set_part(
                &mut dr.parts[3 + i1],
                -(sin1 * 1.5 + sin3 * f4) * cos,
                s_tail.0 - s5.0 - (f4 + 1.5) * sin + 1.5,
                (cos1 * 1.5 + cos3 * f4) * cos,
            );
        }
    }

    fn dragon_wing_and_head_attacks(&mut self, d: usize) {
        let did = self.dragons[d].id;
        let dpos = self.dragons[d].pos;
        let dteam = self.dragons[d].team.clone();
        let body_bb = self.dragons[d].parts[2].bounding_box();
        let cx = (body_bb[0] + body_bb[3]) / 2.0;
        let cz = (body_bb[2] + body_bb[5]) / 2.0;

        let wing_boxes = [
            physics::inflate(self.dragons[d].parts[6].bounding_box(), 4.0, 2.0, 4.0),
            physics::inflate(self.dragons[d].parts[7].bounding_box(), 4.0, 2.0, 4.0),
        ];
        for wb in wing_boxes {
            let wb = [wb[0], wb[1] - 2.0, wb[2], wb[3], wb[4] - 2.0, wb[5]];
            let targets: Vec<Uuid> = self
                .players
                .iter()
                .filter(|p| {
                    p.game_mode != 1
                        && p.game_mode != 3
                        && !p.living.dead
                        && dteam.as_ref().is_none_or(|t| p.team.as_ref() != Some(t))
                        && physics::intersects(&wb, &physics::entity_box(p.pos, 0.6, p.height()))
                })
                .map(super::Player::uuid)
                .collect();
            for tu in targets {
                let Some(ti) = self.index(tu) else { continue };
                let dx = self.players[ti].pos[0] - cx;
                let dz = self.players[ti].pos[2] - cz;
                let max = (dx * dx + dz * dz).max(0.1);
                let kb_res = self.players[ti]
                    .living
                    .attrs
                    .value(self.globals.attrs.knockback_resistance);
                let scale = (1.0 - kb_res).max(0.0);
                let l = &mut self.players[ti].living;
                l.velocity[0] += dx / max * 4.0 * scale;
                l.velocity[1] += 0.2f32 as f64 * scale;
                l.velocity[2] += dz / max * 4.0 * scale;
                let push_vel = self.players[ti].living.velocity;
                self.players[ti].send(&SetEntityMotion {
                    id: self.players[ti].carry.entity_id,
                    velocity: push_vel,
                });
                let ty = self
                    .globals
                    .combat
                    .damage
                    .index("minecraft:mob_attack")
                    .unwrap_or(0);
                let src = DamageSource {
                    ty,
                    causing: Some((did, "minecraft:ender_dragon".to_owned())),
                    direct: Some((did, "minecraft:ender_dragon".to_owned())),
                    position: Some(dpos),
                };
                if self.hurt(ti, src.clone(), 5.0) {
                    self.post_attack_player(tu, &src, None);
                }
                // If the hurt landed it marked `hurt_marked`, and `track` reports the final
                // velocity (including the hurt knockback) once. Only report the wing push for
                // hits that did not mark the victim.
                if let Some(ti) = self.index(tu)
                    && !self.players[ti].living.hurt_marked
                {
                    let vel = self.players[ti].living.velocity;
                    self.notify_guard_velocity(ti, vel);
                }
            }
        }

        let head_boxes = [
            physics::inflate(self.dragons[d].parts[0].bounding_box(), 1.0, 1.0, 1.0),
            physics::inflate(self.dragons[d].parts[1].bounding_box(), 1.0, 1.0, 1.0),
        ];
        for hb in head_boxes {
            let targets: Vec<Uuid> = self
                .players
                .iter()
                .filter(|p| {
                    p.game_mode != 1
                        && p.game_mode != 3
                        && !p.living.dead
                        && dteam.as_ref().is_none_or(|t| p.team.as_ref() != Some(t))
                        && physics::intersects(&hb, &physics::entity_box(p.pos, 0.6, p.height()))
                })
                .map(super::Player::uuid)
                .collect();
            for tu in targets {
                let Some(ti) = self.index(tu) else { continue };
                let ty = self
                    .globals
                    .combat
                    .damage
                    .index("minecraft:mob_attack")
                    .unwrap_or(0);
                let src = DamageSource {
                    ty,
                    causing: Some((did, "minecraft:ender_dragon".to_owned())),
                    direct: Some((did, "minecraft:ender_dragon".to_owned())),
                    position: Some(dpos),
                };
                if self.hurt(ti, src.clone(), 10.0) {
                    self.post_attack_player(tu, &src, None);
                }
            }
        }
    }

    pub(super) fn check_dragon_walls(&mut self, d: usize, bb: Aabb) -> bool {
        let min_x = bb[0].floor() as i32;
        let min_y = bb[1].floor() as i32;
        let min_z = bb[2].floor() as i32;
        let max_x = bb[3].floor() as i32;
        let max_y = bb[4].floor() as i32;
        let max_z = bb[5].floor() as i32;
        let mut hit_hard = false;
        let mut blocks = Vec::new();
        let mob_griefing = self.profile.rules.mob_griefing;
        let did = self.dragons[d].id;

        for x in min_x..=max_x {
            for y in min_y..=max_y {
                for z in min_z..=max_z {
                    let pos = BlockPos::new(x, y, z);
                    let state = self.block_at(pos);
                    if self.maps.blocks.info(state).is_air
                        || self.in_tag(state, "minecraft:dragon_transparent")
                    {
                        continue;
                    }
                    if mob_griefing && !self.in_tag(state, "minecraft:dragon_immune") {
                        if !self.registry.hooks.entity_break_block.is_empty() {
                            let mut eb = hk::EntityBreakBlock {
                                entity: did,
                                pos,
                                cancelled: false,
                            };
                            self.fire(&mut eb);
                            if eb.cancelled {
                                hit_hard = true;
                                continue;
                            }
                        }
                        blocks.push(pos);
                    } else {
                        hit_hard = true;
                    }
                }
            }
        }
        if blocks.is_empty() {
            return hit_hard;
        }
        let dpos = self.dragons[d].pos;
        let mut ev = hk::Explode {
            entity: Some(did),
            cause: hk::ExplosionCause::Mob,
            owner: None,
            center: dpos,
            radius: 0.0,
            blocks,
            yield_: 0.0,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled || ev.blocks.is_empty() {
            return hit_hard;
        }
        let last = ev.blocks[0];
        for pos in ev.blocks {
            self.set_block(pos, BlockState::AIR);
        }
        let pkt = LevelEvent {
            event: 2008, // PARTICLES_DRAGON_BLOCK_BREAK
            pos: last,
            data: 0,
            global: false,
        };
        for o in &self.players {
            if self.dragons[d].seen_by.contains(&o.uuid()) {
                o.send(&pkt);
            }
        }
        hit_hard
    }

    /// `EnderDragon.hurt(part, source, amount)`: head takes full damage, other parts take
    /// `amount / 4.0 + min(amount, 1.0)`.
    pub(super) fn hurt_dragon_part(
        &mut self,
        d: usize,
        part_idx: usize,
        src: DamageSource,
        mut amount: f32,
    ) -> bool {
        if d >= self.dragons.len() || self.dragons[d].removed || self.dragons[d].phase == DragonPhase::Dying {
            return false;
        }
        if part_idx != 0 {
            amount = amount / 4.0 + amount.min(1.0);
        }
        if amount < 0.01 {
            return false;
        }
        // `EnderDragon.hurt` only really hurts for players and `#always_hurts_ender_dragons`
        // (explosions), and reports a hit either way, also inside the invulnerability frames:
        // an arrow that lands then is used up instead of bouncing off.
        let by_player = src
            .causing
            .as_ref()
            .is_some_and(|(_, ty)| ty == "minecraft:player");
        if !by_player
            && !self
                .globals
                .combat
                .damage
                .has_tag(src.ty, "minecraft:always_hurts_ender_dragons")
        {
            return true;
        }
        let mut eff = amount;
        let full = self.dragons[d].invuln_time <= 10;
        if !full {
            if amount <= self.dragons[d].last_hurt {
                return true;
            }
            eff = amount - self.dragons[d].last_hurt;
            self.dragons[d].last_hurt = amount;
        } else {
            self.dragons[d].last_hurt = amount;
            self.dragons[d].invuln_time = 20;
        }
        self.dragons[d].health = (self.dragons[d].health - eff).max(0.0);
        self.dragons[d].data_dirty = true;
        if self.dragons[d].health <= 0.0 {
            self.dragons[d].health = 1.0;
            self.dragons[d].death_time = 0;
            self.set_phase(d, DragonPhase::Dying);
        }

        if !full {
            return true;
        }
        self.knockback_dragon(d, &src);
        let did = self.dragons[d].id;
        let damage_name = self.globals.combat.damage.types[src.ty].name.clone();
        for o in &self.players {
            if self.dragons[d].seen_by.contains(&o.uuid()) {
                let ty = self.damage_type_id(o.carry.version, &damage_name);
                o.send(&DamageEvent {
                    entity_id: did,
                    source_type: ty,
                    cause: src.causing.as_ref().map(|c| c.0),
                    direct: src.direct.as_ref().map(|c| c.0),
                    position: if src.direct.is_none() { src.position } else { None },
                });
            }
        }
        true
    }

    /// `LivingEntity.hurtServer`'s default `knockback(0.4, ...)` on the dragon itself. The parts
    /// are not living entities, so sprinting, Knockback and Punch add nothing to it; the dragon
    /// is never on the ground, so its vertical motion stays.
    fn knockback_dragon(&mut self, d: usize, src: &DamageSource) {
        if self
            .globals
            .combat
            .damage
            .has_tag(src.ty, "minecraft:no_knockback")
        {
            return;
        }
        let flight = src.direct.as_ref().and_then(|(id, _)| {
            self.projectiles
                .iter()
                .find(|p| p.id == *id)
                .and_then(super::projectiles::Projectile::hurt_direction)
        });
        let pos = self.dragons[d].pos;
        let (mut x, mut z) = match (flight, src.position) {
            (Some((vx, vz)), _) => (-vx, -vz),
            (None, Some(from)) => (from[0] - pos[0], from[2] - pos[2]),
            (None, None) => (0.0, 0.0),
        };
        while x * x + z * z < 1.0E-5 {
            x = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
            z = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
        }
        let len = (x * x + z * z).sqrt();
        let dr = &mut self.dragons[d];
        dr.vel[0] = dr.vel[0] / 2.0 - x / len * 0.4;
        dr.vel[2] = dr.vel[2] / 2.0 - z / len * 0.4;
        dr.tracker.needs_sync = true;
    }

    pub(super) fn track_dragons(&mut self) {
        let mut d = 0;
        while d < self.dragons.len() {
            if self.dragons[d].removed {
                let dr = self.dragons.swap_remove(d);
                let gone = RemoveEntities(vec![dr.id]);
                for o in &self.players {
                    if dr.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                d += 1;
            }
        }
        for d in 0..self.dragons.len() {
            self.track_dragon(d);
        }
        for d in 0..self.dragons.len() {
            let dr = &mut self.dragons[d];
            let dirty = std::mem::take(&mut dr.data_dirty);
            if self.players.is_empty() {
                dr.tracker.idle_moving(dr.pos, dr.yaw, dr.pitch, dr.yaw, dr.vel);
                continue;
            }
            let ch = dr
                .tracker
                .send_changes_moving(dr.pos, dr.yaw, dr.pitch, dr.yaw, false, dirty, dr.vel);
            let dr = &self.dragons[d];
            let data = dirty.then(|| SetEntityData {
                entity_id: dr.id,
                entries: dragon_data(dr.health, dr.phase),
            });
            for viewer in &self.players {
                if !dr.seen_by.contains(&viewer.uuid()) {
                    continue;
                }
                let id = dr.id;
                match ch.movement {
                    Movement::None => {}
                    Movement::Pos(delta) => viewer.send(&MoveEntityPos(MoveEntity {
                        id,
                        delta: Some(delta),
                        rot: None,
                        on_ground: false,
                    })),
                    Movement::Rot(yaw, pitch) => viewer.send(&MoveEntityRot(MoveEntity {
                        id,
                        delta: None,
                        rot: Some((yaw, pitch)),
                        on_ground: false,
                    })),
                    Movement::PosRot(delta, yaw, pitch) => viewer.send(&MoveEntityPosRot(MoveEntity {
                        id,
                        delta: Some(delta),
                        rot: Some((yaw, pitch)),
                        on_ground: false,
                    })),
                    Movement::Sync => {
                        if viewer.carry.version >= ProtocolVersion::V768 {
                            viewer.send(&EntityPositionSync {
                                id,
                                pos: dr.pos,
                                delta: dr.vel,
                                yaw: dr.yaw,
                                pitch: dr.pitch,
                                head_yaw: dr.yaw,
                                on_ground: false,
                            });
                        } else {
                            viewer.send(&TeleportEntityLegacy {
                                id,
                                pos: dr.pos,
                                yaw: pack_degrees(dr.yaw),
                                pitch: pack_degrees(dr.pitch),
                                on_ground: false,
                            });
                        }
                    }
                }
                if let Some(pk) = &data {
                    viewer.send(pk);
                }
            }
        }
    }

    fn track_dragon(&mut self, d: usize) {
        if self.dragons[d].removed {
            return;
        }
        for vi in 0..self.players.len() {
            let (dr, viewer) = (&self.dragons[d], &self.players[vi]);
            let chunk = ChunkPos::new((dr.pos[0].floor() as i32) >> 4, (dr.pos[2].floor() as i32) >> 4);
            let should = in_range(viewer.pos, dr.pos, TRACKING_RANGE, self.view_distance)
                && viewer.view.sent.contains(&chunk);
            let tracked = dr.seen_by.contains(&viewer.uuid());
            if should && !tracked {
                viewer.send(&AddEntity {
                    id: dr.id,
                    uuid: dr.uuid,
                    entity_type: self.entity_type_id(viewer.carry.version, "minecraft:ender_dragon"),
                    pos: dr.pos,
                    velocity: dr.vel,
                    pitch: pack_degrees(dr.pitch),
                    yaw: pack_degrees(dr.yaw),
                    head_yaw: pack_degrees(dr.yaw),
                    data: 0,
                });
                viewer.send(&SetEntityData {
                    entity_id: dr.id,
                    entries: dragon_data(dr.health, dr.phase),
                });
                let uuid = viewer.uuid();
                self.dragons[d].seen_by.insert(uuid);
            } else if !should && tracked {
                viewer.send(&RemoveEntities(vec![dr.id]));
                let uuid = viewer.uuid();
                self.dragons[d].seen_by.remove(&uuid);
            }
        }
    }
}

fn dragon_data(health: f32, phase: DragonPhase) -> Vec<DataEntry> {
    vec![
        DataEntry {
            index: 9,
            serializer: 3, // Float (`DATA_HEALTH_ID`)
            value: DataValue::Float(health),
        },
        DataEntry {
            index: 16,
            serializer: 1, // Int (`DATA_PHASE`)
            value: DataValue::Int(phase as i32),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holding_pattern_ring_wrap_matches_vanilla_negative_mask() {
        // `DragonHoldingPatternPhase.findNewTarget`: `target = 12 + ((target - 12) & 7)`.
        // Counter-clockwise from ring node 12 (`next = 11`) wraps to node 19, not back to 12.
        assert_eq!(wrap_holding_target(11), 19);
        assert_eq!(wrap_holding_target(12), 12);
        assert_eq!(wrap_holding_target(13), 13);
        assert_eq!(wrap_holding_target(18), 18);
        assert_eq!(wrap_holding_target(19), 19);
        assert_eq!(wrap_holding_target(24), 16);
        assert_eq!(wrap_holding_target(30), 14);
        for next in 11..=30 {
            let finish = wrap_holding_target(next);
            assert!(
                (12..20).contains(&finish),
                "finish {finish} out of the inner ring"
            );
        }
    }
}
