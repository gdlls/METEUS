//! Pathfinder and game mobs: `Creeper`, `IronGolem`, `Silverfish`, `Villager`,
//! `SnowGolem`, and stationary decorative mobs (`Static`). Supports bounded 3D A*
//! pathfinding, BedWars team/owner filtering, invulnerability/knockback, vanilla loot
//! tables + XP drops on death, and lingering potion clouds on creeper explosion.

use super::clouds::CloudSpec;
use super::drops::LootRng;
use super::pathfinding;
use super::{Explosion, Instance, Interaction};
use crate::effects::Effect;
use crate::hooks as hk;
use crate::item::ItemStack;
use crate::living::enchantments;
use crate::physics::{self, Aabb};
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_proto::ProtocolVersion;
use mc_proto::buf::pack_degrees;
use mc_proto::packets::combat::*;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use uuid::Uuid;
use vanilla_combat::DamageSource;

const TRACKING_RANGE: i32 = 96; // Spigot entity-tracking-range.monsters / animals
const FOLLOW_RANGE: f64 = 16.0;
const GRAVITY: f64 = 0.08;
const VERTICAL_DRAG: f64 = 0.98;
const PATH_MAX_NODES: usize = 256;
/// `LivingEntity.travelInAir` horizontal drag, and with the default block friction of 0.6.
const AIR_DRAG: f64 = 0.91;
const GROUND_DRAG: f64 = 0.6 * 0.91;

/// Mob variant and variant-specific AI / synched data.
#[derive(Clone, Debug)]
pub enum MobKind {
    Creeper {
        swell_dir: i32,
        swell: i32,
        old_swell: i32,
        max_swell: i32,
        explosion_radius: i32,
        powered: bool,
        ignited: bool,
        igniter: Option<Uuid>,
        swell_target: Option<Uuid>,
        effects: Vec<Effect>,
    },
    IronGolem {
        attack_cooldown: i32,
        attack_anim: i32,
        player_created: bool,
    },
    Silverfish {
        attack_cooldown: i32,
    },
    Villager,
    SnowGolem,
    Static {
        entity_type: &'static str,
        width: f64,
        height: f64,
        eye_height: f64,
        max_health: f32,
    },
}

impl MobKind {
    pub fn entity_type(&self) -> &'static str {
        match self {
            Self::Creeper { .. } => "minecraft:creeper",
            Self::IronGolem { .. } => "minecraft:iron_golem",
            Self::Silverfish { .. } => "minecraft:silverfish",
            Self::Villager => "minecraft:villager",
            Self::SnowGolem => "minecraft:snow_golem",
            Self::Static { entity_type, .. } => entity_type,
        }
    }

    pub fn dimensions(&self) -> (f64, f64, f64) {
        match self {
            Self::Creeper { .. } => (0.6, 1.7, 1.445),
            Self::IronGolem { .. } => (1.4, 2.7, 2.295),
            Self::Silverfish { .. } => (0.4, 0.3, 0.13),
            Self::Villager => (0.6, 1.95, 1.62),
            Self::SnowGolem => (0.7, 1.9, 1.615),
            Self::Static {
                width,
                height,
                eye_height,
                ..
            } => (*width, *height, *eye_height),
        }
    }

    pub fn max_health(&self) -> f32 {
        match self {
            Self::Creeper { .. } | Self::Villager => 20.0,
            Self::IronGolem { .. } => 100.0,
            Self::Silverfish { .. } => 8.0,
            Self::SnowGolem => 4.0,
            Self::Static { max_health, .. } => *max_health,
        }
    }

    fn movement_speed(&self) -> f64 {
        match self {
            Self::Creeper { .. } | Self::IronGolem { .. } | Self::Silverfish { .. } => 0.25,
            Self::SnowGolem => 0.2,
            Self::Villager | Self::Static { .. } => 0.0,
        }
    }

    pub fn knockback_resistance(&self) -> f64 {
        match self {
            Self::IronGolem { .. } => 1.0,
            _ => 0.0,
        }
    }

    fn loot_table(&self) -> Option<&'static str> {
        match self {
            Self::Creeper { .. } => Some("minecraft:entities/creeper"),
            Self::IronGolem { .. } => Some("minecraft:entities/iron_golem"),
            Self::Silverfish { .. } | Self::Villager | Self::SnowGolem | Self::Static { .. } => None,
        }
    }

    fn xp_reward(&self) -> i32 {
        match self {
            Self::Creeper { .. } | Self::Silverfish { .. } => 5,
            _ => 0,
        }
    }

    fn can_pursue(&self) -> bool {
        matches!(
            self,
            Self::Creeper { .. } | Self::IronGolem { .. } | Self::Silverfish { .. }
        )
    }
}

/// Active mob instance in a world.
pub struct Mob {
    pub id: i32,
    pub uuid: Uuid,
    pub kind: MobKind,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub health: f32,
    pub max_health: f32,
    pub invuln_time: i32,
    pub hurt_time: i32,
    pub last_hurt: f32,
    pub death_time: i32,
    pub dead: bool,
    pub target: Option<Uuid>,
    pub owner: Option<Uuid>,
    pub team: Option<String>,
    pub no_ai: bool,
    pub path: Vec<BlockPos>,
    pub path_idx: usize,
    pub repath_cooldown: i32,
    pub last_goal: Option<BlockPos>,
    pub removed: bool,
    pub tracker: EntityTracker,
    pub seen_by: super::Viewers,
    pub data_dirty: bool,
    pub health_dirty: bool,
    pub last_attacker: Option<Uuid>,
    pub last_weapon: Option<ItemStack>,
    /// `LivingEntity.lastDamageSource`: the source of the damage that landed last.
    pub last_damage: Option<DamageSource>,
    pub fire_ticks: i32,
    pub fire_dirty: bool,
    /// Thrown by knockback: steering waits until it has landed and slowed down again.
    pub knocked: bool,
}

impl Mob {
    pub fn bounding_box(&self) -> Aabb {
        let (w, h, _) = self.kind.dimensions();
        physics::entity_box(self.pos, w, h)
    }

    pub fn eye(&self) -> [f64; 3] {
        let (_, _, eye_h) = self.kind.dimensions();
        [self.pos[0], self.pos[1] + eye_h, self.pos[2]]
    }

    #[cfg(test)]
    pub fn swell(&self) -> i32 {
        match self.kind {
            MobKind::Creeper { swell, .. } => swell,
            _ => 0,
        }
    }

    pub fn swell_dir(&self) -> i32 {
        match self.kind {
            MobKind::Creeper { swell_dir, .. } => swell_dir,
            _ => -1,
        }
    }

    pub fn swell_target(&self) -> Option<Uuid> {
        match self.kind {
            MobKind::Creeper { swell_target, .. } => swell_target,
            _ => None,
        }
    }

    pub fn is_ignited(&self) -> bool {
        matches!(self.kind, MobKind::Creeper { ignited: true, .. })
    }

    pub fn is_powered(&self) -> bool {
        matches!(self.kind, MobKind::Creeper { powered: true, .. })
    }

    pub fn set_creeper_powered_flag(&mut self, value: bool) {
        if let MobKind::Creeper { powered, .. } = &mut self.kind {
            *powered = value;
        }
    }

    fn set_swell_dir(&mut self, direction: i32) {
        if let MobKind::Creeper { swell_dir, .. } = &mut self.kind
            && *swell_dir != direction
        {
            *swell_dir = direction;
            self.data_dirty = true;
        }
    }

    /// No movement input: stops walking, but not a knockback flight.
    fn stand_still(&mut self) {
        if !self.knocked {
            self.vel[0] = 0.0;
            self.vel[2] = 0.0;
        }
    }

    fn ignite(&mut self, by: Option<Uuid>) {
        if let MobKind::Creeper { ignited, igniter, .. } = &mut self.kind {
            if let Some(u) = by {
                *igniter = Some(u);
            }
            if !*ignited {
                *ignited = true;
                self.data_dirty = true;
            }
        }
    }
}

