//! Explosions (`ServerExplosion`, with Paper's ray order and block cache semantics), primed
//! TNT (`PrimedTnt`), end crystals (`EndCrystal`), and the blocks that start explosions: TNT
//! ignition (flint and steel, fire charges, redstone blocks, other explosions) and respawn
//! anchors (they always explode: no instance is a nether).

use super::Instance;
use super::combat::SmashVictim;
use crate::hooks::{self as hk, ExplosionCause};
use crate::item::ItemStack;
use crate::physics::{self, Aabb};
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_data::blocks::BlockState;
use mc_proto::ProtocolVersion;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use uuid::Uuid;
use vanilla_combat::DamageSource;

/// Spigot `entity-tracking-range.other`.
const RANGE: i32 = 64;
/// Spigot `max-tnt-per-tick`.
const MAX_TNT_PER_TICK: usize = 100;
const TNT_FUSE: i32 = 80;

/// `Explosion.BlockInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    Keep,
    Destroy,
    DestroyWithDecay,
    Trigger,
}

impl Interaction {
    fn id(self) -> i32 {
        match self {
            Interaction::Keep => 0,
            Interaction::Destroy => 1,
            Interaction::DestroyWithDecay => 2,
            Interaction::Trigger => 3,
        }
    }
}

/// One explosion (`Level.explode` arguments).
#[derive(Clone, Debug)]
pub struct Explosion {
    pub center: [f64; 3],
    pub radius: f32,
    pub fire: bool,
    pub interaction: Interaction,
    pub cause: ExplosionCause,
    /// Direct source entity (id, type); it is not hurt by its own explosion.
    pub source: Option<(i32, &'static str)>,
    /// The player behind it (`getIndirectSourceEntity`).
    pub owner: Option<Uuid>,
    /// A non-player causing entity (`DamageSource.getCausingEntity`), e.g. a creeper.
    pub causing: Option<(i32, &'static str)>,
    /// Damage type; `None` = `player_explosion` with a source and an owner, else `explosion`.
    pub damage_type: Option<&'static str>,
    /// Respawn anchors next to water: this position resists like water.
    pub water_at: Option<BlockPos>,
    pub deals_damage: bool,
    pub knockback_multiplier: f32,
    pub immune_blocks_tag: Option<&'static str>,
    pub small_particle: &'static str,
    pub large_particle: &'static str,
    pub sound: &'static str,
    pub emit_block_particles: bool,
    pub ignore_fall_damage: bool,
}

impl Explosion {
    /// A plain explosion that breaks blocks (game code: BedWars fireballs, custom blasts).
    pub fn new(center: [f64; 3], radius: f32) -> Self {
        Self {
            center,
            radius,
            fire: false,
            interaction: Interaction::Destroy,
            cause: ExplosionCause::Custom,
            source: None,
            owner: None,
            causing: None,
            damage_type: None,
            water_at: None,
            deals_damage: true,
            knockback_multiplier: 1.0,
            immune_blocks_tag: None,
            small_particle: "minecraft:explosion",
            large_particle: "minecraft:explosion_emitter",
            sound: "minecraft:entity.generic.explode",
            emit_block_particles: true,
            ignore_fall_damage: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExplosiveKind {
    Tnt { fuse: i32, power: f32, fire: bool },
    Crystal { show_bottom: bool },
}

/// A primed TNT or an end crystal.
pub struct Explosive {
    pub id: i32,
    uuid: Uuid,
    pub kind: ExplosiveKind,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    on_ground: bool,
    pub owner: Option<Uuid>,
    pub removed: bool,
    tracker: EntityTracker,
    pub(super) seen_by: HashSet<Uuid>,
    data_dirty: bool,
}

impl Explosive {
    pub fn bounding_box(&self) -> Aabb {
        match self.kind {
            ExplosiveKind::Tnt { .. } => physics::entity_box(self.pos, 0.98, 0.98),
            ExplosiveKind::Crystal { .. } => physics::entity_box(self.pos, 2.0, 2.0),
        }
    }

    fn type_name(&self) -> &'static str {
        match self.kind {
            ExplosiveKind::Tnt { .. } => "minecraft:tnt",
            ExplosiveKind::Crystal { .. } => "minecraft:end_crystal",
        }
    }

    pub fn is_crystal(&self) -> bool {
        matches!(self.kind, ExplosiveKind::Crystal { .. })
    }
}

/// Paper `CACHED_RAYS`: the 1352 directions on the surface of a 16x16x16 cube, 0.3 long.
static RAYS: LazyLock<Vec<[f64; 3]>> = LazyLock::new(|| {
    let mut v = Vec::with_capacity(1352);
    for x in 0..=15 {
        for y in 0..=15 {
            for z in 0..=15 {
                if x == 0 || x == 15 || y == 0 || y == 15 || z == 0 || z == 15 {
                    let d = |c: i32| (c as f32 / 15.0 * 2.0 - 1.0) as f64;
                    let (a, b, c) = (d(x), d(y), d(z));
                    let mag = (a * a + b * b + c * c).sqrt();
                    let s = 0.3f32 as f64;
                    v.push([a / mag * s, b / mag * s, c / mag * s]);
                }
            }
        }
    }
    v
});

/// `Block.isDestroyable` (Paper: these survive explosions and pistons).
fn destroyable(name: &str) -> bool {
    !matches!(
        name,
        "minecraft:barrier"
            | "minecraft:bedrock"
            | "minecraft:end_portal_frame"
            | "minecraft:end_portal"
            | "minecraft:end_gateway"
            | "minecraft:command_block"
            | "minecraft:repeating_command_block"
            | "minecraft:chain_command_block"
            | "minecraft:structure_block"
            | "minecraft:jigsaw"
    )
}

/// `Vec3.normalize`.
fn normalize(v: [f64; 3]) -> [f64; 3] {
    let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if d < 1.0E-5f32 as f64 {
        [0.0; 3]
    } else {
        [v[0] / d, v[1] / d, v[2] / d]
    }
}

/// Something an explosion can reach.
#[derive(Clone, Copy)]
enum Target {
    Player(Uuid),
    Item(i32),
    Projectile(i32),
    Explosive(i32),
    Mob(i32),
    DragonPart { dragon_id: i32, part_idx: usize },
}

struct Hit {
    target: Target,
    pos: [f64; 3],
    eye: [f64; 3],
    bbox: Aabb,
}

#[derive(Clone, Copy)]
struct CachedBlock {
    resistance: f32,
    out_of_world: bool,
    explode: Option<bool>,
}

impl Instance {
    // ------------------------------------------------------------ explosions

    /// `ServerLevel.explode`: rays, entity damage and knockback, block destruction, fire,
    /// and the `explode` packet. Returns the number of affected blocks.
    pub fn explode(&mut self, e: Explosion) -> usize {
        let mut blocks = self.exploded_positions(&e);
        let hit_players = self.hurt_entities(&e);
        if e.interaction != Interaction::Keep {
            // `Util.shuffle`, then the Bukkit list: non-air blocks, last first.
            for i in (1..blocks.len()).rev() {
                let j = self.rng.next_int(i as i32 + 1) as usize;
                blocks.swap(i, j);
            }
            let list: Vec<BlockPos> = blocks
                .iter()
                .rev()
                .filter(|p| !self.maps.blocks.info(self.block_at(**p)).is_air)
                .copied()
                .collect();
            let mut ev = hk::Explode {
                entity: e.source.map(|(id, _)| id),
                cause: e.cause,
                owner: e.owner,
                center: e.center,
                radius: e.radius,
                blocks: list,
                yield_: if e.interaction == Interaction::DestroyWithDecay {
                    1.0 / e.radius
                } else {
                    1.0
                },
                cancelled: false,
            };
            self.fire(&mut ev);
            if ev.cancelled {
                return 0;
            }
            blocks = ev.blocks;
            let radius = (ev.yield_ < 1.0).then(|| 1.0 / ev.yield_);
            let mut collectors = Vec::new();
            for &pos in &blocks {
                self.explode_block(&e, pos, radius, &mut collectors);
            }
            for (pos, stack) in collectors {
                self.pop_resource(pos, stack);
            }
        }
        if e.fire {
            self.create_fire(&blocks);
        }
        self.send_explosion(&e, &blocks, &hit_players);
        blocks.len()
    }

    /// `calculateExplodedPositions` with Paper's per-block cache: each block's resistance
    /// and "should explode" are computed once per explosion.
    fn exploded_positions(&mut self, e: &Explosion) -> Vec<BlockPos> {
        let blocks = self.maps.blocks.clone();
        let bw_blast = self.profile.bedwars_blast_resistance;
        let min_y = self.world.dim.min_y();
        let max_y = min_y + self.world.dim.height() - 1;
        let mut cache: HashMap<BlockPos, CachedBlock> = HashMap::new();
        let mut out = Vec::new();
        for ray in RAYS.iter() {
            let mut cur = e.center;
            let mut power = e.radius * (0.7 + self.rng.next_f32() * 0.6);
            loop {
                let bp = BlockPos::new(
                    cur[0].floor() as i32,
                    cur[1].floor() as i32,
                    cur[2].floor() as i32,
                );
                let state = self.block_at(bp);
                let entry = cache.entry(bp).or_insert_with(|| {
                    if bp.y < min_y || bp.y > max_y || bp.x.abs() >= 30_000_000 || bp.z.abs() >= 30_000_000 {
                        return CachedBlock {
                            resistance: 0.0,
                            out_of_world: true,
                            explode: None,
                        };
                    }
                    let info = blocks.info(state);
                    let res = if e.water_at == Some(bp) {
                        Some(100.0)
                    } else if e.immune_blocks_tag.is_some_and(|tag| self.in_tag(state, tag)) {
                        Some(3_600_000.0)
                    } else if info.is_air && info.fluid.is_none() {
                        None
                    } else {
                        let fluid = if info.fluid.is_some() { 100.0 } else { 0.0 };
                        let b = blocks.block_of(state);
                        let base_res = if bw_blast {
                            if b.name == "minecraft:end_stone" {
                                69.0
                            } else if b.name == "minecraft:glass"
                                || b.name == "minecraft:tinted_glass"
                                || b.name.ends_with("_stained_glass")
                            {
                                300.0
                            } else {
                                b.explosion_resistance
                            }
                        } else {
                            b.explosion_resistance
                        };
                        Some(base_res.max(fluid))
                    };
                    CachedBlock {
                        resistance: (res.unwrap_or(-0.3) + 0.3) * 0.3,
                        out_of_world: false,
                        explode: None,
                    }
                });
                if entry.out_of_world {
                    break;
                }
                power -= entry.resistance;
                if power > 0.0 && entry.explode.is_none() {
                    let should = destroyable(&blocks.block_of(state).name);
                    entry.explode = Some(should);
                    if should && (e.fire || !blocks.info(state).is_air) {
                        out.push(bp);
                    }
                }
                power -= 0.225_000_01;
                cur = [cur[0] + ray[0], cur[1] + ray[1], cur[2] + ray[2]];
                if power <= 0.0 {
                    break;
                }
            }
        }
        out
    }

    /// Paper `getSeenFraction`: the share of sample points of the box with a clear line to
    /// the center.
    fn seen_fraction(&self, center: [f64; 3], bb: &Aabb) -> f32 {
        let diff = [bb[3] - bb[0], bb[4] - bb[1], bb[5] - bb[2]];
        let inc = [
            1.0 / (diff[0] * 2.0 + 1.0),
            1.0 / (diff[1] * 2.0 + 1.0),
            1.0 / (diff[2] * 2.0 + 1.0),
        ];
        if inc.iter().any(|v| *v < 0.0) {
            return 0.0;
        }
        let off_x = (1.0 - (1.0 / inc[0]).floor() * inc[0]) * 0.5 + bb[0];
        let off_y = bb[1];
        let off_z = (1.0 - (1.0 / inc[2]).floor() * inc[2]) * 0.5 + bb[2];
        let (mut total, mut missed) = (0u32, 0u32);
        let t = &self.maps.blocks;
        let mut dx = 0.0f64;
        while dx <= 1.0 {
            let fx = dx.mul_add(diff[0], off_x);
            let mut dy = 0.0f64;
            while dy <= 1.0 {
                let fy = dy.mul_add(diff[1], off_y);
                let mut dz = 0.0f64;
                while dz <= 1.0 {
                    total += 1;
                    let from = [fx, fy, dz.mul_add(diff[2], off_z)];
                    if !physics::clips_anything(&self.world, t, from, center) {
                        missed += 1;
                    }
                    dz += inc[2];
                }
                dy += inc[1];
            }
            dx += inc[0];
        }
        missed as f32 / total as f32
    }

    /// Entities in the blast box, in a fixed order (players, items, projectiles, explosives).
    fn blast_targets(&self, e: &Explosion) -> Vec<Hit> {
        let f = (e.radius * 2.0) as f64;
        let c = e.center;
        let area = [
            (c[0] - f - 1.0).floor(),
            (c[1] - f - 1.0).floor(),
            (c[2] - f - 1.0).floor(),
            (c[0] + f + 1.0).floor(),
            (c[1] + f + 1.0).floor(),
            (c[2] + f + 1.0).floor(),
        ];
        let source = e.source.map(|(id, _)| id);
        let mut out = Vec::new();
        for p in &self.players {
            if p.game_mode == 3 || p.living.dead || Some(p.carry.entity_id) == source {
                continue;
            }
            let h = p.height();
            let bbox = physics::entity_box(p.pos, 0.6, h);
            if physics::intersects(&area, &bbox) {
                let eye = [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]];
                out.push(Hit {
                    target: Target::Player(p.uuid()),
                    pos: p.pos,
                    eye,
                    bbox,
                });
            }
        }
        for it in &self.items {
            let bbox = it.bounding_box();
            if !it.removed && physics::intersects(&area, &bbox) {
                out.push(Hit {
                    target: Target::Item(it.id),
                    pos: it.pos,
                    eye: [it.pos[0], it.pos[1] + 0.2125, it.pos[2]],
                    bbox,
                });
            }
        }
        for pr in &self.projectiles {
            if pr.removed || Some(pr.id) == source {
                continue;
            }
            let bbox = pr.bounding_box();
            if physics::intersects(&area, &bbox) {
                out.push(Hit {
                    target: Target::Projectile(pr.id),
                    pos: pr.pos,
                    eye: [pr.pos[0], pr.pos[1] + pr.eye_height(), pr.pos[2]],
                    bbox,
                });
            }
        }
        for x in &self.explosives {
            if x.removed || Some(x.id) == source {
                continue;
            }
            let bbox = x.bounding_box();
            if physics::intersects(&area, &bbox) {
                // `PrimedTnt` is pushed from its feet, everything else from the eyes.
                let eye = match x.kind {
                    ExplosiveKind::Tnt { .. } => x.pos,
                    ExplosiveKind::Crystal { .. } => [x.pos[0], x.pos[1] + 1.7, x.pos[2]],
                };
                out.push(Hit {
                    target: Target::Explosive(x.id),
                    pos: x.pos,
                    eye,
                    bbox,
                });
            }
        }
        for m in &self.mobs {
            if m.removed || m.dead || Some(m.id) == source {
                continue;
            }
            let bbox = m.bounding_box();
            if physics::intersects(&area, &bbox) {
                out.push(Hit {
                    target: Target::Mob(m.id),
                    pos: m.pos,
                    eye: m.eye(),
                    bbox,
                });
            }
        }
        for dr in &self.dragons {
            if dr.removed || dr.phase == super::dragon::DragonPhase::Dying || Some(dr.id) == source {
                continue;
            }
            let bbox = dr.parts[2].bounding_box();
            if physics::intersects(&area, &bbox) {
                out.push(Hit {
                    target: Target::DragonPart {
                        dragon_id: dr.id,
                        part_idx: 2,
                    },
                    pos: dr.pos,
                    eye: dr.parts[0].pos,
                    bbox,
                });
            }
        }
        out
    }

    fn explosion_source(&self, e: &Explosion) -> DamageSource {
        let c = &self.globals.combat;
        let causing = e.causing.map(|(id, ty)| (id, ty.to_owned())).or_else(|| {
            e.owner
                .and_then(|u| self.index(u))
                .map(|o| (self.players[o].carry.entity_id, "minecraft:player".to_owned()))
        });
        let ty = e
            .damage_type
            .unwrap_or(if e.owner.is_some() && e.source.is_some() {
                "minecraft:player_explosion"
            } else {
                "minecraft:explosion"
            });
        let direct = e.source.map(|(id, t)| (id, t.to_owned()));
        DamageSource {
            ty: c.damage.index(ty).unwrap_or(0),
            causing,
            position: Some(e.center),
            direct,
        }
    }

    /// `hurtEntities`: damage by distance and exposure, then the push. Returns the
    /// knockback each player gets in its `explode` packet.
    fn hurt_entities(&mut self, e: &Explosion) -> HashMap<Uuid, [f64; 3]> {
        let mut hit_players = HashMap::new();
        if e.radius < 1.0E-5 {
            return hit_players;
        }
        let g = self.globals.clone();
        let f = (e.radius * 2.0) as f64;
        let src = self.explosion_source(e);
        for h in self.blast_targets(e) {
            let d2: f64 = (0..3).map(|k| (h.pos[k] - e.center[k]).powi(2)).sum();
            let d = d2.sqrt() / f;
            if d > 1.0 {
                continue;
            }
            let dir = normalize([
                h.eye[0] - e.center[0],
                h.eye[1] - e.center[1],
                h.eye[2] - e.center[2],
            ]);
            let seen = self.seen_fraction(e.center, &h.bbox);
            let d1 = (1.0 - d) * seen as f64;
            let damage = ((d1 * d1 + d1) / 2.0 * 7.0 * f + 1.0) as f32;
            let kb = (1.0 - d) * seen as f64 * e.knockback_multiplier as f64;
            let push = |r: f64| {
                [
                    dir[0] * kb * (1.0 - r),
                    dir[1] * kb * (1.0 - r),
                    dir[2] * kb * (1.0 - r),
                ]
            };
            match h.target {
                Target::Player(u) => {
                    if let Some(owner) = e.owner
                        && owner != u
                        && self
                            .players
                            .iter()
                            .any(|p| p.uuid() == u && p.hidden_from.contains(&owner))
                    {
                        continue;
                    }
                    if e.deals_damage {
                        let Some(t) = self.index(u) else { continue };
                        self.hurt(t, src.clone(), damage);
                        if self.damage_cancelled {
                            continue;
                        }
                    }
                    let Some(t) = self.index(u) else { continue };
                    let p = &self.players[t];
                    if p.game_mode == 1 && p.flying {
                        continue;
                    }
                    let res = p.living.attrs.value(g.attrs.explosion_knockback_resistance);
                    let v = push(res);
                    let p = &mut self.players[t];
                    let l = &mut p.living;
                    l.velocity = [l.velocity[0] + v[0], l.velocity[1] + v[1], l.velocity[2] + v[2]];
                    l.current_impulse_impact_pos = Some(p.pos);
                    l.set_ignore_fall_damage_from_current_impulse(e.ignore_fall_damage);
                    if p.game_mode != 3 && (p.game_mode != 1 || !p.flying) {
                        hit_players.insert(u, v);
                    }
                }
                Target::Item(id) => {
                    if e.deals_damage {
                        let Some(it) = self.items.iter_mut().find(|i| i.id == id) else {
                            continue;
                        };
                        if !g.uses.explosion_proof.contains(&it.stack.item) {
                            it.health = (it.health as f32 - damage) as i32;
                            it.tracker.needs_sync = true;
                            if it.health <= 0 {
                                it.removed = true;
                                continue;
                            }
                        }
                    }
                    let Some(it) = self.items.iter_mut().find(|i| i.id == id) else {
                        continue;
                    };
                    let v = push(0.0);
                    it.vel = [it.vel[0] + v[0], it.vel[1] + v[1], it.vel[2] + v[2]];
                }
                Target::Projectile(id) => {
                    let v = push(0.0);
                    let owner = e.owner;
                    let origin = owner.and_then(|u| self.combat_scope(u));
                    let owner_id = owner
                        .and_then(|u| self.index(u))
                        .map_or(0, |i| self.players[i].carry.entity_id);
                    if let Some(pr) = self.projectiles.iter_mut().find(|p| p.id == id) {
                        pr.push(v, owner);
                        if pr.is_fireball() {
                            // The new owner's round comes with it, or the next tick would drop
                            // the fireball as a leftover of another round.
                            pr.origin = origin;
                            pr.owner_id = owner_id;
                        }
                    }
                }
                Target::Explosive(id) => {
                    let Some(k) = self.explosives.iter().position(|x| x.id == id) else {
                        continue;
                    };
                    if self.explosives[k].is_crystal() {
                        if e.deals_damage {
                            self.hurt_crystal(k, None, true);
                        }
                    } else {
                        let v = push(0.0);
                        let x = &mut self.explosives[k];
                        x.vel = [x.vel[0] + v[0], x.vel[1] + v[1], x.vel[2] + v[2]];
                    }
                }
                Target::Mob(id) => {
                    let Some(k) = self.mobs.iter().position(|m| m.id == id && !m.removed && !m.dead) else {
                        continue;
                    };
                    if e.deals_damage {
                        self.hurt_mob(k, src.clone(), damage, None, e.owner, None);
                    }
                    let Some(k) = self.mobs.iter().position(|m| m.id == id && !m.removed && !m.dead) else {
                        continue;
                    };
                    // `explosion_knockback_resistance`, which no METEUS mob has: the iron golem
                    // only resists ordinary knockback.
                    let v = push(0.0);
                    let m = &mut self.mobs[k];
                    m.vel = [m.vel[0] + v[0], m.vel[1] + v[1], m.vel[2] + v[2]];
                    m.knocked = true;
                    m.tracker.needs_sync = true;
                }
                Target::DragonPart { dragon_id, part_idx } => {
                    if e.deals_damage
                        && let Some(d) = self
                            .dragons
                            .iter()
                            .position(|dr| dr.id == dragon_id && !dr.removed)
                    {
                        self.hurt_dragon_part(d, part_idx, src.clone(), damage);
                    }
                }
            }
        }
        hit_players
    }

    /// `BlockBehaviour.onExplosionHit`: the block breaks and drops its loot (no tool, the
    /// explosion radius with drop decay); TNT primes with a short fuse instead.
    fn explode_block(
        &mut self,
        e: &Explosion,
        pos: BlockPos,
        radius: Option<f32>,
        collectors: &mut Vec<(BlockPos, crate::item::ItemStack)>,
    ) {
        let state = self.block_at(pos);
        let blocks = self.maps.blocks.clone();
        let name = blocks.block_of(state).name.clone();
        if blocks.info(state).is_air || !destroyable(&name) {
            return;
        }
        if e.interaction == Interaction::Trigger {
            self.trigger_block(pos, state);
            return;
        }
        // `Block.dropFromExplosion`: everything but TNT.
        if name != "minecraft:tnt" {
            for s in self.block_drops(pos, state, None, e.source.is_some(), radius) {
                self.collect_explosion_drop(collectors, s, pos);
            }
        }
        self.set_block(pos, BlockState::AIR);
        if name == "minecraft:tnt" && self.profile.rules.tnt_explodes {
            // `TntBlock.wasExploded`.
            let fuse = self.rng.next_int(TNT_FUSE / 4) + TNT_FUSE / 8;
            let at = [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5];
            self.spawn_tnt(at, e.owner, Some(fuse));
        }
    }

    /// `BlockBehaviour.onExplosionHit` for `Explosion.BlockInteraction.TRIGGER_BLOCK`.
    fn trigger_block(&mut self, pos: BlockPos, state: BlockState) {
        let mut st = self.st(state);
        let name = st.name.clone();
        let center = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        if self.is_class(state, "DoorBlock") {
            if name != "minecraft:iron_door" && st.get("powered") != Some("true") {
                let open = st.get("open") != Some("true");
                let is_lower = st.get("half") == Some("lower");
                let other_pos = BlockPos::new(pos.x, if is_lower { pos.y + 1 } else { pos.y - 1 }, pos.z);
                st.set("open", open);
                if let Some(next) = self.resolve(&st) {
                    self.set_block(pos, next);
                    let other_state = self.block_at(other_pos);
                    let mut other_st = self.st(other_state);
                    if other_st.name == name {
                        other_st.set("open", open);
                        if let Some(other_next) = self.resolve(&other_st) {
                            self.set_block(other_pos, other_next);
                        }
                    }
                    let pitch = self.rng.next_f32() * 0.1 + 0.9;
                    self.play_sound(center, &openable_sound(&name, "door", open), 4, 1.0, pitch);
                }
            }
        } else if self.is_class(state, "TrapDoorBlock") {
            if name != "minecraft:iron_trapdoor" && st.get("powered") != Some("true") {
                let open = st.get("open") != Some("true");
                st.set("open", open);
                if let Some(next) = self.resolve(&st) {
                    self.set_block(pos, next);
                    let pitch = self.rng.next_f32() * 0.1 + 0.9;
                    self.play_sound(center, &openable_sound(&name, "trapdoor", open), 4, 1.0, pitch);
                }
            }
        } else if self.is_class(state, "FenceGateBlock") {
            if st.get("powered") != Some("true") {
                let open = st.get("open") != Some("true");
                st.set("open", open);
                if let Some(next) = self.resolve(&st) {
                    self.set_block(pos, next);
                    let pitch = self.rng.next_f32() * 0.1 + 0.9;
                    self.play_sound(center, &openable_sound(&name, "fence_gate", open), 4, 1.0, pitch);
                }
            }
        } else if self.is_class(state, "LeverBlock") {
            let powered = st.get("powered") != Some("true");
            st.set("powered", powered);
            if let Some(next) = self.resolve(&st) {
                self.set_block(pos, next);
                self.play_sound(
                    center,
                    "minecraft:block.lever.click",
                    4,
                    0.3,
                    if powered { 0.6 } else { 0.5 },
                );
            }
        } else if self.is_class(state, "ButtonBlock") {
            if st.get("powered") != Some("true") {
                st.set("powered", true);
                if let Some(next) = self.resolve(&st) {
                    self.set_block(pos, next);
                    let delay = if name == "minecraft:stone_button"
                        || name == "minecraft:polished_blackstone_button"
                    {
                        20
                    } else {
                        30
                    };
                    self.schedule(pos, super::ticks::Scheduled::UnpowerButton, delay);
                    self.play_sound(center, "minecraft:block.stone_button.click_on", 4, 0.3, 0.6);
                }
            }
        } else if self.is_class(state, "AbstractCandleBlock") && st.get("lit") == Some("true") {
            st.set("lit", false);
            if let Some(next) = self.resolve(&st) {
                self.set_block(pos, next);
                self.play_sound(center, "minecraft:block.candle.extinguish", 4, 1.0, 1.0);
            }
        }
    }

    /// `createFire`: a third of the cleared positions above solid blocks catch fire.
    fn create_fire(&mut self, positions: &[BlockPos]) {
        let blocks = self.maps.blocks.clone();
        for &pos in positions {
            let roll = self.rng.next_int(3);
            let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
            if roll != 0 || !blocks.info(self.block_at(pos)).is_air {
                continue;
            }
            let under = self.block_at(below);
            if !blocks.info(under).solid_render {
                continue;
            }
            let soul = matches!(
                blocks.block_of(under).name.as_str(),
                "minecraft:soul_sand" | "minecraft:soul_soil"
            );
            let fire = if soul {
                "minecraft:soul_fire"
            } else {
                "minecraft:fire"
            };
            if let Some(s) = blocks.state(fire, &[]) {
                self.set_block(pos, s);
            }
        }
    }

    fn send_explosion(&mut self, e: &Explosion, blocks: &[BlockPos], hit: &HashMap<Uuid, [f64; 3]>) {
        if !self.players.iter().any(|o| {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - e.center[k]).powi(2)).sum();
            d2 < 4096.0
        }) {
            return;
        }
        let small = e.radius < 2.0 || e.interaction == Interaction::Keep;
        let base = [
            e.center[0].floor() as i32,
            e.center[1].floor() as i32,
            e.center[2].floor() as i32,
        ];
        let offsets = block_offsets(base, blocks);
        let mut guard_hits = Vec::new();
        for o in &self.players {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - e.center[k]).powi(2)).sum();
            if d2 >= 4096.0 {
                continue;
            }
            let v = o.carry.version;
            let ids = &self.globals.ids[&v];
            let particle = |n: &str| {
                ids.particles
                    .get(n)
                    .or_else(|| {
                        if n == "minecraft:gust_emitter_small" {
                            ids.particles.get("minecraft:explosion")
                        } else if n == "minecraft:gust_emitter_large" {
                            ids.particles.get("minecraft:explosion_emitter")
                        } else {
                            None
                        }
                    })
                    .copied()
                    .unwrap_or(0)
            };
            let (sm, lg) = (particle(e.small_particle), particle(e.large_particle));
            // 1.20.4 gets the sound by name, so it must be the name that version knows.
            let sound_name = match e.sound {
                "minecraft:entity.wind_charge.wind_burst" if v <= ProtocolVersion::V765 => {
                    "minecraft:entity.generic.wind_burst"
                }
                name if ids.sounds.contains_key(name) => name,
                _ => "minecraft:entity.generic.explode",
            };
            let sound_id = ids.sounds.get(sound_name).copied().unwrap_or(0);
            // Since 26.4 the push is a packet of its own, sent before the explosion.
            if v >= ProtocolVersion::V778
                && let Some(&velocity) = hit.get(&o.uuid())
            {
                o.send(&AddEntityMotion {
                    id: o.carry.entity_id,
                    velocity,
                });
            }
            o.send(&Explode {
                center: e.center,
                radius: e.radius,
                blocks: if v <= ProtocolVersion::V767 {
                    offsets.clone()
                } else {
                    Vec::new()
                },
                block_count: blocks.len() as i32,
                knockback: hit.get(&o.uuid()).copied(),
                interaction: e.interaction.id(),
                small_particle: sm,
                large_particle: lg,
                particle: if small { sm } else { lg },
                sound: sound_id,
                sound_name: sound_name.to_owned(),
                block_particles: if e.emit_block_particles {
                    vec![
                        BlockParticle {
                            particle: particle("minecraft:poof"),
                            scaling: 0.5,
                            speed: 1.0,
                            weight: 1,
                        },
                        BlockParticle {
                            particle: particle("minecraft:smoke"),
                            scaling: 1.0,
                            speed: 1.0,
                            weight: 1,
                        },
                    ]
                } else {
                    Vec::new()
                },
            });
            // The client adds this to its own velocity right away. A hurt victim also gets
            // its final velocity from `track` later, which then replaces the sum.
            if let Some(v) = hit.get(&o.uuid()) {
                guard_hits.push((o.uuid(), *v));
            }
        }
        for (u, delta) in guard_hits {
            if let Some(idx) = self.index(u) {
                self.notify_guard_impulse(idx, delta);
            }
        }
    }

    pub(super) fn interaction_for(&self, decay: bool) -> Interaction {
        if decay {
            Interaction::DestroyWithDecay
        } else {
            Interaction::Destroy
        }
    }

    // ------------------------------------------------------------ TNT and crystals

    /// `new PrimedTnt(level, x, y, z, owner)`: a random sideways nudge and a hop.
    pub fn spawn_tnt(&mut self, pos: [f64; 3], owner: Option<Uuid>, fuse: Option<i32>) -> i32 {
        let d = self.rng.next_f64() * std::f64::consts::TAU;
        let vel = [-d.sin() * 0.02, 0.2f32 as f64, -d.cos() * 0.02];
        let fuse = fuse.unwrap_or(TNT_FUSE);
        let id = self.spawn_explosive(
            ExplosiveKind::Tnt {
                fuse,
                power: 4.0,
                fire: false,
            },
            pos,
            vel,
            owner,
            10,
        );
        if let Some(x) = self.explosives.last_mut() {
            x.tracker = x.tracker.clone().tracking_delta(vel);
        }
        id
    }

    /// An end crystal (`show_bottom` false for crystals placed from the item).
    pub fn spawn_crystal(&mut self, pos: [f64; 3], show_bottom: bool) -> i32 {
        self.spawn_explosive(
            ExplosiveKind::Crystal { show_bottom },
            pos,
            [0.0; 3],
            None,
            u32::MAX,
        )
    }

    fn spawn_explosive(
        &mut self,
        kind: ExplosiveKind,
        pos: [f64; 3],
        vel: [f64; 3],
        owner: Option<Uuid>,
        interval: u32,
    ) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        self.explosives.push(Explosive {
            id,
            uuid,
            kind,
            pos,
            vel,
            on_ground: false,
            owner,
            removed: false,
            tracker: EntityTracker::new(interval, pos, 0.0, 0.0, 0.0, false),
            seen_by: HashSet::new(),
            data_dirty: false,
        });
        id
    }

    /// `TntBlock.prime`: a placed or lit TNT block becomes a primed TNT.
    fn prime_tnt(&mut self, pos: BlockPos, owner: Option<Uuid>) -> bool {
        if !self.profile.rules.tnt_explodes {
            return false;
        }
        let at = [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5];
        self.spawn_tnt(at, owner, None);
        self.play_sound(at, "minecraft:entity.tnt.primed", 4, 1.0, 1.0);
        true
    }

    pub(super) fn tick_explosives(&mut self) {
        let n = self.explosives.len();
        let mut tnt = 0;
        for k in 0..n {
            if self.explosives[k].removed || self.explosives[k].is_crystal() {
                continue;
            }
            tnt += 1;
            if tnt > MAX_TNT_PER_TICK {
                continue;
            }
            self.tick_tnt(k);
        }
    }

    /// `PrimedTnt.tick`.
    fn tick_tnt(&mut self, k: usize) {
        let blocks = self.maps.blocks.clone();
        let x = &mut self.explosives[k];
        physics::apply_fluid_current(&self.world, &blocks, x.bounding_box(), false, &mut x.vel);
        x.vel[1] -= 0.04;
        let want = x.vel;
        let mv = physics::collide(&self.world, &blocks, x.bounding_box(), want);
        x.pos = [x.pos[0] + mv[0], x.pos[1] + mv[1], x.pos[2] + mv[2]];
        let vertical = (mv[1] - want[1]).abs() > 1.0E-7;
        x.on_ground = vertical && want[1] < 0.0;
        if (mv[0] - want[0]).abs() > 1.0E-7 {
            x.vel[0] = 0.0;
        }
        if (mv[2] - want[2]).abs() > 1.0E-7 {
            x.vel[2] = 0.0;
        }
        if vertical {
            x.vel[1] = 0.0;
        }
        x.vel = [x.vel[0] * 0.98, x.vel[1] * 0.98, x.vel[2] * 0.98];
        if x.on_ground {
            x.vel = [x.vel[0] * 0.7, x.vel[1] * -0.5, x.vel[2] * 0.7];
        }
        let ExplosiveKind::Tnt { fuse, power, fire } = &mut x.kind else {
            return;
        };
        *fuse -= 1;
        x.data_dirty = true;
        if *fuse > 0 {
            return;
        }
        let (power, fire) = (*power, *fire);
        let (id, pos, owner) = (x.id, x.pos, x.owner);
        if self.profile.rules.tnt_explodes {
            let mut ev = hk::ExplosionPrime {
                entity: id,
                cause: ExplosionCause::Tnt,
                radius: power,
                fire,
                cancelled: false,
            };
            self.fire(&mut ev);
            if !ev.cancelled {
                let interaction = self.interaction_for(self.profile.rules.tnt_explosion_drop_decay);
                self.explode(Explosion {
                    center: [pos[0], pos[1] + 0.98 * 0.0625, pos[2]],
                    radius: ev.radius,
                    fire: ev.fire,
                    interaction,
                    cause: ExplosionCause::Tnt,
                    source: Some((id, "minecraft:tnt")),
                    owner,
                    ..Explosion::new([0.0; 3], 0.0)
                });
            }
        }
        if let Some(x) = self.explosives.iter_mut().find(|x| x.id == id) {
            x.removed = true;
        }
    }

    /// `EndCrystal.hurtServer`: any hit makes it explode (power 6), except explosions,
    /// which only remove it.
    pub(super) fn hurt_crystal(&mut self, k: usize, causing: Option<Uuid>, by_explosion: bool) {
        let x = &mut self.explosives[k];
        if x.removed || !x.is_crystal() {
            return;
        }
        x.removed = true;
        if by_explosion {
            return;
        }
        let (id, pos) = (x.id, x.pos);
        let mut ev = hk::ExplosionPrime {
            entity: id,
            cause: ExplosionCause::Crystal,
            radius: 6.0,
            fire: false,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            if let Some(x) = self.explosives.iter_mut().find(|x| x.id == id) {
                x.removed = false;
            }
            return;
        }
        let interaction = self.interaction_for(self.profile.rules.block_explosion_drop_decay);
        self.explode(Explosion {
            center: pos,
            radius: ev.radius,
            fire: ev.fire,
            interaction,
            cause: ExplosionCause::Crystal,
            source: Some((id, "minecraft:end_crystal")),
            owner: causing,
            ..Explosion::new([0.0; 3], 0.0)
        });
    }

    /// A player hits a non-player entity: crystals explode, fireballs are sent back.
    pub(super) fn attack_entity(&mut self, i: usize, id: i32) {
        let p = &self.players[i];
        if p.game_mode == 3 || p.living.dead {
            return;
        }
        let eye = [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]];
        let range = p.living.attrs.value(self.globals.attrs.entity_interaction_range) + 3.0;
        let attacker = p.uuid();
        let near = |b: &Aabb| {
            let d2: f64 = (0..3)
                .map(|k| (eye[k] - eye[k].clamp(b[k], b[k + 3])).powi(2))
                .sum();
            d2 < range * range
        };
        if let Some(k) = self.explosives.iter().position(|x| x.id == id && !x.removed) {
            if self.explosives[k].is_crystal() && near(&self.explosives[k].bounding_box()) {
                self.hurt_crystal(k, Some(attacker), false);
                if let Some(i) = self.index(attacker) {
                    self.players[i].living.attack_ticker = 0;
                }
            }
            return;
        }
        if let Some(k) = self.projectiles.iter().position(|x| x.id == id && !x.removed)
            && near(&self.projectiles[k].bounding_box())
        {
            if self.projectiles[k].is_fireball() {
                self.deflect_fireball(i, k);
            } else if self.projectiles[k].is_wind_charge() {
                self.deflect_wind_charge(i, k);
            }
            return;
        }
        if let Some(k) = self.mobs.iter().position(|m| m.id == id && !m.removed && !m.dead)
            && near(&self.mobs[k].bounding_box())
        {
            let target_type = self.mobs[k].kind.entity_type();
            let mob_uuid = self.mobs[k].uuid;
            if let Some(atk) = self.melee_attack_params(i, target_type) {
                let Some(ap) = self.players.get(i) else { return };
                let yaw = ap.yaw;
                let attacker_pos = ap.pos;
                let rad = yaw * std::f32::consts::PI / 180.0;
                // `Player.attack`: the sprint knockback sound plays before the hit.
                if atk.sprint_kb {
                    self.play_sound(
                        attacker_pos,
                        "minecraft:entity.player.attack.knockback",
                        7,
                        1.0,
                        1.0,
                    );
                }
                if self.hurt_mob(
                    k,
                    atk.src.clone(),
                    atk.damage,
                    None,
                    Some(attacker),
                    Some(atk.weapon.clone()),
                ) {
                    if atk.kb > 0.0 {
                        // `Player.causeExtraKnockback`: `knockback(getKnockback + sprint 0.5)`
                        // after the hurt's own default knockback.
                        self.knockback_mob_by_uuid(
                            mob_uuid,
                            atk.kb as f64,
                            [rad.sin() as f64, 0.0, -rad.cos() as f64],
                        );
                    }
                    if let Some(a) = self.index(attacker) {
                        if atk.is_mace {
                            self.mace_smash_effects(
                                a,
                                SmashVictim::Mob(mob_uuid),
                                &atk.weapon,
                                atk.can_smash,
                                atk.fall_before,
                            );
                        }
                        self.finish_melee_attack(a, id, &atk);
                    }
                } else {
                    self.play_sound(eye, "minecraft:entity.player.attack.nodamage", 7, 1.0, 1.0);
                }
            }
            return;
        }
        for d in 0..self.dragons.len() {
            if self.dragons[d].removed {
                continue;
            }
            if let Some(part_idx) = self.dragons[d].part_by_id(id)
                && near(&self.dragons[d].parts[part_idx].bounding_box())
            {
                let did = self.dragons[d].id;
                let dragon_uuid = self.dragons[d].uuid;
                if let Some(atk) = self.melee_attack_params(i, "minecraft:ender_dragon") {
                    let Some(ap) = self.players.get(i) else { return };
                    let attacker_pos = ap.pos;
                    if atk.sprint_kb {
                        self.play_sound(
                            attacker_pos,
                            "minecraft:entity.player.attack.knockback",
                            7,
                            1.0,
                            1.0,
                        );
                    }
                    if self.hurt_dragon_part(d, part_idx, atk.src.clone(), atk.damage) {
                        if let Some(a) = self.index(attacker) {
                            if atk.is_mace {
                                self.mace_smash_effects(
                                    a,
                                    SmashVictim::Dragon(dragon_uuid),
                                    &atk.weapon,
                                    atk.can_smash,
                                    atk.fall_before,
                                );
                            }
                            self.finish_melee_attack(a, did, &atk);
                        }
                    } else {
                        self.play_sound(eye, "minecraft:entity.player.attack.nodamage", 7, 1.0, 1.0);
                    }
                }
                return;
            }
        }
    }

    pub(super) fn track_explosives(&mut self) {
        let mut k = 0;
        while k < self.explosives.len() {
            if self.explosives[k].removed {
                let x = self.explosives.swap_remove(k);
                let gone = RemoveEntities(vec![x.id]);
                for o in &self.players {
                    if x.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.explosives.len() {
            for vi in 0..self.players.len() {
                let (x, viewer) = (&self.explosives[k], &self.players[vi]);
                let chunk = ChunkPos::new((x.pos[0].floor() as i32) >> 4, (x.pos[2].floor() as i32) >> 4);
                let should = in_range(viewer.pos, x.pos, RANGE, self.view_distance)
                    && viewer.view.sent.contains(&chunk);
                let tracked = x.seen_by.contains(&viewer.uuid());
                let v = viewer.carry.version;
                if should && !tracked {
                    viewer.send(&AddEntity {
                        id: x.id,
                        uuid: x.uuid,
                        entity_type: self.entity_type_id(v, x.type_name()),
                        pos: x.pos,
                        velocity: x.vel,
                        pitch: 0,
                        yaw: 0,
                        head_yaw: 0,
                        data: 0,
                    });
                    let entries = spawn_data(x);
                    if !entries.is_empty() {
                        viewer.send(&SetEntityData {
                            entity_id: x.id,
                            entries,
                        });
                    }
                    let u = viewer.uuid();
                    self.explosives[k].seen_by.insert(u);
                } else if !should && tracked {
                    viewer.send(&RemoveEntities(vec![x.id]));
                    let u = viewer.uuid();
                    self.explosives[k].seen_by.remove(&u);
                }
            }
        }
        for k in 0..self.explosives.len() {
            let x = &mut self.explosives[k];
            let dirty = std::mem::take(&mut x.data_dirty);
            if x.seen_by.is_empty() {
                let (pos, vel) = (x.pos, x.vel);
                x.tracker.idle_moving(pos, 0.0, 0.0, 0.0, vel);
                continue;
            }
            let ch = x
                .tracker
                .send_changes_moving(x.pos, 0.0, 0.0, 0.0, x.on_ground, dirty, x.vel);
            let x = &self.explosives[k];
            let data = match (ch.send_data, &x.kind) {
                (true, ExplosiveKind::Tnt { fuse, .. }) => Some(SetEntityData {
                    entity_id: x.id,
                    entries: vec![DataEntry {
                        index: 8,
                        serializer: 1,
                        value: DataValue::Int(*fuse),
                    }],
                }),
                _ => None,
            };
            for o in &self.players {
                if !x.seen_by.contains(&o.uuid()) {
                    continue;
                }
                let id = x.id;
                if let Some(m) = ch.motion {
                    o.send(&SetEntityMotion { id, velocity: m });
                }
                match ch.movement {
                    Movement::None | Movement::Rot(..) => {}
                    Movement::Pos(d) | Movement::PosRot(d, ..) => o.send(&MoveEntityPos(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: None,
                        on_ground: x.on_ground,
                    })),
                    Movement::Sync => {
                        if o.carry.version >= ProtocolVersion::V768 {
                            o.send(&EntityPositionSync {
                                id,
                                pos: x.pos,
                                delta: x.vel,
                                yaw: 0.0,
                                pitch: 0.0,
                                head_yaw: 0.0,
                                on_ground: x.on_ground,
                            });
                        } else {
                            o.send(&TeleportEntityLegacy {
                                id,
                                pos: x.pos,
                                yaw: 0,
                                pitch: 0,
                                on_ground: x.on_ground,
                            });
                        }
                    }
                }
                if let Some(d) = &data {
                    o.send(d);
                }
            }
        }
    }

    // ------------------------------------------------------------ blocks and items

    fn prop(&self, s: BlockState, key: &str) -> Option<String> {
        let name = self.maps.blocks.state_name(s);
        let inner = name.split_once('[')?.1.trim_end_matches(']');
        inner.split(',').find_map(|kv| {
            kv.split_once('=')
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.to_owned())
        })
    }

    /// `BlockBehaviour.useItemOn` / `useWithoutItem` of the blocks that explode or ignite.
    /// Returns true when the click was used up (no item use, no placement).
    pub(super) fn use_explosive_block(&mut self, i: usize, hand: i32, pos: BlockPos) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            p.inventory.selected
        };
        let stack = p.inventory.items[slot].clone();
        let has_items =
            !p.inventory.selected_item().is_empty() || !p.inventory.items[crate::menu::OFFHAND].is_empty();
        if p.sneaking && has_items {
            return false;
        }
        let creative = p.game_mode == 1;
        let owner = p.uuid();
        let item = if stack.is_empty() {
            ""
        } else {
            g.items.info(stack.item).name.as_str()
        };
        let state = self.block_at(pos);
        let block = self.maps.blocks.block_of(state).name.clone();
        match block.as_str() {
            "minecraft:tnt" if matches!(item, "minecraft:flint_and_steel" | "minecraft:fire_charge") => {
                if self.prime_tnt(pos, Some(owner)) {
                    self.set_block(pos, BlockState::AIR);
                    let Some(i) = self.index(owner) else { return true };
                    if !creative {
                        if item == "minecraft:flint_and_steel" {
                            self.damage_slot(i, slot, 1);
                        } else {
                            self.players[i].inventory.items[slot].shrink(1);
                        }
                    }
                }
                true
            }
            "minecraft:respawn_anchor" => {
                let charge: i32 = self
                    .prop(state, "charges")
                    .and_then(|c| c.parse().ok())
                    .unwrap_or(0);
                let offhand_glowstone = {
                    let o = &self.players[i].inventory.items[crate::menu::OFFHAND];
                    !o.is_empty() && g.items.info(o.item).name == "minecraft:glowstone"
                };
                if item == "minecraft:glowstone" && charge < 4 {
                    let next = self.maps.blocks.state(
                        "minecraft:respawn_anchor",
                        &[("charges".into(), (charge + 1).to_string())],
                    );
                    if let Some(s) = next {
                        self.set_block(pos, s);
                    }
                    let c = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
                    self.play_sound(c, "minecraft:block.respawn_anchor.charge", 4, 1.0, 1.0);
                    if !creative {
                        self.players[i].inventory.items[slot].shrink(1);
                    }
                    return true;
                }
                if hand == 1 || (offhand_glowstone && charge < 4) || charge == 0 {
                    return false;
                }
                self.explode_anchor(pos);
                true
            }
            _ => false,
        }
    }

    /// `RespawnAnchorBlock.explode`: power 5 with fire, as if water if water would flow in.
    fn explode_anchor(&mut self, pos: BlockPos) {
        self.set_block(pos, BlockState::AIR);
        let blocks = self.maps.blocks.clone();
        let water = |s: BlockState| blocks.info(s).fluid.filter(|f| !f.lava);
        let flows = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| {
            let n = BlockPos::new(pos.x + dx, pos.y, pos.z + dz);
            match water(self.block_at(n)) {
                Some(f) if f.source => true,
                Some(f) => f.amount >= 2 && water(self.block_at(BlockPos::new(n.x, n.y - 1, n.z))).is_none(),
                None => false,
            }
        });
        let above = water(self.block_at(BlockPos::new(pos.x, pos.y + 1, pos.z))).is_some();
        let interaction = self.interaction_for(self.profile.rules.block_explosion_drop_decay);
        self.explode(Explosion {
            center: [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5],
            radius: 5.0,
            fire: true,
            interaction,
            cause: ExplosionCause::Block,
            damage_type: Some("minecraft:bad_respawn_point"),
            water_at: (flows || above).then_some(pos),
            ..Explosion::new([0.0; 3], 0.0)
        });
    }

    /// `EndCrystalItem.useOn`: on obsidian or bedrock with two free blocks above.
    /// Returns true if the held item was an end crystal (the click is used either way).
    pub(super) fn use_end_crystal(&mut self, i: usize, hand: i32, clicked: BlockPos) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            p.inventory.selected
        };
        let stack: &ItemStack = &p.inventory.items[slot];
        if stack.is_empty() || g.items.info(stack.item).name != "minecraft:end_crystal" {
            return false;
        }
        let base = self.maps.blocks.block_of(self.block_at(clicked)).name.clone();
        if base != "minecraft:obsidian" && base != "minecraft:bedrock" {
            return true;
        }
        let above = BlockPos::new(clicked.x, clicked.y + 1, clicked.z);
        if !self.maps.blocks.info(self.block_at(above)).is_air {
            return true;
        }
        let (x, y, z) = (above.x as f64, above.y as f64, above.z as f64);
        let area = [x, y, z, x + 1.0, y + 2.0, z + 1.0];
        let blocked =
            self.players.iter().any(|o| {
                o.game_mode != 3 && physics::intersects(&area, &physics::entity_box(o.pos, 0.6, 1.8))
            }) || self
                .mobs
                .iter()
                .any(|m| !m.removed && physics::intersects(&area, &m.bounding_box()))
                || self.dragons.iter().any(|d| {
                    !d.removed
                        && d.phase != super::dragon::DragonPhase::Dying
                        && d.parts
                            .iter()
                            .any(|part| physics::intersects(&area, &part.bounding_box()))
                })
                || self
                    .items
                    .iter()
                    .any(|it| !it.removed && physics::intersects(&area, &it.bounding_box()))
                || self
                    .explosives
                    .iter()
                    .any(|e| !e.removed && physics::intersects(&area, &e.bounding_box()))
                || self
                    .projectiles
                    .iter()
                    .any(|e| !e.removed && physics::intersects(&area, &e.bounding_box()));
        if blocked {
            return true;
        }
        self.spawn_crystal([x + 0.5, y, z + 0.5], false);
        if self.players[i].game_mode != 1 {
            self.players[i].inventory.items[slot].shrink(1);
        }
        true
    }

    /// `TntBlock.onPlace` / `neighborChanged` for redstone blocks: TNT next to a redstone
    /// block primes at once.
    pub(super) fn after_place(&mut self, pos: BlockPos) {
        let blocks = self.maps.blocks.clone();
        let name = |s: BlockState| blocks.block_of(s).name.as_str().to_owned();
        let placed = name(self.block_at(pos));
        const SIDES: [[i32; 3]; 6] = [
            [0, -1, 0],
            [0, 1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [-1, 0, 0],
            [1, 0, 0],
        ];
        let near = |p: BlockPos, s: &[i32; 3]| BlockPos::new(p.x + s[0], p.y + s[1], p.z + s[2]);
        match placed.as_str() {
            "minecraft:tnt" => {
                let powered = SIDES
                    .iter()
                    .any(|s| name(self.block_at(near(pos, s))) == "minecraft:redstone_block");
                if powered && self.prime_tnt(pos, None) {
                    self.set_block(pos, BlockState::AIR);
                }
            }
            "minecraft:redstone_block" => {
                for s in &SIDES {
                    let n = near(pos, s);
                    if name(self.block_at(n)) == "minecraft:tnt" && self.prime_tnt(n, None) {
                        self.set_block(n, BlockState::AIR);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Block offsets relative to the floored explosion center. Offsets outside the signed byte
/// range cannot be represented in legacy `explode` packets and are omitted instead of wrapping.
fn block_offsets(base: [i32; 3], blocks: &[BlockPos]) -> Vec<[i8; 3]> {
    blocks
        .iter()
        .filter_map(|p| {
            Some([
                i8::try_from(p.x - base[0]).ok()?,
                i8::try_from(p.y - base[1]).ok()?,
                i8::try_from(p.z - base[2]).ok()?,
            ])
        })
        .collect()
}

fn openable_sound(name: &str, kind: &str, open: bool) -> String {
    let wood = if name.contains("copper") {
        "copper"
    } else if name.contains("bamboo") {
        "bamboo_wood"
    } else if name.contains("cherry") {
        "cherry_wood"
    } else if name.contains("crimson") || name.contains("warped") {
        "nether_wood"
    } else {
        ""
    };
    let base = match (kind, wood) {
        ("door", "") => "wooden_door".to_owned(),
        ("door", w) => format!("{w}_door"),
        ("trapdoor", "") => "wooden_trapdoor".to_owned(),
        ("trapdoor", w) => format!("{w}_trapdoor"),
        (_, "" | "copper") => "fence_gate".to_owned(),
        (_, w) => format!("{w}_fence_gate"),
    };
    format!("minecraft:block.{base}.{}", if open { "open" } else { "close" })
}

/// Non-default metadata sent with the spawn.
fn spawn_data(x: &Explosive) -> Vec<DataEntry> {
    match x.kind {
        ExplosiveKind::Tnt { fuse, .. } if fuse != TNT_FUSE => vec![DataEntry {
            index: 8,
            serializer: 1,
            value: DataValue::Int(fuse),
        }],
        ExplosiveKind::Crystal { show_bottom: false } => vec![DataEntry {
            index: 9,
            serializer: 8,
            value: DataValue::Bool(false),
        }],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::combat::test_support;
    use super::*;
    use mc_proto::ids::PacketKind as K;

    #[test]
    fn block_offsets_omit_offsets_outside_i8_range() {
        let base = [0, 0, 0];
        let blocks = [
            BlockPos::new(0, 0, 0),
            BlockPos::new(1, -2, 3),
            BlockPos::new(200, 0, 0),
            BlockPos::new(-200, 0, 0),
            BlockPos::new(0, 127, -128),
        ];
        assert_eq!(
            block_offsets(base, &blocks),
            vec![[0, 0, 0], [1, -2, 3], [0, 127, -128]]
        );
    }

    #[test]
    fn send_explosion_requires_a_player_within_4096_squared_distance() {
        let mut d = test_support::Driver::new();
        d.instance.players[0].pos = [100.0, 70.0, 100.0];
        let e = Explosion::new([0.5, 70.0, 0.5], 4.0);
        let blocks = [BlockPos::new(0, 70, 0)];
        d.take();
        d.instance.send_explosion(&e, &blocks, &HashMap::new());
        assert!(
            !d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundExplode),
            "no Explode packet when every player is beyond 64 blocks"
        );
        d.instance.players[0].pos = [0.5, 70.0, 0.5];
        d.instance.send_explosion(&e, &blocks, &HashMap::new());
        assert!(
            d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundExplode),
            "a nearby player receives the explosion"
        );
    }
}