/// What `LivingEntity.dropFromLootTable` puts into the loot context of a dying mob.
struct MobLoot {
    /// `THIS_ENTITY` entity type (`MobKind::entity_type`).
    entity_type: &'static str,
    /// `EntityFlagsPredicate.is_on_fire`: remaining fire ticks above zero.
    on_fire: bool,
    /// `DAMAGE_SOURCE` (`LivingEntity.lastDamageSource`).
    damage: Option<DamageSource>,
    /// The online player behind `DamageSource.getEntity()` (`LAST_DAMAGE_PLAYER`).
    killer: Option<usize>,
}

impl Instance {
    /// Sets a player's team identifier for BedWars/team mob & dragon filtering.
    pub fn set_player_team(&mut self, player: Uuid, team: Option<&str>) {
        if let Some(i) = self.index(player) {
            self.players[i].team = team.map(str::to_owned);
        }
    }

    fn spawn_mob_inner(&mut self, pos: [f64; 3], kind: MobKind) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid = self.next_entity_uuid(id);
        let max_health = kind.max_health();
        let mob = Mob {
            id,
            uuid,
            kind,
            pos,
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            health: max_health,
            max_health,
            invuln_time: 0,
            hurt_time: 0,
            last_hurt: 0.0,
            death_time: 0,
            dead: false,
            target: None,
            owner: None,
            team: None,
            no_ai: false,
            path: Vec::new(),
            path_idx: 0,
            repath_cooldown: 0,
            last_goal: None,
            removed: false,
            tracker: EntityTracker::new(3, pos, 0.0, 0.0, 0.0, true),
            seen_by: super::Viewers::default(),
            data_dirty: false,
            health_dirty: false,
            last_attacker: None,
            last_weapon: None,
            last_damage: None,
            fire_ticks: 0,
            fire_dirty: false,
            knocked: false,
        };
        self.mobs.push(mob);
        self.track_mob(self.mobs.len() - 1);
        id
    }

    /// Spawns a creeper (`MobType::CREEPER`) and returns its entity id.
    pub fn spawn_creeper(&mut self, pos: [f64; 3]) -> i32 {
        self.spawn_mob_inner(
            pos,
            MobKind::Creeper {
                swell_dir: -1,
                swell: 0,
                old_swell: 0,
                max_swell: 30,
                explosion_radius: 3,
                powered: false,
                ignited: false,
                igniter: None,
                swell_target: None,
                effects: Vec::new(),
            },
        )
    }

    /// Spawns a BedWars Dream Defender (`IronGolem`) and returns its entity id.
    pub fn spawn_iron_golem(&mut self, pos: [f64; 3], owner: Option<Uuid>, team: Option<&str>) -> i32 {
        let id = self.spawn_mob_inner(
            pos,
            MobKind::IronGolem {
                attack_cooldown: 0,
                attack_anim: 0,
                player_created: owner.is_some(),
            },
        );
        self.set_mob_owner_team(id, owner, team);
        id
    }

    /// Spawns a BedWars Bed Bug (`Silverfish`) and returns its entity id.
    pub fn spawn_silverfish(&mut self, pos: [f64; 3], owner: Option<Uuid>, team: Option<&str>) -> i32 {
        let id = self.spawn_mob_inner(pos, MobKind::Silverfish { attack_cooldown: 0 });
        self.set_mob_owner_team(id, owner, team);
        id
    }

    /// Spawns a stationary `Villager` (e.g. BedWars shopkeeper NPC) and returns its entity id.
    pub fn spawn_villager(&mut self, pos: [f64; 3]) -> i32 {
        let id = self.spawn_mob_inner(pos, MobKind::Villager);
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            m.no_ai = true;
        }
        id
    }

    /// Spawns a stationary `SnowGolem` and returns its entity id.
    pub fn spawn_snow_golem(&mut self, pos: [f64; 3]) -> i32 {
        self.spawn_mob_inner(pos, MobKind::SnowGolem)
    }

    /// Spawns an arbitrary stationary mob (for BuildBattle/spawn eggs).
    pub fn spawn_static_mob(
        &mut self,
        pos: [f64; 3],
        entity_type: &'static str,
        width: f64,
        height: f64,
        max_health: f32,
    ) -> i32 {
        let id = self.spawn_mob_inner(
            pos,
            MobKind::Static {
                entity_type,
                width,
                height,
                eye_height: height * 0.85,
                max_health,
            },
        );
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            m.no_ai = true;
        }
        id
    }

    pub fn set_mob_owner_team(&mut self, id: i32, owner: Option<Uuid>, team: Option<&str>) -> bool {
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && !m.removed) else {
            return false;
        };
        m.owner = owner;
        m.team = team.map(str::to_owned);
        true
    }

    pub fn set_mob_max_health(&mut self, id: i32, max_health: f32) -> bool {
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && !m.removed) else {
            return false;
        };
        m.max_health = max_health.max(1.0);
        m.health = m.max_health;
        m.health_dirty = true;
        true
    }

    pub fn remove_mob(&mut self, id: i32) -> bool {
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && !m.removed) else {
            return false;
        };
        m.removed = true;
        true
    }

    pub fn mob_health(&self, id: i32) -> Option<f32> {
        self.mobs
            .iter()
            .find(|mob| mob.id == id && !mob.removed)
            .map(|mob| mob.health)
    }

    pub fn creeper_health(&self, id: i32) -> Option<f32> {
        self.mob_health(id)
    }

    pub fn set_creeper_powered(&mut self, id: i32, powered: bool) -> bool {
        let Some(mob) = self.mobs.iter_mut().find(|mob| mob.id == id && !mob.removed) else {
            return false;
        };
        if !mob.is_powered() && powered {
            mob.set_creeper_powered_flag(true);
            mob.data_dirty = true;
        } else if mob.is_powered() && !powered {
            mob.set_creeper_powered_flag(false);
            mob.data_dirty = true;
        }
        true
    }

    pub fn ignite_creeper(&mut self, id: i32) -> bool {
        let Some(creeper) = self.mobs.iter_mut().find(|mob| mob.id == id && !mob.removed) else {
            return false;
        };
        creeper.ignite(None);
        true
    }

    /// Lights a creeper that explodes after `fuse` ticks in the name of `by`.
    pub fn prime_creeper(&mut self, id: i32, fuse: i32, by: Uuid) -> bool {
        let Some(creeper) = self.mobs.iter_mut().find(|mob| mob.id == id && !mob.removed) else {
            return false;
        };
        if let MobKind::Creeper { max_swell, swell, .. } = &mut creeper.kind {
            *max_swell = fuse.max(1);
            *swell = 0;
        }
        creeper.ignite(Some(by));
        true
    }

    /// Attaches a status effect to a creeper (`Creeper.spawnLingeringCloud`).
    pub fn add_creeper_effect(&mut self, id: i32, effect: Effect) -> bool {
        let Some(mob) = self.mobs.iter_mut().find(|m| m.id == id && !m.removed) else {
            return false;
        };
        if let MobKind::Creeper { effects, .. } = &mut mob.kind {
            effects.push(effect);
            true
        } else {
            false
        }
    }

    /// Right-clicking a creeper with flint and steel or a fire charge (`Creeper.mobInteract`).
    pub(super) fn use_mob(&mut self, player_index: usize, entity_id: i32, hand: i32) {
        let Some(k) = self
            .mobs
            .iter()
            .position(|mob| mob.id == entity_id && !mob.removed && !mob.dead)
        else {
            return;
        };
        if !matches!(self.mobs[k].kind, MobKind::Creeper { .. }) {
            return;
        }
        let player = &self.players[player_index];
        if player.game_mode == 3 || player.living.dead {
            return;
        }
        let eye = [player.pos[0], player.pos[1] + player.eye_height(), player.pos[2]];
        let range = player
            .living
            .attrs
            .value(self.globals.attrs.entity_interaction_range)
            + 3.0;
        let bbox = self.mobs[k].bounding_box();
        let d2: f64 = (0..3)
            .map(|axis| (eye[axis] - eye[axis].clamp(bbox[axis], bbox[axis + 3])).powi(2))
            .sum();
        if d2 >= range * range {
            return;
        }
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            player.inventory.selected
        };
        let stack = player.inventory.items[slot].clone();
        if stack.is_empty() {
            return;
        }
        let name = self.globals.items.info(stack.item).name.clone();
        let (consume, sound) = match name.as_str() {
            "minecraft:flint_and_steel" => (false, "minecraft:item.flintandsteel.use"),
            "minecraft:fire_charge" => (true, "minecraft:item.firecharge.use"),
            _ => return,
        };
        let pos = self.mobs[k].pos;
        let pitch = self.rng.next_f32() * 0.4 + 0.8;
        self.play_sound(pos, sound, 7, 1.0, pitch);
        let player_uuid = self.players[player_index].uuid();
        self.mobs[k].ignite(Some(player_uuid));
        self.swing_for_use(player_uuid, hand);
        if self.players[player_index].game_mode != 1 {
            if consume {
                self.players[player_index].inventory.items[slot].shrink(1);
            } else {
                self.damage_slot(player_index, slot, 1);
            }
        }
    }

    /// `LivingEntity.hurtServer` for non-player mobs.
    pub(super) fn hurt_mob(
        &mut self,
        k: usize,
        src: DamageSource,
        amount: f32,
        push: Option<(f64, [f64; 3])>,
        attacker: Option<Uuid>,
        weapon: Option<ItemStack>,
    ) -> bool {
        if k >= self.mobs.len() || self.mobs[k].removed || self.mobs[k].dead {
            return false;
        }
        // `LivingEntity.hurtServer` clamps negative damage to zero and treats NaN/infinite as
        // `Float.MAX_VALUE`; zero damage still lands a full hit (hurt animation, default
        // knockback, `DamageEvent`), unlike `Player.hurtServer`'s `damage == 0.0F` rejection.
        let amount = if amount.is_finite() {
            amount.max(0.0)
        } else {
            f32::MAX
        };
        let mut eff = amount;
        let mut took_full_damage = true;
        if self.mobs[k].invuln_time > 10 {
            if amount <= self.mobs[k].last_hurt {
                return false;
            }
            eff = amount - self.mobs[k].last_hurt;
            self.mobs[k].last_hurt = amount;
            took_full_damage = false;
        } else {
            self.mobs[k].last_hurt = amount;
            self.mobs[k].invuln_time = 20;
            self.mobs[k].hurt_time = 10;
        }
        if eff > 0.0 {
            self.mobs[k].health = (self.mobs[k].health - eff).max(0.0);
            self.mobs[k].health_dirty = true;
        }
        self.mobs[k].last_damage = Some(src.clone());

        if let Some(u) = attacker {
            self.mobs[k].last_attacker = Some(u);
            self.mobs[k].last_weapon = weapon;
            let same_team = self.mobs[k]
                .team
                .as_ref()
                .is_some_and(|mt| self.index(u).and_then(|pi| self.players[pi].team.as_ref()) == Some(mt));
            if self.mobs[k].owner != Some(u) && !same_team && self.mobs[k].kind.can_pursue() {
                self.mobs[k].target = Some(u);
            }
        }

        // `LivingEntity.hurtServer`: a full hit applies the default `knockback(0.4, xd, zd)`
        // unless the damage type is tagged `minecraft:no_knockback`. Projectile direct sources
        // push along their horizontal delta movement (`Projectile
        // .calculateHorizontalHurtKnockbackDirection`, negated); other sources use
        // `DamageSource.getSourcePosition()`. `AbstractArrow.doKnockback` adds Punch as a
        // separate `push(..., 0.1, ...)` after any landed hit, independent of the default.
        let kb_res = self.mobs[k].kind.knockback_resistance();
        let mut knocked = false;
        if kb_res < 1.0 {
            if took_full_damage
                && !self
                    .globals
                    .combat
                    .damage
                    .has_tag(src.ty, "minecraft:no_knockback")
            {
                let (mut x, mut z) = (0.0, 0.0);
                let projectile_vel = src.direct.as_ref().and_then(|(id, _)| {
                    self.projectiles
                        .iter()
                        .find(|p| p.id == *id)
                        .and_then(super::projectiles::Projectile::hurt_direction)
                });
                if let Some((vx, vz)) = projectile_vel {
                    x = -vx;
                    z = -vz;
                } else if let Some(sp) = src.position {
                    x = sp[0] - self.mobs[k].pos[0];
                    z = sp[2] - self.mobs[k].pos[2];
                }
                let s = 0.4 * (1.0 - kb_res);
                if s > 0.0 {
                    while x * x + z * z < 1.0E-5 {
                        x = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
                        z = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
                    }
                    let norm = (x * x + z * z).sqrt();
                    let mob = &mut self.mobs[k];
                    mob.vel[0] = mob.vel[0] / 2.0 - x / norm * s;
                    mob.vel[2] = mob.vel[2] / 2.0 - z / norm * s;
                    if mob.on_ground {
                        mob.vel[1] = (mob.vel[1] / 2.0 + s).min(0.4);
                    }
                    mob.knocked = true;
                    knocked = true;
                }
            }
            if let Some((push, dir)) = push {
                // `AbstractArrow.doKnockback`: horizontal flight normalized and scaled by
                // `knockback * 0.6 * knockbackResistance`; `mob.push(x, 0.1, z)`. `push` is the
                // already-scaled `punch * 0.6`, `dir` the negated flight direction.
                let x = dir[0];
                let z = dir[2];
                let len2 = x * x + z * z;
                if push > 0.0 && len2 >= 1.0E-8 {
                    let norm = len2.sqrt();
                    let p = push * (1.0 - kb_res);
                    if p > 0.0 {
                        let mob = &mut self.mobs[k];
                        mob.vel[0] -= x / norm * p;
                        mob.vel[2] -= z / norm * p;
                        mob.vel[1] += 0.1;
                        mob.knocked = true;
                        knocked = true;
                    }
                }
            }
            if knocked {
                let mob = &mut self.mobs[k];
                mob.tracker.needs_sync = true;
                let vel = mob.vel;
                let id = mob.id;
                for o in &self.players {
                    if self.mobs[k].seen_by.contains(&o.uuid()) {
                        o.send(&SetEntityMotion { id, velocity: vel });
                    }
                }
            }
        }

        // `LivingEntity.hurtServer` broadcasts `DamageEvent` only on a full hit (`tookFullDamage`).
        if took_full_damage {
            let damage_name = self.globals.combat.damage.types[src.ty].name.clone();
            let mob_id = self.mobs[k].id;
            for o in &self.players {
                if self.mobs[k].seen_by.contains(&o.uuid()) {
                    let ty = self.damage_type_id(o.carry.version, &damage_name);
                    o.send(&DamageEvent {
                        entity_id: mob_id,
                        source_type: ty,
                        cause: src.causing.as_ref().map(|c| c.0),
                        direct: src.direct.as_ref().map(|c| c.0),
                        position: if src.direct.is_none() { src.position } else { None },
                    });
                }
            }
        }

        if self.mobs[k].health <= 0.0 {
            self.kill_mob(k);
        }
        true
    }

    fn kill_mob(&mut self, k: usize) {
        if self.mobs[k].dead {
            return;
        }
        self.mobs[k].dead = true;
        self.mobs[k].death_time = 0;
        let id = self.mobs[k].id;
        let pos = self.mobs[k].pos;
        let xp = self.mobs[k].kind.xp_reward();
        let loot_id = self.mobs[k].kind.loot_table();
        let entity_type = self.mobs[k].kind.entity_type();
        let on_fire = self.mobs[k].fire_ticks > 0;
        let last_damage = self.mobs[k].last_damage.clone();
        // `dropFromLootTable(playerKilled = true)`: `LAST_DAMAGE_PLAYER` is the causing
        // entity when it is a player (`DamageSource.getEntity() instanceof ServerPlayer`).
        let killer = last_damage.as_ref().and_then(|src| {
            let (id, ty) = src.causing.as_ref()?;
            if ty != "minecraft:player" {
                return None;
            }
            self.players.iter().position(|p| p.carry.entity_id == *id)
        });
        let death_ev = EntityEvent {
            entity_id: id,
            event: 3,
        };
        for o in &self.players {
            if self.mobs[k].seen_by.contains(&o.uuid()) {
                o.send(&death_ev);
            }
        }
        if let Some(table_name) = loot_id {
            let loot = MobLoot {
                entity_type,
                on_fire,
                damage: last_damage,
                killer,
            };
            let drops = self.mob_loot_drops(table_name, &loot);
            for stack in drops {
                let vx = self.rng.next_f64() * 0.2 - 0.1;
                let vz = self.rng.next_f64() * 0.2 - 0.1;
                self.spawn_item([pos[0], pos[1] + 0.25, pos[2]], [vx, 0.2, vz], stack, 10);
            }
        }
        if xp > 0 {
            self.award_experience(pos, xp);
        }
    }

    fn mob_loot_drops(&mut self, table_id: &str, loot: &MobLoot) -> Vec<ItemStack> {
        let g = self.globals.clone();
        let Some(table) = g.loot.get(table_id) else {
            return Vec::new();
        };
        let tag = |item: &str, tag: &str| g.combat.item_in_tag(item, tag);
        let at = |_, _, _| None;
        // `ATTACKING_ENTITY` equipment: the killer player's main hand when the mob died.
        let hand = loot.killer.map(|pi| {
            let stack = self.players[pi].inventory.selected_item().clone();
            let name = g.items.info(stack.item).name.clone();
            let ench: Vec<(String, i32)> = enchantments(&stack).to_vec();
            (name, ench)
        });
        let hand_tool = hand.as_ref().map(|(name, ench)| vanilla_loot::Tool {
            item: name.as_str(),
            enchantments: ench.as_slice(),
        });
        let damage_name = loot
            .damage
            .as_ref()
            .map(|src| g.combat.damage.types[src.ty].name.as_str())
            .unwrap_or("");
        let causing = loot.damage.as_ref().and_then(|src| src.causing.as_ref());
        let direct = loot.damage.as_ref().and_then(|src| src.direct.as_ref());
        let attacker = causing.map(|(_, ty)| vanilla_loot::EntityCtx {
            entity_type: ty.as_str(),
            mainhand: if ty == "minecraft:player" { hand_tool } else { None },
            ..vanilla_loot::EntityCtx::default()
        });
        let direct_attacker = direct.map(|(_, ty)| vanilla_loot::EntityCtx {
            entity_type: ty.as_str(),
            mainhand: if ty == "minecraft:player" { hand_tool } else { None },
            ..vanilla_loot::EntityCtx::default()
        });
        // `DamageSource.isDirect`: the direct entity is the causing entity (both absent counts).
        let is_direct = loot
            .damage
            .as_ref()
            .is_some_and(|src| src.causing.as_ref().map(|c| c.0) == src.direct.as_ref().map(|d| d.0));
        let damage_source = loot.damage.as_ref().map(|_| vanilla_loot::DamageSourceCtx {
            damage_type: damage_name,
            direct_entity: direct_attacker,
            source_entity: attacker,
            is_direct,
        });
        let this_entity = vanilla_loot::EntityCtx {
            entity_type: loot.entity_type,
            on_fire: loot.on_fire,
            is_baby: false,
            mainhand: None,
        };
        let cx = vanilla_loot::Context {
            tool: None,
            block: None,
            explosion_radius: None,
            this_entity: Some(this_entity),
            item_in_tag: &tag,
            block_at: &at,
            attacker,
            direct_attacker,
            killed_by_player: attacker.is_some_and(|a| a.entity_type == "minecraft:player"),
            damage_source,
            biome: None,
        };
        let drops = g.loot.roll(table, &cx, &mut LootRng(&mut self.rng));
        let mut out = Vec::new();
        for d in drops {
            let Some(s) = self.loot_stack(&d) else {
                continue;
            };
            let max = s.max_stack_size(&g.items).max(1);
            let mut left = s.count;
            while left > 0 {
                let n = left.min(max);
                out.push(s.copy_with_count(n));
                left -= n;
            }
        }
        out
    }

    fn is_valid_mob_target(&self, mob: &Mob, p: &super::Player) -> bool {
        if p.game_mode == 1 || p.game_mode == 3 || p.living.dead {
            return false;
        }
        if mob.owner == Some(p.uuid()) {
            return false;
        }
        if let Some(mt) = &mob.team
            && p.team.as_ref() == Some(mt)
        {
            return false;
        }
        if let Some(owner) = mob.owner
            && p.hidden_from.contains(&owner)
        {
            return false;
        }
        true
    }

    /// `TargetingConditions.test` + `Sensing.hasLineOfSight` for mobs.
    fn can_target_player(&self, k: usize, uuid: Uuid, check_los: bool) -> bool {
        let Some(index) = self.index(uuid) else {
            return false;
        };
        let mob = &self.mobs[k];
        let player = &self.players[index];
        if !self.is_valid_mob_target(mob, player) {
            return false;
        }
        let d2: f64 = (0..3)
            .map(|axis| (player.pos[axis] - mob.pos[axis]).powi(2))
            .sum();
        if d2 > FOLLOW_RANGE * FOLLOW_RANGE {
            return false;
        }
        if !check_los {
            return true;
        }
        let origin = mob.eye();
        let target = [player.pos[0], player.pos[1] + player.eye_height(), player.pos[2]];
        physics::clip_blocks(&self.world, &self.maps.blocks, origin, target).is_none()
    }

    /// `LivingEntity.hasLineOfSight` (`ClipContext.Block.COLLIDER`, `Fluid.NONE`).
    fn mob_has_line_of_sight(&self, k: usize, uuid: Uuid) -> bool {
        let Some(index) = self.index(uuid) else {
            return false;
        };
        let player = &self.players[index];
        let origin = self.mobs[k].eye();
        let target = [player.pos[0], player.pos[1] + player.eye_height(), player.pos[2]];
        physics::clip_blocks(&self.world, &self.maps.blocks, origin, target).is_none()
    }

    /// `NearestAttackableTargetGoal`: closest eligible player within `FOLLOW_RANGE`.
    fn nearest_mob_target(&self, k: usize) -> Option<Uuid> {
        let origin = self.mobs[k].pos;
        let mut best = None;
        let mut best_d2 = FOLLOW_RANGE * FOLLOW_RANGE;
        for player in &self.players {
            if !self.is_valid_mob_target(&self.mobs[k], player) {
                continue;
            }
            let d2: f64 = (0..3).map(|axis| (player.pos[axis] - origin[axis]).powi(2)).sum();
            if d2 < best_d2 && self.mob_has_line_of_sight(k, player.uuid()) {
                best_d2 = d2;
                best = Some(player.uuid());
            }
        }
        best
    }

    /// Runs `Mob::tick` + AI in vanilla order for every living mob.
    pub(super) fn tick_mobs(&mut self) {
        let count = self.mobs.len();
        for k in 0..count {
            if k >= self.mobs.len() || self.mobs[k].removed {
                continue;
            }
            self.tick_one_mob(k);
        }
    }

    fn tick_one_mob(&mut self, k: usize) {
        let m = &mut self.mobs[k];
        if m.invuln_time > 0 {
            m.invuln_time -= 1;
        }
        if m.hurt_time > 0 {
            m.hurt_time -= 1;
        }
        if m.repath_cooldown > 0 {
            m.repath_cooldown -= 1;
        }
        if m.dead {
            m.death_time += 1;
            if m.death_time >= 20 {
                m.removed = true;
            }
            return;
        }
        if m.fire_ticks > 0 {
            let mpos = m.pos;
            let ft = m.fire_ticks;
            m.fire_ticks -= 1;
            if m.fire_ticks == 0 {
                m.fire_dirty = true;
            }
            if self.in_water_at(mpos) {
                self.mobs[k].fire_ticks = 0;
                self.mobs[k].fire_dirty = true;
            } else if ft % 20 == 0 {
                let ty = self.globals.combat.damage.index("minecraft:on_fire").unwrap_or(0);
                self.hurt_mob(
                    k,
                    DamageSource {
                        ty,
                        causing: None,
                        direct: None,
                        position: None,
                    },
                    1.0,
                    None,
                    None,
                    None,
                );
                if k >= self.mobs.len() || self.mobs[k].dead || self.mobs[k].removed {
                    return;
                }
            }
        }

        match &mut self.mobs[k].kind {
            MobKind::Creeper { .. } => {
                self.tick_creeper(k);
            }
            MobKind::IronGolem {
                attack_cooldown,
                attack_anim,
                ..
            } => {
                if *attack_cooldown > 0 {
                    *attack_cooldown -= 1;
                }
                if *attack_anim > 0 {
                    *attack_anim -= 1;
                }
                if !self.mobs[k].no_ai {
                    self.tick_combat_mob(k, true);
                } else {
                    self.step_mob_physics(k);
                }
            }
            MobKind::Silverfish { attack_cooldown } => {
                if *attack_cooldown > 0 {
                    *attack_cooldown -= 1;
                }
                if !self.mobs[k].no_ai {
                    self.tick_combat_mob(k, false);
                } else {
                    self.step_mob_physics(k);
                }
            }
            MobKind::Villager | MobKind::SnowGolem | MobKind::Static { .. } => {
                self.step_mob_physics(k);
            }
        }
    }

    fn tick_creeper(&mut self, k: usize) {
        let creeper_state = match &mut self.mobs[k].kind {
            MobKind::Creeper {
                swell_dir,
                swell,
                old_swell,
                max_swell,
                ignited,
                ..
            } => {
                *old_swell = *swell;
                let need_dir = *ignited && *swell_dir != 1;
                if need_dir {
                    *swell_dir = 1;
                }
                Some((*swell_dir, *swell, *max_swell, need_dir))
            }
            _ => None,
        };
        if let Some((direction, current_swell, max_s, need_dir)) = creeper_state {
            if need_dir {
                self.mobs[k].data_dirty = true;
            }
            let pos = self.mobs[k].pos;
            if direction > 0 && current_swell == 0 {
                self.play_sound(pos, "minecraft:entity.creeper.primed", 5, 1.0, 0.5);
            }
            if let MobKind::Creeper { swell, .. } = &mut self.mobs[k].kind {
                *swell = (current_swell + direction).clamp(0, max_s);
                if *swell >= max_s {
                    self.explode_creeper(k);
                    return;
                }
            }
        }

        if self.mobs[k].no_ai {
            self.step_mob_physics(k);
            return;
        }

        if self.mobs[k]
            .target
            .is_some_and(|t| !self.can_target_player(k, t, false))
        {
            self.mobs[k].target = None;
        }
        if self.mobs[k].target.is_none() && self.rng.next_int(10) == 0 {
            self.mobs[k].target = self.nearest_mob_target(k);
        }

        let close = self.mobs[k].target.is_some_and(|target| {
            self.index(target).is_some_and(|index| {
                let d2: f64 = (0..3)
                    .map(|axis| (self.players[index].pos[axis] - self.mobs[k].pos[axis]).powi(2))
                    .sum();
                d2 < 9.0
            })
        });
        let cur_dir = self.mobs[k].swell_dir();
        if self.mobs[k].swell_target().is_none() && (cur_dir > 0 || close) {
            let tgt = self.mobs[k].target;
            if let MobKind::Creeper { swell_target, .. } = &mut self.mobs[k].kind {
                *swell_target = tgt;
            }
        }
        if let Some(target) = self.mobs[k].swell_target() {
            let far = self.index(target).is_none_or(|index| {
                let d2: f64 = (0..3)
                    .map(|axis| (self.players[index].pos[axis] - self.mobs[k].pos[axis]).powi(2))
                    .sum();
                d2 > 49.0
            });
            if far || !self.mob_has_line_of_sight(k, target) {
                self.mobs[k].set_swell_dir(-1);
            } else {
                self.mobs[k].set_swell_dir(1);
            }
        } else if cur_dir > 0 && !self.mobs[k].is_ignited() {
            self.mobs[k].set_swell_dir(-1);
        }
        if self.mobs[k].swell_target().is_some()
            && self.mobs[k].swell_dir() <= 0
            && !close
            && let MobKind::Creeper { swell_target, .. } = &mut self.mobs[k].kind
        {
            *swell_target = None;
        }

        let pursuing = (self.mobs[k].swell_dir() <= 0)
            .then_some(self.mobs[k].target)
            .flatten();
        if let Some(target) = pursuing {
            self.pursue_target(k, target);
        } else {
            self.mobs[k].stand_still();
        }
        self.step_mob_physics(k);
    }

    fn tick_combat_mob(&mut self, k: usize, is_golem: bool) {
        if self.mobs[k]
            .target
            .is_some_and(|t| !self.can_target_player(k, t, false))
        {
            self.mobs[k].target = None;
        }
        if self.mobs[k].target.is_none() && self.rng.next_int(10) == 0 {
            self.mobs[k].target = self.nearest_mob_target(k);
        }
        if let Some(target) = self.mobs[k].target {
            self.pursue_target(k, target);
            self.try_mob_melee(k, target, is_golem);
        } else {
            self.mobs[k].stand_still();
        }
        self.step_mob_physics(k);
    }

    fn pursue_target(&mut self, k: usize, target: Uuid) {
        if self.mobs[k].knocked {
            return;
        }
        let Some(index) = self.index(target) else {
            self.mobs[k].stand_still();
            return;
        };
        let tpos = self.players[index].pos;
        let mpos = self.mobs[k].pos;
        let (_, height, _) = self.mobs[k].kind.dimensions();
        let height_blocks = height.ceil().max(1.0) as i32;
        let speed = self.mobs[k].kind.movement_speed();
        let start = BlockPos::new(
            mpos[0].floor() as i32,
            mpos[1].floor() as i32,
            mpos[2].floor() as i32,
        );
        let goal = BlockPos::new(
            tpos[0].floor() as i32,
            tpos[1].floor() as i32,
            tpos[2].floor() as i32,
        );
        // Replanning is throttled by the cooldown: moving targets crossing block borders
        // used to bypass it and rerun A* every tick, as did walking with a finished path.
        let path_done = self.mobs[k].path_idx >= self.mobs[k].path.len();
        let goal_changed = self.mobs[k].last_goal != Some(goal);
        let need_repath = self.mobs[k].repath_cooldown <= 0 || (goal_changed && path_done);
        if need_repath {
            let p = pathfinding::find_path(
                &self.world,
                &self.maps.blocks,
                start,
                goal,
                height_blocks,
                PATH_MAX_NODES,
            );
            let mob = &mut self.mobs[k];
            mob.path = p;
            // `find_path` excludes `start`, so waypoint 0 is the first step to walk to.
            mob.path_idx = 0;
            mob.last_goal = Some(goal);
            mob.repath_cooldown = 10;
        }

        let mob = &mut self.mobs[k];
        while mob.path_idx < mob.path.len() {
            let wp = mob.path[mob.path_idx];
            let dx = (wp.x as f64 + 0.5) - mob.pos[0];
            let dz = (wp.z as f64 + 0.5) - mob.pos[2];
            let dy = (wp.y as f64 - mob.pos[1]).abs();
            if dx * dx + dz * dz < 0.2 && dy < 1.0 {
                mob.path_idx += 1;
            } else {
                break;
            }
        }
        let aim = if let Some(&wp) = mob.path.get(mob.path_idx) {
            [wp.x as f64 + 0.5, wp.y as f64, wp.z as f64 + 0.5]
        } else {
            tpos
        };
        let dx = aim[0] - mob.pos[0];
        let dz = aim[2] - mob.pos[2];
        let len = (dx * dx + dz * dz).sqrt();
        if len > 1.0E-4 {
            mob.vel[0] = dx / len * speed;
            mob.vel[2] = dz / len * speed;
            mob.yaw = (-dx).atan2(dz).to_degrees() as f32;
        } else {
            mob.vel[0] = 0.0;
            mob.vel[2] = 0.0;
        }
        if mob.on_ground && aim[1] > mob.pos[1] + 0.45 {
            mob.vel[1] = 0.42;
            mob.on_ground = false;
        }
    }

    fn try_mob_melee(&mut self, k: usize, target: Uuid, is_golem: bool) {
        let ready = match &self.mobs[k].kind {
            MobKind::IronGolem { attack_cooldown, .. } => *attack_cooldown <= 0,
            MobKind::Silverfish { attack_cooldown } => *attack_cooldown <= 0,
            _ => false,
        };
        if !ready {
            return;
        }
        let Some(t) = self.index(target) else {
            return;
        };
        let (w, _, _) = self.mobs[k].kind.dimensions();
        let reach = if is_golem { w + 0.6 + 1.0 } else { w + 0.6 + 0.5 };
        let mpos = self.mobs[k].pos;
        let tpos = self.players[t].pos;
        let d2 = (tpos[0] - mpos[0]).powi(2) + (tpos[2] - mpos[2]).powi(2);
        let dy = (tpos[1] - mpos[1]).abs();
        if d2 > reach * reach || dy > 2.5 {
            return;
        }
        let mob_id = self.mobs[k].id;
        let mob_type = self.mobs[k].kind.entity_type().to_owned();
        if is_golem {
            if let MobKind::IronGolem {
                attack_cooldown,
                attack_anim,
                ..
            } = &mut self.mobs[k].kind
            {
                *attack_cooldown = 20;
                *attack_anim = 10;
            }
            let anim = EntityEvent {
                entity_id: mob_id,
                event: 4, // START_ATTACKING
            };
            for o in &self.players {
                if self.mobs[k].seen_by.contains(&o.uuid()) {
                    o.send(&anim);
                }
            }
            self.play_sound(mpos, "minecraft:entity.iron_golem.attack", 5, 1.0, 1.0);
            let dmg = 15.0 / 2.0 + self.rng.next_int(15) as f32;
            let ty = self
                .globals
                .combat
                .damage
                .index("minecraft:mob_attack")
                .unwrap_or(0);
            let src = DamageSource {
                ty,
                causing: Some((mob_id, mob_type.clone())),
                direct: Some((mob_id, mob_type)),
                position: Some(mpos),
            };
            let landed = self.hurt(t, src.clone(), dmg);
            if landed && let Some(t) = self.index(target) {
                let kb_res = self.players[t]
                    .living
                    .attrs
                    .value(self.globals.attrs.knockback_resistance);
                let lift = 0.4 * (1.0 - kb_res).max(0.0);
                if lift > 0.0 {
                    self.players[t].living.velocity[1] += lift;
                    let p = &self.players[t];
                    p.send(&SetEntityMotion {
                        id: p.carry.entity_id,
                        velocity: p.living.velocity,
                    });
                    let vel = p.living.velocity;
                    // `hurt` already marked the victim; `track` broadcasts the final velocity
                    // and notifies the guard once, so don't queue a duplicate here.
                    if !p.living.hurt_marked {
                        self.notify_guard_velocity(t, vel);
                    }
                }
            }
            if landed {
                self.post_attack_player(target, &src, None);
            }
        } else {
            if let MobKind::Silverfish { attack_cooldown } = &mut self.mobs[k].kind {
                *attack_cooldown = 20;
            }
            let ty = self
                .globals
                .combat
                .damage
                .index("minecraft:mob_attack")
                .unwrap_or(0);
            let src = DamageSource {
                ty,
                causing: Some((mob_id, mob_type.clone())),
                direct: Some((mob_id, mob_type)),
                position: Some(mpos),
            };
            if self.hurt(t, src.clone(), 1.0) {
                self.post_attack_player(target, &src, None);
            }
        }
    }

    fn step_mob_physics(&mut self, k: usize) {
        let mob = &mut self.mobs[k];
        let bbox = mob.bounding_box();
        let want = mob.vel;
        let moved = physics::collide(&self.world, &self.maps.blocks, bbox, want);
        for axis in 0..3 {
            mob.pos[axis] += moved[axis];
            if (moved[axis] - want[axis]).abs() > 1.0E-7 {
                mob.vel[axis] = 0.0;
            }
        }
        let vertical = (moved[1] - want[1]).abs() > 1.0E-7;
        let on_ground = vertical && want[1] < 0.0;
        // Step up automatically if blocked horizontally against a 1-block obstacle while chasing.
        if on_ground
            && !mob.knocked
            && (moved[0].abs() < want[0].abs() * 0.25 || moved[2].abs() < want[2].abs() * 0.25)
            && (want[0].abs() > 0.01 || want[2].abs() > 0.01)
        {
            mob.vel[1] = 0.42;
            mob.on_ground = false;
        } else {
            mob.on_ground = on_ground;
        }
        mob.vel[1] = (mob.vel[1] - GRAVITY) * VERTICAL_DRAG;
        // Friction only matters for motion the AI does not set anew every tick (knockback,
        // explosions, mobs without AI); without it a hit mob slid until it met a wall.
        let drag = if on_ground { GROUND_DRAG } else { AIR_DRAG };
        for axis in [0, 2] {
            mob.vel[axis] *= drag;
            if mob.vel[axis].abs() < 0.003 {
                mob.vel[axis] = 0.0;
            }
        }
        let speed = mob.kind.movement_speed().max(0.1);
        if on_ground && mob.vel[0] * mob.vel[0] + mob.vel[2] * mob.vel[2] < speed * speed {
            mob.knocked = false;
        }
        if mob.pos[1] < -64.0 {
            mob.removed = true;
        }
    }

    /// `Creeper.explodeCreeper`: TNT-like explosion at creeper radius * powered multiplier,
    /// discarding the creeper and spawning an `AreaEffectCloud` if it carries effects.
    fn explode_creeper(&mut self, k: usize) {
        let (mob_id, pos, powered, radius, igniter, effects) = {
            let mob = &mut self.mobs[k];
            mob.removed = true;
            let MobKind::Creeper {
                powered,
                explosion_radius,
                igniter,
                effects,
                ..
            } = &mut mob.kind
            else {
                return;
            };
            (
                mob.id,
                mob.pos,
                *powered,
                *explosion_radius,
                *igniter,
                std::mem::take(effects),
            )
        };
        let scale = if powered { 2.0 } else { 1.0 };
        let radius = radius as f32 * scale;
        let mut ev = hk::ExplosionPrime {
            entity: mob_id,
            cause: hk::ExplosionCause::Mob,
            radius,
            fire: false,
            cancelled: false,
        };
        self.fire(&mut ev);
        if !ev.cancelled {
            let interaction = if self.profile.rules.mob_griefing {
                self.interaction_for(self.profile.rules.mob_explosion_drop_decay)
            } else {
                Interaction::Keep
            };
            self.explode(Explosion {
                center: pos,
                radius: ev.radius,
                fire: ev.fire,
                interaction,
                cause: hk::ExplosionCause::Mob,
                owner: igniter,
                source: Some((mob_id, "minecraft:creeper")),
                causing: Some((mob_id, "minecraft:creeper")),
                damage_type: Some("minecraft:explosion"),
                water_at: None,
                ..Explosion::new([0.0; 3], 0.0)
            });
        }
        if !effects.is_empty() {
            // `Creeper.spawnLingeringCloud`: radius 2.5 -> 0 over 300 ticks at -2.5/300 per
            // tick, wait 10, `potionDurationScale` 0.25, `radiusOnUse` -0.5.
            self.spawn_area_effect_cloud(CloudSpec {
                pos,
                radius: 2.5,
                radius_per_tick: -2.5 / 300.0,
                radius_on_use: -0.5,
                duration: 300,
                duration_on_use: 0,
                wait_time: 10,
                reapplication_delay: 20,
                owner: igniter,
                owner_entity_id: Some(mob_id),
                owner_type: "minecraft:creeper",
                effects,
                potion_duration_scale: 0.25,
                dragon_breath: false,
            });
        }
    }

    /// Sends spawns, movement, and entity data for all mobs.
    pub(super) fn track_mobs(&mut self) {
        let mut k = 0;
        while k < self.mobs.len() {
            if self.mobs[k].removed {
                let mob = self.mobs.swap_remove(k);
                let gone = RemoveEntities(vec![mob.id]);
                for viewer in &self.players {
                    if mob.seen_by.contains(&viewer.uuid()) {
                        viewer.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.mobs.len() {
            self.track_mob(k);
        }
        for k in 0..self.mobs.len() {
            let mob = &mut self.mobs[k];
            let dirty = std::mem::take(&mut mob.data_dirty);
            let h_dirty = std::mem::take(&mut mob.health_dirty);
            let f_dirty = std::mem::take(&mut mob.fire_dirty);
            if self.players.is_empty() {
                mob.tracker
                    .idle_moving(mob.pos, mob.yaw, mob.pitch, mob.yaw, mob.vel);
                continue;
            }
            let change = mob.tracker.send_changes_moving(
                mob.pos,
                mob.yaw,
                mob.pitch,
                mob.yaw,
                mob.on_ground,
                dirty || h_dirty || f_dirty,
                mob.vel,
            );
            let mob = &self.mobs[k];
            let mut entries = if dirty {
                mob_kind_data(mob, false)
            } else {
                Vec::new()
            };
            if f_dirty {
                let flags = if mob.fire_ticks > 0 { 0x01 } else { 0x00 };
                entries.push(DataEntry {
                    index: 0,
                    serializer: 0,
                    value: DataValue::Byte(flags),
                });
            }
            if h_dirty {
                entries.push(DataEntry {
                    index: 9,
                    serializer: 3, // Float (`DATA_HEALTH_ID`)
                    value: DataValue::Float(mob.health),
                });
            }
            let data = (!entries.is_empty()).then_some(SetEntityData {
                entity_id: mob.id,
                entries,
            });
            for viewer in &self.players {
                if !mob.seen_by.contains(&viewer.uuid()) {
                    continue;
                }
                let id = mob.id;
                if let Some(m) = change.motion {
                    viewer.send(&SetEntityMotion { id, velocity: m });
                }
                match change.movement {
                    Movement::None => {}
                    Movement::Pos(d) => viewer.send(&MoveEntityPos(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: None,
                        on_ground: mob.on_ground,
                    })),
                    Movement::Rot(yaw, pitch) => viewer.send(&MoveEntityRot(MoveEntity {
                        id,
                        delta: None,
                        rot: Some((yaw, pitch)),
                        on_ground: mob.on_ground,
                    })),
                    Movement::PosRot(d, yaw, pitch) => viewer.send(&MoveEntityPosRot(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: Some((yaw, pitch)),
                        on_ground: mob.on_ground,
                    })),
                    Movement::Sync => {
                        if viewer.carry.version >= ProtocolVersion::V768 {
                            viewer.send(&EntityPositionSync {
                                id,
                                pos: mob.pos,
                                delta: mob.vel,
                                yaw: mob.yaw,
                                pitch: mob.pitch,
                                head_yaw: mob.yaw,
                                on_ground: mob.on_ground,
                            });
                        } else {
                            viewer.send(&TeleportEntityLegacy {
                                id,
                                pos: mob.pos,
                                yaw: pack_degrees(mob.yaw),
                                pitch: pack_degrees(mob.pitch),
                                on_ground: mob.on_ground,
                            });
                        }
                    }
                }
                if let Some(hy) = change.head {
                    viewer.send(&RotateHead { id, head_yaw: hy });
                }
                if let Some(pk) = &data {
                    viewer.send(pk);
                }
            }
        }
    }

    fn track_mob(&mut self, k: usize) {
        if self.mobs[k].removed {
            return;
        }
        for viewer_index in 0..self.players.len() {
            let (mob, viewer) = (&self.mobs[k], &self.players[viewer_index]);
            let chunk = ChunkPos::new((mob.pos[0].floor() as i32) >> 4, (mob.pos[2].floor() as i32) >> 4);
            let should = in_range(viewer.pos, mob.pos, TRACKING_RANGE, self.view_distance)
                && viewer.view.sent.contains(&chunk);
            let tracked = mob.seen_by.contains(&viewer.uuid());
            if should && !tracked {
                viewer.send(&AddEntity {
                    id: mob.id,
                    uuid: mob.uuid,
                    entity_type: self.entity_type_id(viewer.carry.version, mob.kind.entity_type()),
                    pos: mob.pos,
                    velocity: mob.vel,
                    pitch: pack_degrees(mob.pitch),
                    yaw: pack_degrees(mob.yaw),
                    head_yaw: pack_degrees(mob.yaw),
                    data: 0,
                });
                let mut entries = mob_kind_data(mob, true);
                if mob.health < mob.max_health {
                    entries.push(DataEntry {
                        index: 9,
                        serializer: 3,
                        value: DataValue::Float(mob.health),
                    });
                }
                if !entries.is_empty() {
                    viewer.send(&SetEntityData {
                        entity_id: mob.id,
                        entries,
                    });
                }
                let uuid = viewer.uuid();
                self.mobs[k].seen_by.insert(uuid);
            } else if !should && tracked {
                viewer.send(&RemoveEntities(vec![mob.id]));
                let uuid = viewer.uuid();
                self.mobs[k].seen_by.remove(&uuid);
            }
        }
    }
}

fn mob_kind_data(mob: &Mob, spawn: bool) -> Vec<DataEntry> {
    let mut entries = Vec::new();
    if spawn && mob.fire_ticks > 0 {
        entries.push(DataEntry {
            index: 0,
            serializer: 0,
            value: DataValue::Byte(0x01),
        });
    }
    match &mob.kind {
        MobKind::Creeper {
            swell_dir,
            powered,
            ignited,
            ..
        } => {
            if !spawn || *swell_dir != -1 {
                entries.push(DataEntry {
                    index: 16,
                    serializer: 1,
                    value: DataValue::Int(*swell_dir),
                });
            }
            if !spawn || *powered {
                entries.push(DataEntry {
                    index: 17,
                    serializer: 8,
                    value: DataValue::Bool(*powered),
                });
            }
            if !spawn || *ignited {
                entries.push(DataEntry {
                    index: 18,
                    serializer: 8,
                    value: DataValue::Bool(*ignited),
                });
            }
        }
        MobKind::IronGolem { player_created, .. } => {
            if *player_created {
                entries.push(DataEntry {
                    index: 16,
                    serializer: 0,
                    value: DataValue::Byte(0x01),
                });
            }
        }
        MobKind::Silverfish { .. } | MobKind::Villager | MobKind::SnowGolem | MobKind::Static { .. } => {}
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::containers::test_support;
    use meteus_runtime::Runnable;
    use vanilla_combat::DamageSource;

    fn arrow_source(inst: &Instance) -> DamageSource {
        DamageSource {
            ty: inst.globals.combat.damage.index("minecraft:arrow").unwrap_or(0),
            causing: None,
            direct: Some((1234, "minecraft:arrow".into())),
            // The test has no live projectile entity for id 1234, so `hurt_mob` falls back
            // to the source position: one block west of the victim at x = 0.5.
            position: Some([-0.5, 70.0, 1.5]),
        }
    }

    #[test]
    fn arrow_punch_keeps_default_knockback_and_adds_the_push() {
        // No Punch: only the default `LivingEntity.knockback(0.4)` inside `hurt_mob`.
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].on_ground = true;
        let src = arrow_source(&inst);
        assert!(inst.hurt_mob(0, src.clone(), 5.0, None, None, None));
        assert!((inst.mobs[0].vel[0] - 0.4).abs() < 1.0E-12);
        assert!((inst.mobs[0].vel[1] - 0.4).abs() < 1.0E-12);
        assert!(inst.mobs[0].vel[2].abs() < 1.0E-12);

        // Punch I: `projectiles.rs` passes the `punch * 0.6` = 0.6 push; vanilla keeps the
        // default 0.4 knockback and adds `AbstractArrow.doKnockback`'s push (0.6 horizontal,
        // +0.1 Y even while airborne).
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].on_ground = false;
        let src = arrow_source(&inst);
        assert!(inst.hurt_mob(0, src.clone(), 5.0, Some((0.6, [-1.0, 0.0, 0.0])), None, None));
        assert!(
            (inst.mobs[0].vel[0] - 1.0).abs() < 1.0E-12,
            "0.4 knockback + 0.6 push"
        );
        assert!((inst.mobs[0].vel[1] - 0.1).abs() < 1.0E-12, "push adds +0.1 Y");
        assert!(inst.mobs[0].vel[2].abs() < 1.0E-12);

        // Punch II: 1.2 push on top of the 0.4 knockback; the default resolves first.
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].on_ground = true;
        let src = arrow_source(&inst);
        assert!(inst.hurt_mob(0, src.clone(), 5.0, Some((1.2, [-1.0, 0.0, 0.0])), None, None));
        assert!((inst.mobs[0].vel[0] - 1.6).abs() < 1.0E-12);
        assert!((inst.mobs[0].vel[1] - 0.5).abs() < 1.0E-12);

        // Knockback resistance (iron golem 1.0) cancels both parts.
        let mut inst = test_support::instance();
        inst.spawn_iron_golem([0.5, 70.0, 1.5], None, None);
        let src = arrow_source(&inst);
        assert!(inst.hurt_mob(0, src.clone(), 5.0, Some((0.6, [-1.0, 0.0, 0.0])), None, None));
        assert_eq!(inst.mobs[0].vel, [0.0; 3]);

        // Partial hits inside the invulnerability window apply the push but not the default
        // 0.4 knockback (`tookFullDamage` is false in `LivingEntity.hurtServer`).
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].invuln_time = 15;
        inst.mobs[0].last_hurt = 2.0;
        inst.mobs[0].on_ground = true;
        let src = arrow_source(&inst);
        assert!(inst.hurt_mob(0, src, 5.0, Some((0.6, [-1.0, 0.0, 0.0])), None, None));
        assert_eq!(inst.mobs[0].health, 17.0);
        assert!((inst.mobs[0].vel[0] - 0.6).abs() < 1.0E-12);
        assert!((inst.mobs[0].vel[1] - 0.1).abs() < 1.0E-12);
    }

    #[test]
    fn zero_damage_hurt_still_lands_as_a_full_hit() {
        // `LivingEntity.hurtServer` accepts 0 damage: thrown snowballs, eggs and ender pearls
        // call `hurt(damageSources().thrown(...), 0.0F)` and still trigger the default
        // `knockback(0.4)` and `hurtTime` on non-player living entities.
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].on_ground = true;
        let src = DamageSource {
            ty: inst.globals.combat.damage.index("minecraft:thrown").unwrap_or(0),
            causing: None,
            direct: Some((1234, "minecraft:snowball".into())),
            position: Some([-0.5, 70.0, 1.5]),
        };
        assert!(inst.hurt_mob(0, src.clone(), 0.0, None, None, None));
        assert_eq!(inst.mobs[0].health, 20.0, "zero damage leaves health untouched");
        assert!((inst.mobs[0].vel[0] - 0.4).abs() < 1.0E-12);
        assert!((inst.mobs[0].vel[1] - 0.4).abs() < 1.0E-12);
        assert_eq!(inst.mobs[0].hurt_time, 10);

        // The next zero-damage hit inside the invulnerability window is rejected
        // (`damage <= lastHurt` in `LivingEntity.hurtServer`).
        assert!(!inst.hurt_mob(0, src, 0.0, None, None, None));
        assert_eq!(inst.mobs[0].vel, [0.4, 0.4, 0.0]);
    }

    #[test]
    fn creeper_lingering_cloud_uses_vanilla_duration_and_scale() {
        let mut inst = test_support::instance();
        let (_far, _far_out) = test_support::attach(&mut inst, "Far", [8.5, 70.0, 8.5], 0);
        let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
        for x in -1..=1 {
            for z in 0..=2 {
                inst.place(BlockPos::new(x, 69, z), stone);
            }
        }
        let cid = inst.spawn_creeper([0.5, 70.0, 1.5]);
        let poison = inst.globals.effects.get("minecraft:poison").unwrap();
        assert!(inst.add_creeper_effect(cid, Effect::new(poison, 0, 200)));
        assert!(inst.ignite_creeper(cid));
        for _ in 0..60 {
            inst.tick();
            if !inst.clouds.is_empty() {
                break;
            }
        }
        assert_eq!(
            inst.clouds.len(),
            1,
            "creeper explosion spawns its lingering cloud"
        );
        let cloud = &inst.clouds[0];
        assert_eq!(cloud.radius, 2.5);
        assert_eq!(cloud.radius_on_use, -0.5);
        assert_eq!(cloud.wait_time, 10);
        assert_eq!(
            cloud.duration, 300,
            "vanilla Creeper.spawnLingeringCloud duration"
        );
        assert!(
            (cloud.radius_per_tick - (-2.5 / 300.0)).abs() < 1.0E-6,
            "radius shrinks by radius / duration, not radius / 600"
        );
        assert_eq!(cloud.potion_duration_scale, 0.25);
    }

    #[test]
    fn mob_path_starts_at_the_first_waypoint() {
        let mut inst = test_support::instance();
        let (target, _target_out) = test_support::attach(&mut inst, "Goal", [4.5, 70.0, 0.5], 0);
        let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
        for x in -3..=5 {
            for z in -3..=3 {
                inst.place(BlockPos::new(x, 69, z), stone);
            }
        }
        for z in -1..=1 {
            inst.place(BlockPos::new(2, 70, z), stone);
            inst.place(BlockPos::new(2, 71, z), stone);
        }
        inst.spawn_creeper([0.5, 70.0, 0.5]);
        inst.pursue_target(0, target);
        let mob = &inst.mobs[0];
        assert!(mob.path.len() >= 2, "the wall forces a multi-waypoint detour");
        assert_eq!(
            mob.path_idx, 0,
            "find_path excludes start, so waypoint 0 must not be skipped"
        );
        let wp = mob.path[0];
        let speed = mob.kind.movement_speed();
        let dx = wp.x as f64 + 0.5 - mob.pos[0];
        let dz = wp.z as f64 + 0.5 - mob.pos[2];
        let len = (dx * dx + dz * dz).sqrt();
        assert!((mob.vel[0] - dx / len * speed).abs() < 1.0E-9);
        assert!((mob.vel[2] - dz / len * speed).abs() < 1.0E-9);
    }
}
