//! Projectiles: snowballs, eggs, ender pearls, splash potions (`ThrowableProjectile`) and
//! arrows (`AbstractArrow`), with vanilla physics order, owner exclusion, hit detection,
//! hits on players and end crystals, tracking; the bow; burning (Flame); large fireballs
//! (`AbstractHurtingProjectile`).

use super::{Instance, Player};
use crate::effects::{Effect, TickAction, tick_action};
use crate::hooks as hk;
use crate::item::{Comp, CompKind, ItemStack};
use crate::living::enchantments;
use crate::physics::{self, Aabb};
use crate::tracker::{EntityTracker, Movement, in_range};
use mc_proto::ProtocolVersion;
use mc_proto::packets::combat::*;
use mc_proto::packets::inventory::put_slot;
use mc_proto::packets::play::*;
use mc_types::ChunkPos;
use std::collections::HashSet;
use uuid::Uuid;
use vanilla_combat::DamageSource;
use vanilla_combat::enchant::Component as Ench;

/// Spigot `entity-tracking-range.other`.
const PROJECTILE_RANGE: i32 = 64;
const ARROW_LIFETIME: i32 = 1200;

#[derive(Clone, Debug)]
pub enum Kind {
    Snowball,
    /// 26.4: hurts by its speed (`Instance::set_frost_rules`).
    IceBall,
    Egg,
    Pearl,
    Potion(ItemStack),
    /// Bottle o' enchanting.
    XpBottle,
    Arrow {
        base_damage: f64,
        crit: bool,
        weapon: ItemStack,
        ammo: ItemStack,
        spectral: bool,
        pickup: bool,
        in_ground: bool,
        ground_ticks: i32,
    },
    /// A normally thrown trident. Enchanted return/riptide/channeling mechanics are separate.
    Trident {
        weapon: ItemStack,
        pickup: bool,
        in_ground: bool,
        ground_ticks: i32,
        dealt_damage: bool,
        foil: bool,
        loyalty: u8,
    },
    /// `WindCharge`: no gravity or inertia; bursts for knockback without explosion damage.
    WindCharge,
    /// `LargeFireball`: explodes on impact.
    Fireball {
        power: i32,
        accel: f64,
    },
    /// `DragonFireball`: launches a `minecraft:dragon_breath` `AreaEffectCloud` on impact.
    DragonFireball {
        accel: f64,
    },
    /// A hanging icicle, sulfur spike or dripstone that lost its ceiling: hits only what
    /// stands where it lands.
    Spike {
        state: mc_data::blocks::BlockState,
        from_y: f64,
        /// Blocks in the column (damage per block fallen).
        length: i32,
    },
    Firework {
        item: ItemStack,
        lifetime: i32,
        shot_at_angle: bool,
        horizontal_collision: bool,
        attached: Option<Uuid>,
    },
}

impl Kind {
    fn entity_type(&self) -> &'static str {
        match self {
            Kind::Snowball => "minecraft:snowball",
            Kind::IceBall => "minecraft:ice_ball",
            Kind::Egg => "minecraft:egg",
            Kind::Pearl => "minecraft:ender_pearl",
            Kind::Potion(_) => "minecraft:splash_potion",
            Kind::XpBottle => "minecraft:experience_bottle",
            Kind::Arrow { spectral: true, .. } => "minecraft:spectral_arrow",
            Kind::Arrow { .. } => "minecraft:arrow",
            Kind::Trident { .. } => "minecraft:trident",
            Kind::WindCharge => "minecraft:wind_charge",
            Kind::Fireball { .. } => "minecraft:fireball",
            Kind::DragonFireball { .. } => "minecraft:dragon_fireball",
            Kind::Spike { .. } => "minecraft:falling_block",
            Kind::Firework { .. } => "minecraft:firework_rocket",
        }
    }
}

pub struct Projectile {
    pub id: i32,
    uuid: Uuid,
    pub kind: Kind,
    pub pos: [f64; 3],
    pub(super) old_pos: [f64; 3],
    pub vel: [f64; 3],
    pub(super) owner: Option<Uuid>,
    pub(super) origin: Option<hk::CombatScope>,
    pub(super) owner_id: i32,
    pub(super) left_owner: bool,
    pub(super) tick_count: i32,
    pub removed: bool,
    on_fire: bool,
    /// Entity.wasTouchingWater; AbstractArrow refreshes it at the end of an airborne tick.
    pub(super) was_touching_water: bool,
    pierce: u8,
    pierced: HashSet<i32>,
    data_dirty: bool,
    hit_sound: &'static str,
    pub(super) tracker: EntityTracker,
    pub(super) seen_by: HashSet<Uuid>,
    /// `Entity.noPhysics` / trident return sound tick count.
    pub(super) no_physics: bool,
    pub(super) return_ticks: u32,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
}

fn bbox(pos: [f64; 3], kind: &Kind) -> Aabb {
    if matches!(kind, Kind::WindCharge) {
        return [
            pos[0] - 0.15625,
            pos[1] - 0.15,
            pos[2] - 0.15625,
            pos[0] + 0.15625,
            pos[1] + 0.1625,
            pos[2] + 0.15625,
        ];
    }
    let w = match kind {
        Kind::Arrow { .. } | Kind::Trident { .. } => 0.5,
        Kind::Fireball { .. } | Kind::DragonFireball { .. } => 1.0,
        _ => 0.25,
    };
    physics::entity_box(pos, w, w)
}

impl Projectile {
    pub(super) fn pierce_level(&self) -> u8 {
        self.pierce
    }
    pub fn bounding_box(&self) -> Aabb {
        bbox(self.pos, &self.kind)
    }

    pub fn eye_height(&self) -> f64 {
        match self.kind {
            Kind::Arrow { .. } | Kind::Trident { .. } => 0.13,
            Kind::Fireball { .. } | Kind::DragonFireball { .. } => 0.85,
            Kind::WindCharge => 0.0,
            _ => 0.2125,
        }
    }

    /// `Projectile.calculateHorizontalHurtKnockbackDirection`: along the flight. Thrown potions
    /// and firework rockets override it with the way from them to the victim, which is what
    /// `None` (the source position) gives.
    pub(super) fn hurt_direction(&self) -> Option<(f64, f64)> {
        (!matches!(self.kind, Kind::Potion(_) | Kind::Firework { .. })).then_some((self.vel[0], self.vel[2]))
    }

    /// `Projectile.updateRotation`: a fifth of the way towards the direction of `motion`
    /// (backwards while a trident returns).
    pub(super) fn lerp_rotation(&mut self, motion: [f64; 3]) {
        let sign = if self.no_physics { -1.0 } else { 1.0 };
        let horizontal = (motion[0] * motion[0] + motion[2] * motion[2]).sqrt();
        let yaw = (sign * motion[0]).atan2(sign * motion[2]).to_degrees() as f32;
        let pitch = motion[1].atan2(horizontal).to_degrees() as f32;
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
    }

    pub fn is_fireball(&self) -> bool {
        matches!(self.kind, Kind::Fireball { .. })
    }

    pub fn is_dragon_fireball(&self) -> bool {
        matches!(self.kind, Kind::DragonFireball { .. })
    }

    pub fn is_wind_charge(&self) -> bool {
        matches!(self.kind, Kind::WindCharge)
    }

    /// `Entity.push` from an explosion; redirectable projectiles (fireballs) change owner.
    pub fn push(&mut self, v: [f64; 3], owner: Option<Uuid>) {
        if self.is_wind_charge() {
            return;
        }
        if matches!(
            self.kind,
            Kind::Arrow { in_ground: true, .. } | Kind::Trident { in_ground: true, .. }
        ) {
            return;
        }
        self.vel = [self.vel[0] + v[0], self.vel[1] + v[1], self.vel[2] + v[2]];
        if self.is_fireball() {
            self.owner = owner;
        }
    }
}

/// `Projectile.lerpRotation` (`Mth.lerp(0.2F, current, target)` the short way round).
pub(super) fn lerp_rotation(current: f32, target: f32) -> f32 {
    let mut from = current;
    while target - from < -180.0 {
        from -= 360.0;
    }
    while target - from >= 180.0 {
        from += 360.0;
    }
    from + 0.2 * (target - from)
}

/// `ThrownTrident.onHitEntity`: `ProjectileDeflection.REVERSE` halves and turns the motion,
/// then it is multiplied by (0.02, 0.2, 0.02).
fn trident_rebound(v: [f64; 3]) -> [f64; 3] {
    [v[0] * -0.5 * 0.02, v[1] * -0.5 * 0.2, v[2] * -0.5 * 0.02]
}

/// What a projectile hit.
#[derive(Clone, Copy)]
pub(super) enum Target {
    Player(usize),
    Crystal(usize),
    Mob(usize),
    DragonPart { dragon_idx: usize, part_idx: usize },
}

fn player_box(p: &Player) -> Aabb {
    physics::entity_box(p.pos, 0.6, p.height())
}

/// `RandomSource.triangle(mode, deviation)`.
fn triangle(rng: &mut super::Rng, deviation: f64) -> f64 {
    deviation * (rng.next_f64() - rng.next_f64())
}

impl Instance {
    pub(super) fn entity_type_id(&self, v: ProtocolVersion, name: &str) -> i32 {
        let ids = &self.globals.ids[&v].entity_types;
        // 1.21.5 split `potion` into splash/lingering entity types.
        ids.get(name)
            .or_else(|| {
                matches!(name, "minecraft:splash_potion" | "minecraft:lingering_potion")
                    .then(|| ids.get("minecraft:potion"))
                    .flatten()
            })
            .copied()
            .unwrap_or(0)
    }

    /// `Projectile.shootFromRotation` from a player's eyes (eye y - 0.1).
    pub(super) fn launch(
        &mut self,
        i: usize,
        kind: Kind,
        pitch_offset: f32,
        velocity: f32,
        inaccuracy: f32,
    ) -> usize {
        let p = &self.players[i];
        let eye = p.pos[1] + p.eye_height();
        let (pitch, yaw) = (p.pitch, p.yaw);
        let (on_ground, known) = (p.on_ground, p.last_move);
        let [x, y, z] = mc_types::mth::shoot_direction(yaw, pitch, pitch_offset);
        let len = (x * x + y * y + z * z).sqrt();
        let dev = 0.0172275 * inaccuracy as f64;
        let mut v = [
            (x / len + triangle(&mut self.rng, dev)) * velocity as f64,
            (y / len + triangle(&mut self.rng, dev)) * velocity as f64,
            (z / len + triangle(&mut self.rng, dev)) * velocity as f64,
        ];
        v[0] += known[0];
        v[2] += known[2];
        if !on_ground {
            v[1] += known[1];
        }
        let pos = [self.players[i].pos[0], eye - 0.1, self.players[i].pos[2]];
        self.spawn_projectile(i, kind, pos, v)
    }

    /// A projectile nobody threw, at rest.
    pub(super) fn spawn_loose_projectile(&mut self, kind: Kind, pos: [f64; 3]) {
        let id = self.globals.allocate_entity_ids(1);
        self.projectiles.push(Projectile {
            id,
            uuid: self.next_entity_uuid(id),
            kind,
            pos,
            old_pos: pos,
            vel: [0.0; 3],
            owner: None,
            origin: None,
            owner_id: 0,
            left_owner: true,
            tick_count: 0,
            removed: false,
            on_fire: false,
            was_touching_water: false,
            pierce: 0,
            pierced: HashSet::new(),
            data_dirty: false,
            hit_sound: "",
            tracker: EntityTracker::new(20, pos, 0.0, 0.0, 0.0, false).tracking_delta([0.0; 3]),
            seen_by: HashSet::new(),
            no_physics: false,
            return_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        });
    }

    pub(super) fn spawn_projectile(&mut self, i: usize, kind: Kind, pos: [f64; 3], v: [f64; 3]) -> usize {
        let (owner, owner_id) = (self.players[i].uuid(), self.players[i].carry.entity_id);
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        let h = (v[0] * v[0] + v[2] * v[2]).sqrt();
        let (yaw, pitch) = (
            (v[0].atan2(v[2]).to_degrees()) as f32,
            (v[1].atan2(h).to_degrees()) as f32,
        );
        let tracker_interval = if matches!(kind, Kind::Arrow { .. } | Kind::Trident { .. }) {
            20
        } else {
            10
        };
        let pierce = if let Kind::Arrow { weapon, .. } = &kind {
            self.globals
                .combat
                .modify(
                    Ench::ProjectilePiercing,
                    enchantments(weapon),
                    0.0,
                    "minecraft:player",
                    None,
                    None,
                    None,
                    &mut || 0.5,
                )
                .clamp(0.0, 127.0) as u8
        } else {
            0
        };
        let hit_sound = match &kind {
            Kind::Trident { .. } => "minecraft:item.trident.hit",
            Kind::Arrow { weapon, .. }
                if self.globals.items.info(weapon.item).name == "minecraft:crossbow" =>
            {
                "minecraft:item.crossbow.hit"
            }
            _ => "minecraft:entity.arrow.hit",
        };
        self.projectiles.push(Projectile {
            id,
            uuid,
            kind,
            pos,
            old_pos: pos,
            vel: v,
            owner: Some(owner),
            origin: self.combat_scope(owner),
            owner_id,
            left_owner: false,
            tick_count: 0,
            removed: false,
            on_fire: false,
            was_touching_water: false,
            pierce,
            pierced: HashSet::new(),
            data_dirty: false,
            hit_sound,
            tracker: EntityTracker::new(tracker_interval, pos, yaw, pitch, 0.0, false).tracking_delta(v),
            seen_by: HashSet::new(),
            no_physics: false,
            return_ticks: 0,
            yaw,
            pitch,
        });
        self.projectiles.len() - 1
    }

    /// Paper's shoot event runs after velocity is set, before the new entity is tracked.
    pub(super) fn shoot_bow_hook(
        &mut self,
        i: usize,
        k: usize,
        hand: i32,
        force: f32,
        weapon: &ItemStack,
    ) -> bool {
        let p = &self.projectiles[k];
        let ammo = match &p.kind {
            Kind::Arrow { ammo, .. } | Kind::Firework { item: ammo, .. } => ammo,
            _ => return false,
        };
        let player = self.players[i].uuid();
        let projectile = p.id;
        let mut event = hk::ShootBow {
            player,
            projectile,
            hand,
            weapon: weapon.clone(),
            ammunition: ammo.clone(),
            force,
            velocity: p.vel,
            cancelled: false,
        };
        self.fire(&mut event);
        let player_gone = self.index(player).is_none();
        let Some(p) = self.projectiles.iter_mut().find(|p| p.id == projectile) else {
            return false;
        };
        if event.cancelled || player_gone || !event.velocity.iter().all(|value| value.is_finite()) {
            p.removed = true;
            return false;
        }
        p.vel = event.velocity;
        let horizontal = (p.vel[0] * p.vel[0] + p.vel[2] * p.vel[2]).sqrt();
        p.yaw = p.vel[0].atan2(p.vel[2]).to_degrees() as f32;
        p.pitch = p.vel[1].atan2(horizontal).to_degrees() as f32;
        let interval = if matches!(p.kind, Kind::Arrow { .. } | Kind::Trident { .. }) {
            20
        } else {
            10
        };
        p.tracker = EntityTracker::new(interval, p.pos, p.yaw, p.pitch, 0.0, false).tracking_delta(p.vel);
        self.add_projectile(k)
    }

    /// `ServerLevel.addFreshEntity` fires the general launch event after the
    /// item/weapon event and before ChunkMap can send the spawn packet.
    pub(super) fn add_projectile(&mut self, k: usize) -> bool {
        let p = &self.projectiles[k];
        if p.removed {
            return false;
        }
        let mut event = hk::ProjectileLaunch {
            projectile: p.id,
            owner: p.owner,
            entity_type: p.kind.entity_type(),
            pos: p.pos,
            velocity: p.vel,
            cancelled: false,
        };
        self.fire(&mut event);
        let p = &mut self.projectiles[k];
        if p.removed || event.cancelled || !event.pos.iter().chain(&event.velocity).all(|v| v.is_finite()) {
            p.removed = true;
            return false;
        }
        p.pos = event.pos;
        p.old_pos = event.pos;
        p.vel = event.velocity;
        let interval = if matches!(p.kind, Kind::Arrow { .. } | Kind::Trident { .. }) {
            20
        } else {
            10
        };
        p.tracker = EntityTracker::new(interval, p.pos, p.yaw, p.pitch, 0.0, false).tracking_delta(p.vel);
        self.track_projectile(k);
        true
    }

    /// Delayed item launch: return whether the accepted launch consumes its item.
    pub(super) fn player_launch_hook(
        &mut self,
        i: usize,
        k: usize,
        hand: i32,
        item: &ItemStack,
    ) -> Option<bool> {
        let player = self.players[i].uuid();
        let p = &self.projectiles[k];
        let mut event = hk::PlayerLaunchProjectile {
            player,
            projectile: p.id,
            hand,
            item: item.clone(),
            velocity: p.vel,
            consume: true,
            cancelled: false,
        };
        self.fire(&mut event);
        if event.cancelled || self.index(player).is_none() || !event.velocity.iter().all(|v| v.is_finite()) {
            self.projectiles[k].removed = true;
            return None;
        }
        self.projectiles[k].vel = event.velocity;
        self.add_projectile(k).then_some(event.consume)
    }

    /// Throwing items on `use_item`; returns true if the item was a throwable.
    pub(super) fn throw_item(&mut self, i: usize, hand: i32) -> bool {
        let g = self.globals.clone();
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        if self.players[i].living.dead || self.players[i].game_mode == 3 {
            return true;
        }
        let stack = self.players[i].inventory.items[slot].clone();
        if stack.is_empty() || self.on_cooldown(i, &stack) {
            return stack.is_empty();
        }
        let name = g.items.info(stack.item).name.clone();
        let (kind, pitch_offset, velocity, sound) = match name.as_str() {
            "minecraft:snowball" => (Kind::Snowball, 0.0, 1.5, "minecraft:entity.snowball.throw"),
            "minecraft:ice_ball" => (Kind::IceBall, 0.0, 1.5, "minecraft:entity.ice_ball.throw"),
            "minecraft:egg" => (Kind::Egg, 0.0, 1.5, "minecraft:entity.egg.throw"),
            "minecraft:ender_pearl" => (Kind::Pearl, 0.0, 1.5, "minecraft:entity.ender_pearl.throw"),
            "minecraft:splash_potion" | "minecraft:lingering_potion" => (
                Kind::Potion(stack.copy_with_count(1)),
                -20.0,
                0.5,
                "minecraft:entity.splash_potion.throw",
            ),
            "minecraft:wind_charge" => (Kind::WindCharge, 0.0, 1.5, "minecraft:entity.wind_charge.throw"),
            "minecraft:experience_bottle" => (
                Kind::XpBottle,
                -20.0,
                0.7,
                "minecraft:entity.experience_bottle.throw",
            ),
            _ => return false,
        };
        let uuid = self.players[i].uuid();
        let k = self.launch(i, kind, pitch_offset, velocity, 1.0);
        if name == "minecraft:wind_charge" {
            // WindChargeItem uses the eye position, not ThrowableProjectile's eye - 0.1.
            self.projectiles[k].pos[1] += 0.1;
            self.projectiles[k].old_pos = self.projectiles[k].pos;
        }
        let Some(consume) = self.player_launch_hook(i, k, hand, &stack) else {
            if let Some(i) = self.index(uuid) {
                self.force_held_slot(i);
            }
            if matches!(name.as_str(), "minecraft:ender_pearl" | "minecraft:wind_charge") {
                self.set_cooldown(uuid, stack.item, 0);
            }
            return true;
        };
        if name == "minecraft:ender_pearl" {
            self.set_cooldown(uuid, stack.item, 20);
        } else if name == "minecraft:wind_charge" {
            self.set_cooldown(uuid, stack.item, 10);
        }
        let Some(i) = self.index(uuid) else { return true };
        if consume {
            if self.players[i].game_mode != 1
                && self.players[i].inventory.items[slot].same_item_same_components(&stack)
            {
                self.players[i].inventory.items[slot].shrink(1);
            }
        } else {
            self.force_held_slot(i);
        }
        let pos = self.players[i].pos;
        let pitch = 0.4 / (self.rng.next_f32() * 0.4 + 0.8);
        let category = if matches!(
            name.as_str(),
            "minecraft:egg" | "minecraft:splash_potion" | "minecraft:lingering_potion"
        ) {
            7
        } else {
            6
        };
        self.play_sound(pos, sound, category, 0.5, pitch);
        true
    }

    // ------------------------------------------------------------ trident

    /// `TridentItem.releaseUsing` for an ordinary (non-returning/non-riptide) throw.
    pub(super) fn release_trident(&mut self, i: usize, hand: i32, charge: i32, trident: ItemStack) {
        if charge < 10 || trident.is_empty() || trident.next_damage_will_break(&self.globals.items) {
            return;
        }
        let riptide = crate::mining::enchantment_level(&trident, "minecraft:riptide");
        if riptide > 0 {
            let pos = self.players[i].pos;
            if !(self.in_water_at(pos) || (self.weather.raining && self.can_see_sky(pos))) {
                return;
            }
            self.release_riptide(i, hand, trident, riptide);
            return;
        }
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        let creative = self.players[i].game_mode == 1;
        let player = self.players[i].uuid();
        let mut pickup_stack = trident.copy_with_count(1);
        let kind = Kind::Trident {
            weapon: pickup_stack.clone(),
            pickup: !creative,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: false,
            foil: trident.has_foil(),
            loyalty: crate::mining::enchantment_level(&trident, "minecraft:loyalty").clamp(0, 127) as u8,
        };
        let k = self.launch(i, kind, 0.0, 2.5, 1.0);
        let Some(consume) = self.player_launch_hook(i, k, hand, &trident) else {
            if let Some(i) = self.index(player) {
                self.force_held_slot(i);
            }
            return;
        };
        let Some(i) = self.index(player) else { return };
        if consume {
            self.hurt_without_breaking(&mut pickup_stack, creative);
        }
        let Some(id) = self.projectiles.get(k).map(|projectile| projectile.id) else {
            return;
        };
        let Some(projectile) = self.projectiles.iter_mut().find(|projectile| projectile.id == id) else {
            return;
        };
        let pos = projectile.pos;
        if let Kind::Trident { weapon, .. } = &mut projectile.kind {
            *weapon = pickup_stack;
        }
        if consume && !creative && self.players[i].inventory.items[slot].same_item_same_components(&trident) {
            self.players[i].inventory.items[slot].shrink(1);
        }
        self.play_sound(pos, "minecraft:item.trident.throw", 7, 1.0, 1.0);
    }

    /// `ItemStack.hurtWithoutBreaking`: creative pays nothing, Unbreaking can avoid damage,
    /// and the item remains at max - 1 rather than breaking.
    pub(super) fn hurt_without_breaking(&mut self, stack: &mut ItemStack, creative: bool) {
        let max = stack.max_damage(&self.globals.items);
        if creative || max <= 0 || stack.get(CompKind::Unbreakable).is_some() {
            return;
        }
        let unbreaking = crate::mining::enchantment_level(stack, "minecraft:unbreaking");
        let take = if unbreaking == 0 {
            1
        } else {
            i32::from(self.rng.next_f32() >= unbreaking as f32 / (unbreaking as f32 + 1.0))
        };
        if take == 0 {
            return;
        }
        let old = match stack.get(CompKind::Damage) {
            Some(Comp::Damage(damage)) => *damage,
            _ => 0,
        };
        stack.set(Comp::Damage((old + take).min(max - 1)));
    }

    // ------------------------------------------------------------ bow

    /// `Player.getProjectile` for a bow: the arrow stack slot, if any.
    pub(super) fn find_arrow(&self, i: usize) -> Option<usize> {
        let g = &self.globals;
        let inv = &self.players[i].inventory;
        let is_arrow = |s: &ItemStack| {
            !s.is_empty()
                && matches!(
                    g.items.info(s.item).name.as_str(),
                    "minecraft:arrow" | "minecraft:tipped_arrow" | "minecraft:spectral_arrow"
                )
        };
        if is_arrow(&inv.items[crate::menu::OFFHAND]) {
            return Some(crate::menu::OFFHAND);
        }
        if is_arrow(inv.selected_item()) {
            return Some(inv.selected);
        }
        (0..36).find(|&k| is_arrow(&inv.items[k]))
    }

    pub(super) fn is_bow(&self, s: &ItemStack) -> bool {
        !s.is_empty() && self.globals.items.info(s.item).name == "minecraft:bow"
    }

    /// `BowItem.releaseUsing`.
    pub(super) fn release_bow(&mut self, i: usize, hand: i32, charge: i32, bow: ItemStack) {
        let f = charge as f32 / 20.0;
        let power = ((f * f + f * 2.0) / 3.0).min(1.0);
        if power < 0.1 {
            return;
        }
        let creative = self.players[i].game_mode == 1;
        let player = self.players[i].uuid();
        let weapon_slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        let infinity = crate::mining::enchantment_level(&bow, "minecraft:infinity") > 0;
        let arrow_slot = self.find_arrow(i);
        if arrow_slot.is_none() && !creative {
            return;
        }
        let ammo = arrow_slot.map_or_else(
            || ItemStack::new(self.globals.items.get("arrow").unwrap(), 1),
            |slot| self.players[i].inventory.items[slot].copy_with_count(1),
        );
        // Infinity's ammo_use predicate only matches the ordinary arrow.
        let infinite_ammo = infinity && self.globals.items.info(ammo.item).name == "minecraft:arrow";
        let spectral = self.globals.items.info(ammo.item).name == "minecraft:spectral_arrow";
        let flame = crate::mining::enchantment_level(&bow, "minecraft:flame") > 0;
        let ammo = if creative || infinite_ammo {
            ammo.with(Comp::IntangibleProjectile)
        } else {
            ammo
        };
        let pickup = ammo.get(CompKind::IntangibleProjectile).is_none();
        // ProjectileWeaponItem.draw consumes before the shoot event; cancelling a shot
        // does not refund that ammunition, but does skip weapon durability.
        if !creative
            && !infinite_ammo
            && let Some(slot) = arrow_slot
        {
            self.players[i].inventory.items[slot].shrink(1);
        }
        let k = self.launch(
            i,
            Kind::Arrow {
                base_damage: 2.0,
                crit: power == 1.0,
                weapon: bow.clone(),
                ammo,
                spectral,
                pickup,
                in_ground: false,
                ground_ticks: 0,
            },
            0.0,
            power * 3.0,
            1.0,
        );
        self.projectiles[k].on_fire = flame;
        let fired = self.shoot_bow_hook(i, k, hand, power, &bow);
        let Some(i) = self.index(player) else { return };
        let pos = self.players[i].pos;
        let pitch = 1.0 / (self.rng.next_f32() * 0.4 + 1.2) + power * 0.5;
        self.play_sound(pos, "minecraft:entity.arrow.shoot", 7, 1.0, pitch);
        if fired
            && self.players[i].game_mode != 1
            && self.players[i].inventory.items[weapon_slot].same_item(&bow)
        {
            self.damage_slot(i, weapon_slot, 1);
        }
    }

    // ------------------------------------------------------------ ticking

    /// Players a projectile can hit along `from -> to`: (player index, fraction).
    pub(super) fn projectile_target(
        &self,
        p: &Projectile,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Option<(Target, f64)> {
        if p.no_physics
            || matches!(p.kind, Kind::Spike { .. })
            || matches!(
                p.kind,
                Kind::Trident {
                    dealt_damage: true,
                    ..
                }
            )
        {
            return None;
        }
        let margin = ((p.tick_count - 2) as f64 / 20.0).clamp(0.0, 0.3);
        let mut best: Option<(Target, f64)> = None;
        if !p.is_wind_charge() {
            for (k, x) in self.explosives.iter().enumerate() {
                if x.removed || !x.is_crystal() || p.pierced.contains(&x.id) {
                    continue;
                }
                let b = physics::inflate(x.bounding_box(), margin, margin, margin);
                let inside = (0..3).all(|a| from[a] >= b[a] && from[a] <= b[a + 3]);
                let hit = if inside {
                    Some(0.0)
                } else {
                    physics::segment_box(from, to, &b).map(|(f, _)| f)
                };
                if let Some(f) = hit
                    && best.is_none_or(|(_, bf)| f < bf)
                {
                    best = Some((Target::Crystal(k), f));
                }
            }
        }
        for (k, o) in self.players.iter().enumerate() {
            if o.game_mode == 3 || o.living.dead || p.pierced.contains(&o.carry.entity_id) {
                continue;
            }
            if Some(o.uuid()) == p.owner && !p.left_owner {
                continue;
            }
            // Ignore unrelated entities before choosing the nearest collision.
            if !self.can_affect(p.owner, p.origin, o.uuid(), true) {
                continue;
            }
            // Paper: a shooter cannot hit players it cannot see.
            if let Some(owner) = p.owner
                && o.hidden_from.contains(&owner)
            {
                continue;
            }
            let b = physics::inflate(player_box(o), margin, margin, margin);
            let inside = (0..3).all(|a| from[a] >= b[a] && from[a] <= b[a + 3]);
            let hit = if inside {
                Some(0.0)
            } else {
                physics::segment_box(from, to, &b).map(|(f, _)| f)
            };
            if let Some(f) = hit
                && best.is_none_or(|(_, bf)| f < bf)
            {
                best = Some((Target::Player(k), f));
            }
        }
        for (k, m) in self.mobs.iter().enumerate() {
            if m.removed || m.dead || p.pierced.contains(&m.id) || (p.owner_id == m.id && !p.left_owner) {
                continue;
            }
            let b = physics::inflate(m.bounding_box(), margin, margin, margin);
            let inside = (0..3).all(|a| from[a] >= b[a] && from[a] <= b[a + 3]);
            let hit = if inside {
                Some(0.0)
            } else {
                physics::segment_box(from, to, &b).map(|(f, _)| f)
            };
            if let Some(f) = hit
                && best.is_none_or(|(_, bf)| f < bf)
            {
                best = Some((Target::Mob(k), f));
            }
        }
        for (di, dr) in self.dragons.iter().enumerate() {
            if dr.removed || dr.phase == super::dragon::DragonPhase::Dying || p.owner_id == dr.id {
                continue;
            }
            for (part_idx, part) in dr.parts.iter().enumerate() {
                if p.pierced.contains(&part.id) {
                    continue;
                }
                let b = physics::inflate(part.bounding_box(), margin, margin, margin);
                let inside = (0..3).all(|a| from[a] >= b[a] && from[a] <= b[a + 3]);
                let hit = if inside {
                    Some(0.0)
                } else {
                    physics::segment_box(from, to, &b).map(|(f, _)| f)
                };
                if let Some(f) = hit
                    && best.is_none_or(|(_, bf)| f < bf)
                {
                    best = Some((
                        Target::DragonPart {
                            dragon_idx: di,
                            part_idx,
                        },
                        f,
                    ));
                }
            }
        }
        best
    }

    pub(super) fn tick_projectiles(&mut self) {
        for k in 0..self.projectiles.len() {
            if self.projectiles[k].removed {
                continue;
            }
            let p = &self.projectiles[k];
            if !self.valid_origin(p.owner, p.origin) {
                self.projectiles[k].removed = true;
                continue;
            }
            self.tick_projectile(k);
        }
    }

    fn tick_projectile(&mut self, k: usize) {
        let blocks = self.maps.blocks.clone();
        // `AbstractArrow.tick` clears fire on `isInWaterOrRain()` at the pre-move position;
        // `Entity.isInRain` tests both the feet block and the block at the bounding box top.
        let p = &self.projectiles[k];
        let arrow = matches!(p.kind, Kind::Arrow { .. } | Kind::Trident { .. });
        let in_rain = arrow
            && self.weather.raining
            && (self.can_see_sky(p.pos) || self.can_see_sky([p.pos[0], p.bounding_box()[4], p.pos[2]]));
        let p = &mut self.projectiles[k];
        p.tick_count += 1;
        let in_water = if arrow {
            p.was_touching_water
        } else {
            p.was_touching_water =
                physics::apply_fluid_current(&self.world, &blocks, p.bounding_box(), false, &mut p.vel);
            p.was_touching_water
        };
        if arrow && (in_water || in_rain) {
            p.on_fire = false;
        }
        if matches!(p.kind, Kind::Firework { .. }) {
            self.tick_firework(k);
            return;
        }
        let fireball = p.is_fireball();
        let dragon_fb = p.is_dragon_fireball();
        let wind = p.is_wind_charge();
        if wind && p.pos[1] > (self.world.dim.min_y() + self.world.dim.height() + 30) as f64 {
            self.wind_charge_burst(k);
            self.projectiles[k].removed = true;
            return;
        }
        if fireball || dragon_fb || wind {
            // Vanilla stops ticking (and saves) a projectile that reaches unloaded chunks. These
            // have no gravity, so without that one shot over the edge flew on forever.
            let reach = ((self.view_distance + 2) * 16) as f64;
            let near =
                |o: &Player| (o.pos[0] - p.pos[0]).abs() <= reach && (o.pos[2] - p.pos[2]).abs() <= reach;
            if !self.players.iter().any(near) {
                p.removed = true;
                return;
            }
        }
        if fireball || dragon_fb {
            // `AbstractHurtingProjectile.tick`: gone with its player owner (for LargeFireball);
            // accelerates first.
            if fireball {
                let owner_gone = p
                    .owner
                    .is_some_and(|u| !self.players.iter().any(|o| o.uuid() == u));
                if owner_gone {
                    p.removed = true;
                    return;
                }
            }
            if let Kind::Fireball { accel, .. } | Kind::DragonFireball { accel } = p.kind {
                let n = (p.vel[0] * p.vel[0] + p.vel[1] * p.vel[1] + p.vel[2] * p.vel[2]).sqrt();
                let unit = if n < 1.0E-5f32 as f64 {
                    [0.0; 3]
                } else {
                    [p.vel[0] / n, p.vel[1] / n, p.vel[2] / n]
                };
                let f = if in_water { 0.8f32 } else { 0.95f32 } as f64;
                p.vel = [
                    (p.vel[0] + unit[0] * accel) * f,
                    (p.vel[1] + unit[1] * accel) * f,
                    (p.vel[2] + unit[2] * accel) * f,
                ];
            }
        }
        if matches!(p.kind, Kind::Trident { .. }) {
            self.tick_trident_return(k);
            if self.projectiles[k].removed {
                return;
            }
        }
        if self.arrow_should_fall(k) {
            // `AbstractArrow.startFalling`: the block it stuck in is gone. Its motion was already
            // zeroed on impact, and flight resumes next tick with a fresh lifetime.
            let p = &mut self.projectiles[k];
            if let Kind::Arrow {
                in_ground,
                ground_ticks,
                ..
            }
            | Kind::Trident {
                in_ground,
                ground_ticks,
                ..
            } = &mut p.kind
            {
                *in_ground = false;
                *ground_ticks = 0;
            }
            p.data_dirty = true;
            return;
        }
        let p = &mut self.projectiles[k];
        if let Kind::Trident {
            in_ground: true,
            ground_ticks,
            dealt_damage,
            pickup,
            loyalty,
            ..
        } = &mut p.kind
            && !p.no_physics
        {
            *ground_ticks += 1;
            if *ground_ticks >= 5 {
                *dealt_damage = true;
            }
            if *ground_ticks >= ARROW_LIFETIME && (*loyalty == 0 || !*pickup) {
                p.removed = true;
            }
            return;
        }
        if let Kind::Arrow {
            in_ground: true,
            ground_ticks,
            ammo,
            spectral,
            ..
        } = &mut p.kind
        {
            *ground_ticks += 1;
            // Arrow.tick: after 600 grounded ticks the potion is lost, including on pickup.
            if !*spectral && *ground_ticks >= 600 && ammo.get(CompKind::PotionContents).is_some() {
                let creative_only = ammo.get(CompKind::IntangibleProjectile).is_some();
                *ammo = ItemStack::new(self.globals.items.get("arrow").unwrap(), 1);
                if creative_only {
                    ammo.set(Comp::IntangibleProjectile);
                }
                p.data_dirty = true;
                let event = EntityEvent {
                    entity_id: p.id,
                    event: 0,
                };
                for viewer in &self.players {
                    if p.seen_by.contains(&viewer.uuid()) {
                        viewer.send(&event);
                    }
                }
            }
            if *ground_ticks >= ARROW_LIFETIME {
                p.removed = true;
            }
            return;
        }
        if arrow {
            self.tick_arrow_flight(k, in_water);
            // AbstractArrow calls Projectile/Entity.tick after movement. A newly
            // embedded arrow still samples contact there, but cannot be pushed.
            let p = &mut self.projectiles[k];
            if !p.removed {
                let mut velocity = p.vel;
                p.was_touching_water = physics::apply_fluid_current(
                    &self.world,
                    &blocks,
                    p.bounding_box(),
                    false,
                    &mut velocity,
                );
                if !matches!(
                    p.kind,
                    Kind::Arrow { in_ground: true, .. } | Kind::Trident { in_ground: true, .. }
                ) {
                    p.vel = velocity;
                }
            }
            return;
        }
        if !fireball && !dragon_fb && !wind {
            // ThrowableProjectile: gravity (potions 0.05, experience bottles 0.07), inertia,
            // then the move.
            p.vel[1] -= match p.kind {
                Kind::Potion(_) => 0.05,
                Kind::XpBottle => 0.07,
                Kind::Spike { .. } => 0.04,
                _ => 0.03,
            };
            let f = match p.kind {
                Kind::Spike { .. } => 0.98,
                _ if in_water => 0.8,
                _ => 0.99,
            };
            p.vel = [p.vel[0] * f, p.vel[1] * f, p.vel[2] * f];
        }
        let from = p.pos;
        let mut to = [from[0] + p.vel[0], from[1] + p.vel[1], from[2] + p.vel[2]];
        let block_hit = physics::clip_blocks(&self.world, &blocks, from, to);
        if let Some((pt, _, _)) = block_hit {
            to = pt;
        }
        let entity_hit = self.projectile_target(&self.projectiles[k], from, to);
        let p = &mut self.projectiles[k];
        p.old_pos = from;
        let land = match entity_hit {
            Some((_, f)) => [
                from[0] + (to[0] - from[0]) * f,
                from[1] + (to[1] - from[1]) * f,
                from[2] + (to[2] - from[2]) * f,
            ],
            None => to,
        };
        p.pos = land;
        if fireball || dragon_fb || wind {
            let h = (p.vel[0] * p.vel[0] + p.vel[2] * p.vel[2]).sqrt();
            p.yaw = p.vel[0].atan2(p.vel[2]).to_degrees() as f32;
            p.pitch = p.vel[1].atan2(h).to_degrees() as f32;
        } else {
            p.lerp_rotation(p.vel);
        }
        // checkLeftOwner
        if !p.left_owner {
            let owner_box = p
                .owner
                .and_then(|u| self.players.iter().find(|o| o.uuid() == u))
                .map(player_box);
            let mut b = bbox(p.pos, &p.kind);
            for a in 0..3 {
                if p.vel[a] < 0.0 {
                    b[a] += p.vel[a];
                } else {
                    b[a + 3] += p.vel[a];
                }
            }
            let b = physics::inflate(b, 1.0, 1.0, 1.0);
            p.left_owner = owner_box.is_none_or(|ob| !physics::intersects(&ob, &b));
        }
        if p.pos[1] < self.world.dim.min_y() as f64 - 64.0 {
            p.removed = true;
            return;
        }
        match entity_hit {
            Some((Target::Player(t), _)) => self.projectile_hit_player(k, t),
            Some((Target::Crystal(c), _)) => self.projectile_hit_crystal(k, c),
            Some((Target::Mob(m), _)) => self.projectile_hit_mob(k, m),
            Some((Target::DragonPart { dragon_idx, part_idx }, _)) => {
                self.projectile_hit_dragon_part(k, dragon_idx, part_idx)
            }
            None => {
                if let Some((pt, block, face)) = block_hit {
                    self.projectile_hit_block(k, pt, block, face);
                }
            }
        }
    }

    /// `AbstractArrow.shouldFall`: stuck, and no block within 0.06 of the tip.
    fn arrow_should_fall(&self, k: usize) -> bool {
        let p = &self.projectiles[k];
        !p.no_physics
            && matches!(
                p.kind,
                Kind::Arrow { in_ground: true, .. } | Kind::Trident { in_ground: true, .. }
            )
            && !physics::colliding(
                &self.world,
                &self.maps.blocks,
                physics::inflate(physics::entity_box(p.pos, 0.0, 0.0), 0.06, 0.06, 0.06),
            )
    }

    /// `ThrownTrident.tick`: Loyalty starts returning after a hit or after four ground ticks.
    fn tick_trident_return(&mut self, k: usize) {
        let (loyalty, dealt, pickup) = match self.projectiles[k].kind {
            Kind::Trident {
                loyalty,
                dealt_damage,
                pickup,
                ..
            } => (loyalty, dealt_damage, pickup),
            _ => return,
        };
        if loyalty == 0 || (!dealt && !self.projectiles[k].no_physics) {
            return;
        }
        let owner = self.projectiles[k].owner;
        let valid = owner.and_then(|uuid| self.index(uuid)).is_some_and(|index| {
            let player = &self.players[index];
            !player.living.dead && player.game_mode != 3
        });
        if !valid {
            if pickup {
                let (pos, stack) = match &self.projectiles[k].kind {
                    Kind::Trident { weapon, .. } => (self.projectiles[k].pos, weapon.clone()),
                    _ => unreachable!(),
                };
                let velocity = [
                    (self.rng.next_f64() - self.rng.next_f64()) * 0.1,
                    0.1,
                    (self.rng.next_f64() - self.rng.next_f64()) * 0.1,
                ];
                self.spawn_item(pos, velocity, stack, 10);
            }
            self.projectiles[k].removed = true;
            return;
        }
        let Some(owner) = owner.and_then(|uuid| self.index(uuid)) else {
            return;
        };
        let owner_player = &self.players[owner];
        let eye = [
            owner_player.pos[0],
            owner_player.pos[1] + owner_player.eye_height(),
            owner_player.pos[2],
        ];
        let projectile = &mut self.projectiles[k];
        if !projectile.no_physics {
            projectile.no_physics = true;
            projectile.data_dirty = true;
        }
        let delta = [
            eye[0] - projectile.pos[0],
            eye[1] - projectile.pos[1],
            eye[2] - projectile.pos[2],
        ];
        projectile.pos[1] += delta[1] * 0.015 * loyalty as f64;
        let length = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
        let direction = if length < 1.0E-5f32 as f64 {
            [0.0; 3]
        } else {
            [delta[0] / length, delta[1] / length, delta[2] / length]
        };
        let acceleration = 0.05 * loyalty as f64;
        projectile.vel =
            std::array::from_fn(|axis| projectile.vel[axis] * 0.95 + direction[axis] * acceleration);
        let first_return = projectile.return_ticks == 0;
        let pos = projectile.pos;
        projectile.return_ticks += 1;
        projectile.tracker.needs_sync = true;
        if first_return {
            self.play_sound(pos, "minecraft:item.trident.return", 6, 10.0, 1.0);
        }
    }

    /// Arrow movement keeps searching the remaining segment after a piercing hit. Entity
    /// ids are excluded across ticks, so overlapping hitboxes cannot consume the limit.
    fn tick_arrow_flight(&mut self, k: usize, in_water: bool) {
        let from = self.projectiles[k].pos;
        let velocity = self.projectiles[k].vel;
        let end = std::array::from_fn(|axis| from[axis] + velocity[axis]);
        // AbstractArrow snapshots its segment before water inertia, but damage and
        // deflection use the already damped deltaMovement during the hit callbacks.
        if in_water {
            let inertia = if matches!(self.projectiles[k].kind, Kind::Trident { .. }) {
                0.99f32
            } else {
                0.6f32
            };
            self.projectiles[k].vel = velocity.map(|value| value * inertia as f64);
        }
        let block_hit = if self.projectiles[k].no_physics {
            None
        } else {
            physics::clip_blocks(&self.world, &self.maps.blocks, from, end)
        };
        let end = block_hit.map_or(end, |(point, _, _)| point);
        {
            let p = &mut self.projectiles[k];
            p.old_pos = from;
            // `AbstractArrow.tick` turns before it moves, so an arrow that sticks keeps the
            // angle of its last stretch.
            p.lerp_rotation(velocity);
            if !p.left_owner {
                let owner_box = p
                    .owner
                    .and_then(|owner| self.players.iter().find(|player| player.uuid() == owner))
                    .map(player_box);
                let mut area = p.bounding_box();
                for axis in 0..3 {
                    if velocity[axis] < 0.0 {
                        area[axis] += velocity[axis];
                    } else {
                        area[axis + 3] += velocity[axis];
                    }
                }
                p.left_owner = owner_box
                    .is_none_or(|owner| !physics::intersects(&owner, &physics::inflate(area, 1.0, 1.0, 1.0)));
            }
        }
        loop {
            let p = &self.projectiles[k];
            if p.removed {
                return;
            }
            let start = p.pos;
            let hit = self.projectile_target(p, start, end);
            let Some((target, fraction)) = hit else {
                self.projectiles[k].pos = end;
                if let Some((point, block, face)) = block_hit {
                    self.projectile_hit_block(k, point, block, face);
                }
                break;
            };
            self.projectiles[k].pos =
                std::array::from_fn(|axis| start[axis] + (end[axis] - start[axis]) * fraction);
            let before = self.projectiles[k].vel;
            match target {
                Target::Player(t) => self.projectile_hit_player(k, t),
                Target::Crystal(c) => self.projectile_hit_crystal(k, c),
                Target::Mob(m) => self.projectile_hit_mob(k, m),
                Target::DragonPart { dragon_idx, part_idx } => {
                    self.projectile_hit_dragon_part(k, dragon_idx, part_idx)
                }
            }
            let p = &mut self.projectiles[k];
            p.tracker.needs_sync = true;
            if p.removed || p.pierce == 0 || p.vel != before {
                break;
            }
        }
        let p = &mut self.projectiles[k];
        if !p.removed
            && !matches!(
                p.kind,
                Kind::Arrow { in_ground: true, .. } | Kind::Trident { in_ground: true, .. }
            )
        {
            if !in_water {
                p.vel = p.vel.map(|value| value * 0.99f32 as f64);
            }
            if !p.no_physics {
                p.vel[1] -= 0.05;
            }
        }
        if p.pos[1] < self.world.dim.min_y() as f64 - 64.0 {
            p.removed = true;
        }
    }

    fn arrow_accept_hit(&mut self, k: usize, entity: i32) -> bool {
        let p = &mut self.projectiles[k];
        if p.pierce > 0 {
            if p.pierced.len() > p.pierce as usize {
                p.removed = true;
                return false;
            }
            p.pierced.insert(entity);
        }
        true
    }

    /// A projectile hits an end crystal: everything but a splash potion makes it explode.
    fn projectile_hit_crystal(&mut self, k: usize, c: usize) {
        let kind = self.projectiles[k].kind.clone();
        if matches!(kind, Kind::Arrow { .. }) && !self.arrow_accept_hit(k, self.explosives[c].id) {
            return;
        }
        let owner = self.projectiles[k].owner;
        if !matches!(kind, Kind::Potion(_)) {
            self.hurt_crystal(c, owner, false);
        }
        match kind {
            Kind::Arrow { .. } => self.projectiles[k].removed = self.projectiles[k].pierce == 0,
            Kind::Trident { .. } => {
                let pos = self.explosives[c].pos;
                self.channeling_entity(k, pos);
                if let Kind::Trident { dealt_damage, .. } = &mut self.projectiles[k].kind {
                    *dealt_damage = true;
                }
                let projectile = &mut self.projectiles[k];
                let velocity = projectile.vel;
                projectile.vel = trident_rebound(velocity);
                projectile.yaw += 180.0;
                projectile.tracker.needs_sync = true;
                let pos = projectile.pos;
                self.play_sound(pos, "minecraft:item.trident.hit", 6, 1.0, 1.0);
            }
            Kind::Fireball { .. } => self.fireball_explode(k),
            Kind::DragonFireball { .. } => self.dragon_fireball_splash(k),
            Kind::WindCharge => {}
            other => self.throwable_impact(k, other, None),
        }
    }

    fn fireball_explode(&mut self, k: usize) {
        let p = &mut self.projectiles[k];
        if p.removed {
            return;
        }
        p.removed = true;
        let Kind::Fireball { power, .. } = p.kind else {
            return;
        };
        let (id, pos, owner) = (p.id, p.pos, p.owner);
        let mut ev = hk::ExplosionPrime {
            entity: id,
            cause: hk::ExplosionCause::Fireball,
            radius: power as f32,
            fire: self.profile.rules.mob_griefing,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            return;
        }
        let rules = &self.profile.rules;
        let interaction = if !rules.mob_griefing {
            super::explosion::Interaction::Keep
        } else if rules.mob_explosion_drop_decay {
            super::explosion::Interaction::DestroyWithDecay
        } else {
            super::explosion::Interaction::Destroy
        };
        self.explode(super::explosion::Explosion {
            center: pos,
            radius: ev.radius,
            fire: ev.fire,
            interaction,
            cause: hk::ExplosionCause::Fireball,
            source: Some((id, "minecraft:fireball")),
            owner,
            causing: None,
            damage_type: None,
            water_at: None,
            ..super::explosion::Explosion::new([0.0; 3], 0.0)
        });
    }

    /// `DragonFireball.onHit`: spawns a `minecraft:dragon_breath` `AreaEffectCloud` and
    /// emits `LevelEvent.PARTICLES_DRAGON_FIREBALL_SPLASH` (2006).
    ///
    /// The cloud snaps onto the first living entity within 4 blocks (`distanceToSqr < 16`).
    /// Out-of-End dragons spare their own team (`spawn_dragon_breath_cloud`), so a team mate
    /// is skipped here as well: snapping onto one would move the breath off the players it
    /// was aimed at while that team mate takes no damage anyway. Vanilla's candidate list is
    /// `LivingEntity`; mobs stay out because v7 effect clouds only affect players, so
    /// snapping onto a mob would only move the cloud away from every victim.
    fn dragon_fireball_splash(&mut self, k: usize) {
        let p = &mut self.projectiles[k];
        if p.removed {
            return;
        }
        p.removed = true;
        let mut cloud_pos = p.pos;
        let owner_id = p.owner_id;
        let area = physics::inflate(p.bounding_box(), 4.0, 2.0, 4.0);
        let dragon_team = self
            .dragons
            .iter()
            .find(|d| d.id == owner_id || d.parts.iter().any(|part| part.id == owner_id))
            .and_then(|d| d.team.clone());
        for pl in &self.players {
            if pl.game_mode == 3 || pl.living.dead {
                continue;
            }
            if dragon_team.as_ref().is_some_and(|t| pl.team.as_ref() == Some(t)) {
                continue;
            }
            if physics::intersects(&area, &player_box(pl)) {
                let d2: f64 = (0..3).map(|a| (pl.pos[a] - cloud_pos[a]).powi(2)).sum();
                if d2 < 16.0 {
                    cloud_pos = pl.pos;
                    break;
                }
            }
        }
        let at = mc_types::BlockPos::new(
            cloud_pos[0].floor() as i32,
            cloud_pos[1].floor() as i32,
            cloud_pos[2].floor() as i32,
        );
        let ev = LevelEvent {
            event: 2006, // PARTICLES_DRAGON_FIREBALL_SPLASH
            pos: at,
            data: 1,
            global: false,
        };
        for o in &self.players {
            let d2: f64 = (0..3).map(|a| (o.pos[a] - cloud_pos[a]).powi(2)).sum();
            if d2 < 64.0 * 64.0 {
                o.send(&ev);
            }
        }
        self.spawn_dragon_breath_cloud(
            cloud_pos,
            (owner_id != 0).then_some(owner_id),
            600,
            3.0,
            (7.0 - 3.0) / 600.0,
            1,
        );
    }

    /// Launches a `DragonFireball` from `shooter_id` at `pos` along `dir`.
    pub fn launch_dragon_fireball(&mut self, shooter_id: i32, pos: [f64; 3], dir: [f64; 3]) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2])
            .sqrt()
            .max(1.0E-9);
        let vel = [dir[0] / len * 0.1, dir[1] / len * 0.1, dir[2] / len * 0.1];
        let h = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        let yaw = vel[0].atan2(vel[2]).to_degrees() as f32;
        let pitch = vel[1].atan2(h).to_degrees() as f32;
        self.projectiles.push(Projectile {
            id,
            uuid,
            kind: Kind::DragonFireball { accel: 0.1 },
            pos,
            old_pos: pos,
            vel,
            owner: None,
            origin: None,
            owner_id: shooter_id,
            left_owner: true,
            tick_count: 0,
            removed: false,
            on_fire: false,
            was_touching_water: false,
            pierce: 0,
            pierced: HashSet::new(),
            data_dirty: false,
            hit_sound: "minecraft:entity.arrow.hit",
            tracker: EntityTracker::new(10, pos, yaw, pitch, 0.0, false).tracking_delta(vel),
            seen_by: HashSet::new(),
            no_physics: false,
            return_ticks: 0,
            yaw,
            pitch,
        });
        self.track_projectile(self.projectiles.len() - 1);
        id
    }

    /// `CraftLivingEntity.launchProjectile(LargeFireball)`: from the eyes along the look,
    /// accelerating 0.1 per tick. Returns the entity id.
    pub fn launch_fireball(&mut self, shooter: Uuid, power: i32) -> Option<i32> {
        let i = self.index(shooter)?;
        let p = &self.players[i];
        let eye = [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]];
        let (yaw, pitch) = (p.yaw, p.pitch);
        let dir = look(yaw, pitch);
        let k = self.launch(i, Kind::Fireball { power, accel: 0.1 }, 0.0, 0.0, 0.0);
        let pr = &mut self.projectiles[k];
        pr.pos = eye;
        pr.old_pos = eye;
        pr.vel = [dir[0] * 0.1, dir[1] * 0.1, dir[2] * 0.1];
        pr.yaw = yaw;
        pr.pitch = pitch;
        pr.tracker = EntityTracker::new(10, eye, yaw, pitch, 0.0, false).tracking_delta(pr.vel);
        let id = pr.id;
        self.add_projectile(k).then_some(id)
    }

    /// Spawns a `LargeFireball` at an explicit position and direction vector (game code / tests).
    pub fn spawn_fireball(&mut self, owner: Uuid, pos: [f64; 3], dir: [f64; 3], power: f32) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        let owner_id = self.index(owner).map_or(0, |i| self.players[i].carry.entity_id);
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2])
            .sqrt()
            .max(1.0E-9);
        let vel = [dir[0] / len * 0.1, dir[1] / len * 0.1, dir[2] / len * 0.1];
        let h = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        let yaw = vel[0].atan2(vel[2]).to_degrees() as f32;
        let pitch = vel[1].atan2(h).to_degrees() as f32;
        self.projectiles.push(Projectile {
            id,
            uuid,
            kind: Kind::Fireball {
                power: power.round().max(1.0) as i32,
                accel: 0.1,
            },
            pos,
            old_pos: pos,
            vel,
            owner: Some(owner),
            origin: self.combat_scope(owner),
            owner_id,
            left_owner: true,
            tick_count: 0,
            removed: false,
            on_fire: false,
            was_touching_water: false,
            pierce: 0,
            pierced: HashSet::new(),
            data_dirty: false,
            hit_sound: "minecraft:entity.arrow.hit",
            tracker: EntityTracker::new(10, pos, yaw, pitch, 0.0, false).tracking_delta(vel),
            seen_by: HashSet::new(),
            no_physics: false,
            return_ticks: 0,
            yaw,
            pitch,
        });
        let k = self.projectiles.len() - 1;
        if self.add_projectile(k) { id } else { -1 }
    }

    /// `Player.deflectProjectile` (`AIM_DEFLECT`): the fireball flies where the player
    /// looks, now owned by them.
    pub(super) fn deflect_fireball(&mut self, i: usize, k: usize) {
        let p = &self.players[i];
        let (dir, owner, owner_id, pos) = (look(p.yaw, p.pitch), p.uuid(), p.carry.entity_id, p.pos);
        let origin = self.combat_scope(owner);
        let pr = &mut self.projectiles[k];
        pr.vel = dir;
        pr.owner = Some(owner);
        pr.origin = origin;
        pr.owner_id = owner_id;
        pr.left_owner = false;
        if let Kind::Fireball { accel, .. } = &mut pr.kind {
            *accel = 0.1;
        }
        pr.tracker.needs_sync = true;
        self.play_sound(pos, "minecraft:entity.player.attack.nodamage", 7, 1.0, 1.0);
    }

    fn projectile_hit_block(&mut self, k: usize, pt: [f64; 3], block: mc_types::BlockPos, face: u8) {
        let kind = self.projectiles[k].kind.clone();
        match kind {
            Kind::Arrow { .. } => {
                let p = &mut self.projectiles[k];
                // 1.21.11 onHitBlock backs off 0.05 per nonzero axis, then stops.
                let d = p.vel.map(|value| if value == 0.0 { 0.0 } else { value.signum() });
                p.pos = [pt[0] - d[0] * 0.05, pt[1] - d[1] * 0.05, pt[2] - d[2] * 0.05];
                p.vel = [0.0; 3];
                if let Kind::Arrow { in_ground, crit, .. } = &mut p.kind {
                    *in_ground = true;
                    *crit = false;
                }
                p.pierce = 0;
                p.pierced.clear();
                p.data_dirty = true;
                p.tracker.needs_sync = true;
                let pos = p.pos;
                let sound = p.hit_sound;
                p.hit_sound = "minecraft:entity.arrow.hit";
                let pitch = 1.2 / (self.rng.next_f32() * 0.2 + 0.9);
                self.play_sound(pos, sound, 6, 1.0, pitch);
            }
            Kind::Trident { .. } => {
                let p = &mut self.projectiles[k];
                let direction = p.vel.map(|value| if value == 0.0 { 0.0 } else { value.signum() });
                p.pos = [
                    pt[0] - direction[0] * 0.05,
                    pt[1] - direction[1] * 0.05,
                    pt[2] - direction[2] * 0.05,
                ];
                p.vel = [0.0; 3];
                if let Kind::Trident { in_ground, .. } = &mut p.kind {
                    *in_ground = true;
                }
                p.data_dirty = true;
                p.tracker.needs_sync = true;
                let pos = p.pos;
                let pitch = 1.2 / (self.rng.next_f32() * 0.2 + 0.9);
                self.play_sound(pos, "minecraft:item.trident.hit_ground", 6, 1.0, pitch);
                self.channeling_block(k, block);
            }
            Kind::Fireball { .. } => self.fireball_explode(k),
            Kind::DragonFireball { .. } => self.dragon_fireball_splash(k),
            Kind::WindCharge => {
                // `AbstractWindCharge.onHitBlock`: offset 0.25 along the hit face normal.
                const NORM: [[f64; 3]; 6] = [
                    [0.0, -0.25, 0.0],
                    [0.0, 0.25, 0.0],
                    [0.0, 0.0, -0.25],
                    [0.0, 0.0, 0.25],
                    [-0.25, 0.0, 0.0],
                    [0.25, 0.0, 0.0],
                ];
                let off = NORM[face.min(5) as usize];
                let center = [pt[0] + off[0], pt[1] + off[1], pt[2] + off[2]];
                self.wind_charge_burst_at(k, center);
                self.projectiles[k].removed = true;
            }
            Kind::Spike { .. } => self.spike_land(k),
            other => self.throwable_impact(k, other, None),
        }
    }

    pub(super) fn projectile_source(&self, k: usize, ty: &str) -> DamageSource {
        let p = &self.projectiles[k];
        let ty = self.globals.combat.damage.index(ty).unwrap_or(0);
        let direct = (p.id, p.kind.entity_type().to_owned());
        let causing = p
            .owner
            .and_then(|u| self.index(u))
            .map(|o| (self.players[o].carry.entity_id, "minecraft:player".to_owned()));
        DamageSource {
            ty,
            causing: causing.or(Some(direct.clone())),
            direct: Some(direct),
            position: Some(p.pos),
        }
    }

    fn projectile_hit_player(&mut self, k: usize, t: usize) {
        let kind = self.projectiles[k].kind.clone();
        match kind {
            Kind::Arrow {
                base_damage,
                crit,
                weapon,
                ..
            } => {
                if !self.arrow_accept_hit(k, self.players[t].carry.entity_id) {
                    return;
                }
                let g = self.globals.clone();
                let src = self.projectile_source(k, "minecraft:arrow");
                let speed = {
                    let v = self.projectiles[k].vel;
                    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
                };
                let mut rnd = || self.rng.next_f32();
                let d = g.combat.modify_with_direct(
                    Ench::Damage,
                    enchantments(&weapon),
                    base_damage as f32,
                    "minecraft:player",
                    Some("minecraft:player"),
                    Some("minecraft:arrow"),
                    Some((src.ty, false)),
                    None,
                    &mut rnd,
                ) as f64;
                let mut dmg = (speed * d).clamp(0.0, 2.147483647E9).ceil() as i64;
                if crit {
                    let bound = (dmg / 2 + 2).max(1) as f32;
                    dmg += (self.rng.next_f32() * bound) as i64;
                }
                let victim = self.players[t].uuid();
                let previous_fire = self.players[t].living.fire_ticks;
                if self.projectiles[k].on_fire && self.effect_amp(t, "minecraft:fire_resistance").is_none() {
                    self.ignite(t, 100);
                }
                let landed = self.hurt(t, src.clone(), dmg as f32);
                if !landed && let Some(t) = self.index(victim) {
                    self.players[t].living.fire_ticks = previous_fire;
                }
                if landed {
                    self.post_attack_player(victim, &src, Some(&weapon));
                }
                let p = &mut self.projectiles[k];
                if landed {
                    // Punch: knockback along the arrow's horizontal flight.
                    let mut rnd = || 0.5f32;
                    let punch = g.combat.modify_with_direct(
                        Ench::Knockback,
                        enchantments(&weapon),
                        0.0,
                        "minecraft:player",
                        None,
                        Some("minecraft:arrow"),
                        Some((src.ty, false)),
                        None,
                        &mut rnd,
                    ) as f64;
                    let v = p.vel;
                    p.removed = p.pierce == 0;
                    let owner = p.owner;
                    if let Some(t) = self.index(victim) {
                        if punch > 0.0 {
                            let res = (1.0
                                - self.players[t].living.attrs.value(g.attrs.knockback_resistance))
                            .max(0.0);
                            // `AbstractArrow.doKnockback`: `normalize()` returns zero below
                            // 1.0E-4 (squared 1.0E-8), so no push and no +0.1 Y happens then.
                            let h2 = v[0] * v[0] + v[2] * v[2];
                            if res > 0.0 && h2 >= 1.0E-8 {
                                let h = h2.sqrt();
                                let s = punch * 0.6 * res;
                                let l = &mut self.players[t].living;
                                l.velocity = [
                                    l.velocity[0] + v[0] / h * s,
                                    l.velocity[1] + 0.1,
                                    l.velocity[2] + v[2] / h * s,
                                ];
                                l.hurt_marked = true;
                            }
                        }
                        self.arrow_effects(k, t);
                        let pos = self.players[t].pos;
                        let pitch = 1.2 / (self.rng.next_f32() * 0.2 + 0.9);
                        self.play_sound(pos, self.projectiles[k].hit_sound, 6, 1.0, pitch);
                        if let Some(o) = owner.and_then(|u| self.index(u))
                            && owner != Some(victim)
                        {
                            self.players[o].send(&GameEvent { event: 6, param: 0.0 });
                        }
                    }
                } else {
                    // Deflected (`ProjectileDeflection.REVERSE` then x0.2).
                    p.vel = [p.vel[0] * -0.1, p.vel[1] * -0.1, p.vel[2] * -0.1];
                    p.yaw += 180.0;
                    if p.vel.iter().map(|x| x * x).sum::<f64>() < 1.0E-7 {
                        p.removed = true;
                    }
                    p.tracker.needs_sync = true;
                }
            }
            Kind::Trident { weapon, .. } => {
                let g = self.globals.clone();
                let src = self.projectile_source(k, "minecraft:trident");
                let mut rnd = || self.rng.next_f32();
                let damage = g.combat.modify(
                    Ench::Damage,
                    enchantments(&weapon),
                    8.0,
                    "minecraft:player",
                    Some("minecraft:player"),
                    Some((src.ty, false)),
                    None,
                    &mut rnd,
                );
                if let Kind::Trident { dealt_damage, .. } = &mut self.projectiles[k].kind {
                    *dealt_damage = true;
                }
                let target_uuid = self.players[t].uuid();
                let landed = self.hurt(t, src.clone(), damage);
                if landed {
                    self.post_attack_player(target_uuid, &src, Some(&weapon));
                }
                if landed && let Some(t) = self.index(target_uuid) {
                    let pos = self.players[t].pos;
                    self.channeling_entity(k, pos);
                }
                let projectile = &mut self.projectiles[k];
                let velocity = projectile.vel;
                projectile.vel = trident_rebound(velocity);
                projectile.yaw += 180.0;
                projectile.tracker.needs_sync = true;
                let pos = projectile.pos;
                self.play_sound(pos, "minecraft:item.trident.hit", 6, 1.0, 1.0);
            }
            Kind::Fireball { .. } => {
                // `LargeFireball.onHitEntity`: 6 fireball damage, then the explosion.
                let src = self.projectile_source(k, "minecraft:fireball");
                let victim = self.players[t].uuid();
                if self.hurt(t, src.clone(), 6.0) {
                    self.post_attack_player(victim, &src, None);
                }
                self.fireball_explode(k);
            }
            Kind::DragonFireball { .. } => self.dragon_fireball_splash(k),
            Kind::WindCharge => {
                // `AbstractWindCharge.onHitEntity`: 1.0 wind_charge damage, then burst at pos.
                let src = self.projectile_source(k, "minecraft:wind_charge");
                let victim = self.players[t].uuid();
                if self.hurt(t, src.clone(), 1.0) {
                    self.post_attack_player(victim, &src, None);
                }
                let pos = self.projectiles[k].pos;
                self.wind_charge_burst_at(k, pos);
                self.projectiles[k].removed = true;
            }
            other => {
                // Snowballs, eggs and pearls hurt players for 0 (Paper: the damage event fires,
                // nothing else happens unless game code raises it). Potions and experience
                // bottles only act in `onHit`: touching a player is not an attack.
                if matches!(other, Kind::Snowball | Kind::Egg | Kind::Pearl) {
                    let src = self.projectile_source(k, "minecraft:thrown");
                    self.hurt(t, src, 0.0);
                }
                if matches!(other, Kind::IceBall) {
                    self.ice_ball_hit_player(k, t);
                }
                self.throwable_impact(k, other, Some(t));
            }
        }
    }

    fn arrow_impact_stats(
        &mut self,
        k: usize,
        base_damage: f64,
        crit: bool,
        weapon: &ItemStack,
        target_type: &str,
    ) -> (DamageSource, f32, f64) {
        let g = self.globals.clone();
        let src = self.projectile_source(k, "minecraft:arrow");
        let speed = {
            let v = self.projectiles[k].vel;
            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
        };
        let mut rnd = || self.rng.next_f32();
        let d = g.combat.modify_with_direct(
            Ench::Damage,
            enchantments(weapon),
            base_damage as f32,
            target_type,
            Some("minecraft:player"),
            Some("minecraft:arrow"),
            Some((src.ty, false)),
            None,
            &mut rnd,
        ) as f64;
        let mut dmg = (speed * d).clamp(0.0, 2.147483647E9).ceil() as i64;
        if crit {
            let bound = (dmg / 2 + 2).max(1) as f32;
            dmg += (self.rng.next_f32() * bound) as i64;
        }
        let mut rnd_p = || 0.5f32;
        let punch = g.combat.modify_with_direct(
            Ench::Knockback,
            enchantments(weapon),
            0.0,
            target_type,
            None,
            Some("minecraft:arrow"),
            Some((src.ty, false)),
            None,
            &mut rnd_p,
        ) as f64;
        (src, dmg as f32, punch)
    }

    fn projectile_hit_mob(&mut self, k: usize, m: usize) {
        if m >= self.mobs.len() || self.mobs[m].removed || self.mobs[m].dead {
            return;
        }
        let mob_id = self.mobs[m].id;
        let target_type = self.mobs[m].kind.entity_type();
        let kind = self.projectiles[k].kind.clone();
        match kind {
            Kind::Arrow {
                base_damage,
                crit,
                weapon,
                ..
            } => {
                if !self.arrow_accept_hit(k, mob_id) {
                    return;
                }
                let (src, dmg, punch) = self.arrow_impact_stats(k, base_damage, crit, &weapon, target_type);
                let owner = self.projectiles[k].owner;
                let v = self.projectiles[k].vel;
                // The default `LivingEntity.knockback(0.4)` is applied by `hurt_mob` from the
                // source; Punch adds `AbstractArrow.doKnockback`'s `punch * 0.6` push on top.
                let push = (punch > 0.0).then_some((punch * 0.6, [-v[0], 0.0, -v[2]]));
                let on_fire = self.projectiles[k].on_fire;
                let previous_fire = self.mobs[m].fire_ticks;
                if on_fire {
                    self.mobs[m].fire_ticks = self.mobs[m].fire_ticks.max(100);
                }
                let landed = self.hurt_mob(m, src, dmg, push, owner, Some(weapon));
                if m < self.mobs.len() {
                    if !landed {
                        self.mobs[m].fire_ticks = previous_fire;
                    } else if on_fire && previous_fire <= 0 {
                        self.mobs[m].fire_dirty = true;
                    }
                }
                let p = &mut self.projectiles[k];
                if landed {
                    p.removed = p.pierce == 0;
                    let pos = self.mobs[m].pos;
                    let pitch = 1.2 / (self.rng.next_f32() * 0.2 + 0.9);
                    self.play_sound(pos, self.projectiles[k].hit_sound, 6, 1.0, pitch);
                    if let Some(o) = owner.and_then(|u| self.index(u)) {
                        self.players[o].send(&GameEvent { event: 6, param: 0.0 });
                    }
                } else {
                    p.vel = [p.vel[0] * -0.1, p.vel[1] * -0.1, p.vel[2] * -0.1];
                    p.yaw += 180.0;
                    p.tracker.needs_sync = true;
                }
            }
            Kind::Trident { weapon, .. } => {
                let g = self.globals.clone();
                let src = self.projectile_source(k, "minecraft:trident");
                let mut rnd = || self.rng.next_f32();
                let damage = g.combat.modify(
                    Ench::Damage,
                    enchantments(&weapon),
                    8.0,
                    target_type,
                    Some("minecraft:player"),
                    Some((src.ty, false)),
                    None,
                    &mut rnd,
                );
                if let Kind::Trident { dealt_damage, .. } = &mut self.projectiles[k].kind {
                    *dealt_damage = true;
                }
                let owner = self.projectiles[k].owner;
                if self.hurt_mob(m, src, damage, None, owner, Some(weapon)) {
                    let pos = self.mobs[m].pos;
                    self.channeling_entity(k, pos);
                }
                let projectile = &mut self.projectiles[k];
                let velocity = projectile.vel;
                projectile.vel = trident_rebound(velocity);
                projectile.yaw += 180.0;
                projectile.tracker.needs_sync = true;
                let pos = projectile.pos;
                self.play_sound(pos, "minecraft:item.trident.hit", 6, 1.0, 1.0);
            }
            Kind::Fireball { .. } => {
                let src = self.projectile_source(k, "minecraft:fireball");
                let owner = self.projectiles[k].owner;
                self.hurt_mob(m, src, 6.0, None, owner, None);
                self.fireball_explode(k);
            }
            Kind::DragonFireball { .. } => self.dragon_fireball_splash(k),
            Kind::WindCharge => {
                let src = self.projectile_source(k, "minecraft:wind_charge");
                let owner = self.projectiles[k].owner;
                self.hurt_mob(m, src, 1.0, None, owner, None);
                let pos = self.projectiles[k].pos;
                self.wind_charge_burst_at(k, pos);
                self.projectiles[k].removed = true;
            }
            other => {
                let src = self.projectile_source(k, "minecraft:thrown");
                let owner = self.projectiles[k].owner;
                // `Snowball.onHitEntity` deals 3 damage to a Blaze and 0 to anything else;
                // `ThrownEgg` and `ThrownEnderpearl` hurt for 0, and `LivingEntity.hurtServer`
                // still lands a full hit (default knockback) for zero damage. Potions and XP
                // bottles only splash in `onHit`, so touching a mob never hurts it.
                let damage = match other {
                    Kind::Snowball if target_type == "minecraft:blaze" => Some(3.0),
                    Kind::IceBall => Some(self.ice_ball_damage(k)),
                    Kind::Snowball | Kind::Egg | Kind::Pearl => Some(0.0),
                    _ => None,
                };
                if let Some(damage) = damage {
                    self.hurt_mob(m, src, damage, None, owner, None);
                }
                self.throwable_impact(k, other, None);
            }
        }
    }

    fn projectile_hit_dragon_part(&mut self, k: usize, d: usize, part_idx: usize) {
        if d >= self.dragons.len() || self.dragons[d].removed {
            return;
        }
        let did = self.dragons[d].id;
        let kind = self.projectiles[k].kind.clone();
        match kind {
            Kind::Arrow {
                base_damage,
                crit,
                weapon,
                ..
            } => {
                if !self.arrow_accept_hit(k, did) {
                    return;
                }
                let (src, dmg, _) =
                    self.arrow_impact_stats(k, base_damage, crit, &weapon, "minecraft:ender_dragon");
                let landed = self.hurt_dragon_part(d, part_idx, src, dmg);
                let p = &mut self.projectiles[k];
                if landed {
                    p.removed = p.pierce == 0;
                    let pos = self.dragons[d].parts[part_idx].pos;
                    let pitch = 1.2 / (self.rng.next_f32() * 0.2 + 0.9);
                    self.play_sound(pos, self.projectiles[k].hit_sound, 6, 1.0, pitch);
                } else {
                    p.vel = [p.vel[0] * -0.1, p.vel[1] * -0.1, p.vel[2] * -0.1];
                    p.yaw += 180.0;
                    p.tracker.needs_sync = true;
                }
            }
            Kind::Trident { weapon, .. } => {
                let g = self.globals.clone();
                let src = self.projectile_source(k, "minecraft:trident");
                let mut rnd = || self.rng.next_f32();
                let damage = g.combat.modify(
                    Ench::Damage,
                    enchantments(&weapon),
                    8.0,
                    "minecraft:ender_dragon",
                    Some("minecraft:player"),
                    Some((src.ty, false)),
                    None,
                    &mut rnd,
                );
                if let Kind::Trident { dealt_damage, .. } = &mut self.projectiles[k].kind {
                    *dealt_damage = true;
                }
                self.hurt_dragon_part(d, part_idx, src, damage);
                let projectile = &mut self.projectiles[k];
                let velocity = projectile.vel;
                projectile.vel = trident_rebound(velocity);
                projectile.yaw += 180.0;
                projectile.tracker.needs_sync = true;
                let pos = projectile.pos;
                self.play_sound(pos, "minecraft:item.trident.hit", 6, 1.0, 1.0);
            }
            Kind::Fireball { .. } => {
                let src = self.projectile_source(k, "minecraft:fireball");
                self.hurt_dragon_part(d, part_idx, src, 6.0);
                self.fireball_explode(k);
            }
            Kind::DragonFireball { .. } => self.dragon_fireball_splash(k),
            Kind::WindCharge => {
                let src = self.projectile_source(k, "minecraft:wind_charge");
                self.hurt_dragon_part(d, part_idx, src, 1.0);
                let pos = self.projectiles[k].pos;
                self.wind_charge_burst_at(k, pos);
                self.projectiles[k].removed = true;
            }
            other => {
                self.throwable_impact(k, other, None);
            }
        }
    }

    /// Arrow/SpectralArrow.doPostHurtEffects; use the fired stack, not current inventory.
    fn arrow_effects(&mut self, k: usize, t: usize) {
        let Kind::Arrow { ammo, spectral, .. } = &self.projectiles[k].kind else {
            return;
        };
        let g = self.globals.clone();
        let effects = if *spectral {
            g.effects
                .get("minecraft:glowing")
                .map(|def| vec![Effect::new(def, 0, 200)])
                .unwrap_or_default()
        } else if let Some(Comp::Potion(name)) = ammo.get(CompKind::PotionContents) {
            let scale = if g.items.info(ammo.item).name == "minecraft:tipped_arrow" {
                0.125
            } else {
                1.0
            };
            g.effects
                .potion(name)
                .iter()
                .cloned()
                .map(|mut effect| {
                    if !effect.infinite() && effect.duration != 0 {
                        effect.duration = ((effect.duration as f32 * scale) as i32).max(1);
                    }
                    effect
                })
                .collect()
        } else {
            Vec::new()
        };
        let victim = self.players[t].uuid();
        for effect in effects {
            let Some(t) = self.index(victim) else { break };
            self.add_effect_index(t, effect);
        }
    }

    /// What a thrown item does when it lands (block or entity).
    fn throwable_impact(&mut self, k: usize, kind: Kind, hit_player: Option<usize>) {
        let p = &mut self.projectiles[k];
        p.removed = true;
        let (pos, old, owner) = (p.pos, p.old_pos, p.owner);
        match kind {
            Kind::Snowball | Kind::Egg | Kind::IceBall => {
                if matches!(kind, Kind::IceBall) {
                    self.play_sound(pos, "minecraft:entity.ice_ball.break", 6, 0.5, 1.0);
                }
                let ev = EntityEvent {
                    entity_id: self.projectiles[k].id,
                    event: 3,
                };
                for o in &self.players {
                    if self.projectiles[k].seen_by.contains(&o.uuid()) {
                        o.send(&ev);
                    }
                }
            }
            Kind::Pearl => {
                let Some(o) = owner.and_then(|u| self.index(u)) else {
                    return;
                };
                if self.players[o].living.dead {
                    return;
                }
                // Teleport to where the pearl was at the start of the tick, keeping rotation
                // and velocity (relative flags), then 5 ender pearl damage.
                self.teleport_relative(o, old);
                self.players[o].living.fall_distance = 0.0;
                self.players[o].living.reset_impulse_context();
                let ty = self
                    .globals
                    .combat
                    .damage
                    .index("minecraft:ender_pearl")
                    .unwrap_or(0);
                let pearl = (self.projectiles[k].id, "minecraft:ender_pearl".to_owned());
                self.hurt(
                    o,
                    DamageSource {
                        ty,
                        causing: Some(pearl.clone()),
                        direct: Some(pearl),
                        position: Some(old),
                    },
                    5.0,
                );
                self.play_sound(old, "minecraft:entity.player.teleport", 7, 1.0, 1.0);
            }
            Kind::Potion(stack) => self.splash(k, &stack, pos, hit_player),
            Kind::XpBottle => {
                if self.registry.combat_scope.is_some()
                    && let Some(u) = self.projectiles[k].owner
                {
                    if let Some(i) = self.index(u)
                        && self.players[i].combat_rules.is_some_and(|r| r.fast_experience)
                    {
                        let points = 3 + self.rng.next_int(5) + self.rng.next_int(5);
                        let rest = self.repair_with_xp(u, points);
                        if rest > 0 {
                            self.give_experience_points(u, rest);
                        }
                        self.sound_to(u, "minecraft:entity.experience_orb.pickup", 0.5, 1.2);
                    }
                    return;
                }
                // `ThrownExperienceBottle.onHit`: splash particles, 3-11 experience.
                let at = mc_types::BlockPos::new(
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                );
                self.splash_effect(at, pos, -13083194, false);
                let n = 3 + self.rng.next_int(5) + self.rng.next_int(5);
                self.award_experience(pos, n);
            }
            Kind::Arrow { .. }
            | Kind::Trident { .. }
            | Kind::Fireball { .. }
            | Kind::DragonFireball { .. }
            | Kind::WindCharge
            | Kind::Spike { .. }
            | Kind::Firework { .. } => {}
        }
    }

    /// `AbstractThrownPotion.applySplash`.
    fn splash(&mut self, k: usize, stack: &ItemStack, pos: [f64; 3], hit_player: Option<usize>) {
        let g = self.globals.clone();
        let Some(Comp::Potion(name)) = stack.get(CompKind::PotionContents) else {
            return;
        };
        let effects: Vec<Effect> = g.effects.potion(name).to_vec();
        let projectile = &self.projectiles[k];
        if !self.valid_origin(projectile.owner, projectile.origin) {
            return;
        }
        let lingering = g.items.info(stack.item).name == "minecraft:lingering_potion";
        if lingering {
            self.spawn_area_effect_cloud(super::clouds::CloudSpec {
                pos,
                radius: 3.0,
                radius_per_tick: -3.0 / 600.0,
                radius_on_use: -0.5,
                duration: 600,
                duration_on_use: 0,
                wait_time: 10,
                reapplication_delay: 20,
                owner: projectile.owner,
                owner_entity_id: Some(projectile.owner_id),
                owner_type: "minecraft:player",
                effects: effects.clone(),
                potion_duration_scale: 0.25,
                dragon_breath: false,
            });
        }
        let area = physics::inflate(bbox(pos, &self.projectiles[k].kind), 4.0, 2.0, 4.0);
        let targets: Vec<(Uuid, f64)> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                !lingering && !o.living.dead && o.game_mode != 3 && physics::intersects(&area, &player_box(o))
            })
            .filter(|(_, o)| {
                self.can_affect(
                    self.projectiles[k].owner,
                    self.projectiles[k].origin,
                    o.uuid(),
                    false,
                )
            })
            .filter_map(|(n, o)| {
                let d2: f64 = (0..3).map(|a| (o.pos[a] - pos[a]).powi(2)).sum();
                (d2 < 16.0).then(|| {
                    (
                        o.uuid(),
                        if Some(n) == hit_player {
                            1.0
                        } else {
                            1.0 - d2.sqrt() / 4.0
                        },
                    )
                })
            })
            .collect();
        for (u, f) in targets {
            for e in &effects {
                let def = &g.effects.defs[e.def];
                let Some(t) = self.index(u) else { break };
                if def.instant {
                    match tick_action(&def.name, e.amplifier, 1) {
                        TickAction::InstantHeal(h) => {
                            let a = g.attrs;
                            self.players[t]
                                .living
                                .heal(((f * h as f64) + 0.5) as i32 as f32, &a);
                        }
                        TickAction::InstantHarm(d) => {
                            let src = self.projectile_source(k, "minecraft:indirect_magic");
                            self.hurt(t, src, ((f * d as f64) + 0.5) as i32 as f32);
                        }
                        _ => {}
                    }
                } else {
                    let duration = (f * e.duration as f64 + 0.5) as i32;
                    if duration > 20 {
                        self.add_effect_index(t, Effect::new(e.def, e.amplifier, duration));
                    }
                }
            }
        }
        // Splash particles in the potion's colour (level event 2002 / 2007 instant).
        let instant = effects.iter().any(|e| g.effects.defs[e.def].instant);
        let color = potion_color(&g, &effects);
        let at = mc_types::BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        );
        self.splash_effect(at, pos, color, instant);
    }

    /// Splash particles (2002, 2007 for instant effects). Up to 26.2 they come with the
    /// breaking glass; since 26.3 that sound is level event 1053 / 1054.
    fn splash_effect(&self, at: mc_types::BlockPos, pos: [f64; 3], color: i32, instant: bool) {
        let ev = LevelEvent {
            event: if instant { 2007 } else { 2002 },
            pos: at,
            data: color,
            global: false,
        };
        let glass = LevelEvent {
            event: if instant { 1054 } else { 1053 },
            data: 0,
            ..ev
        };
        for o in &self.players {
            let d2: f64 = (0..3).map(|a| (o.pos[a] - pos[a]).powi(2)).sum();
            if d2 < 64.0 * 64.0 {
                if o.carry.version >= ProtocolVersion::V777 {
                    o.send(&glass);
                }
                o.send(&ev);
            }
        }
    }

    fn teleport_relative(&mut self, i: usize, pos: [f64; 3]) {
        let uuid = self.players[i].uuid();
        let p = &mut self.players[i];
        p.pos = pos;
        let id = p.next_teleport;
        p.next_teleport += 1;
        p.pending_teleport = Some(id);
        p.tracker.needs_sync = true;
        // Relative rotation (yaw 8, pitch 16) and, from 1.21.2, relative delta movement.
        let rel = if p.carry.version >= ProtocolVersion::V768 {
            8 | 16 | 32 | 64 | 128
        } else {
            8 | 16
        };
        p.send(&PlayerPosition {
            teleport_id: id,
            pos,
            delta: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            relatives: rel,
        });
        self.guard.on_teleport(uuid, pos, id);
    }

    // ------------------------------------------------------------ burning

    /// `LivingEntity.igniteForTicks`: Fire Protection shortens it (`burning_time`), and
    /// `Player.setRemainingFireTicks` caps invulnerable players at one tick.
    pub(super) fn ignite(&mut self, t: usize, ticks: i32) {
        let burning_time = self.globals.attrs.burning_time;
        let p = &mut self.players[t];
        let mut ticks = (ticks as f64 * p.living.attrs.value(burning_time)).ceil() as i32;
        if matches!(p.game_mode, 1 | 3) {
            ticks = ticks.min(1);
        }
        p.living.fire_ticks = p.living.fire_ticks.max(ticks);
    }

    /// `Entity.isInRain` of a player: rain on the feet block or on the top of the box.
    fn in_rain(&self, i: usize) -> bool {
        let p = &self.players[i];
        self.weather.raining
            && (self.can_see_sky(p.pos) || self.can_see_sky([p.pos[0], p.pos[1] + p.height(), p.pos[2]]))
    }

    /// `Entity.baseTick` fire: 1 damage every 20 ticks while burning; water and rain put it out.
    pub(super) fn tick_fire(&mut self) {
        let uuids: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
        for uuid in uuids {
            let Some(i) = self.index(uuid) else { continue };
            if self.players[i].living.fire_ticks <= 0 || self.players[i].living.dead {
                continue;
            }
            if self.in_water(i) || self.in_rain(i) {
                self.players[i].living.fire_ticks = 0;
                continue;
            }
            let ft = self.players[i].living.fire_ticks;
            if ft % 20 == 0
                && !self.players[i].in_lava
                && self.effect_amp(i, "minecraft:fire_resistance").is_none()
            {
                let ty = self.globals.combat.damage.index("minecraft:on_fire").unwrap_or(0);
                self.hurt(
                    i,
                    DamageSource {
                        ty,
                        causing: None,
                        direct: None,
                        position: None,
                    },
                    1.0,
                );
            }
            if let Some(i) = self.index(uuid) {
                self.players[i].living.fire_ticks -= 1;
            }
        }
    }

    // ------------------------------------------------------------ pickup and tracking

    /// Grounded arrows and tridents return to eligible players after the seven-tick shake.
    pub(super) fn pickup_arrows(&mut self) {
        let g = self.globals.clone();
        for k in 0..self.projectiles.len() {
            let p = &self.projectiles[k];
            let (pickup, ground_ticks, stack, trident) = match &p.kind {
                Kind::Arrow {
                    in_ground: true,
                    pickup,
                    ground_ticks,
                    ammo,
                    ..
                } => (*pickup, *ground_ticks, ammo, false),
                Kind::Trident {
                    in_ground,
                    pickup,
                    ground_ticks,
                    weapon,
                    ..
                } if *in_ground || p.no_physics => (*pickup, *ground_ticks, weapon, true),
                _ => continue,
            };
            let intangible = matches!(&p.kind, Kind::Arrow { ammo, .. } if ammo.get(CompKind::IntangibleProjectile).is_some());
            if p.removed || (ground_ticks < 7 && !p.no_physics) || (!pickup && !trident && !intangible) {
                continue;
            }
            let b = bbox(p.pos, &p.kind);
            let id = p.id;
            let seen = p.seen_by.clone();
            let owner = p.owner;
            let stack = stack.clone();
            for i in 0..self.players.len() {
                let o = &self.players[i];
                if o.living.dead || o.game_mode == 3 {
                    continue;
                }
                if trident && owner.is_some_and(|owner| owner != o.uuid()) {
                    continue;
                }
                if !pickup && o.game_mode != 1 {
                    continue;
                }
                let reach = physics::inflate(player_box(o), 1.0, 0.5, 1.0);
                if !physics::intersects(&reach, &b) {
                    continue;
                }
                if pickup {
                    let uuid = o.uuid();
                    let mut ev = hk::ItemPickup {
                        player: uuid,
                        item_entity: id,
                        stack: stack.clone(),
                        cancelled: false,
                    };
                    self.fire(&mut ev);
                    if ev.cancelled || self.index(uuid) != Some(i) {
                        continue;
                    }
                    let mut recovered = stack.clone();
                    if !self.players[i].inventory.add(&mut recovered, &g.items) {
                        continue;
                    }
                }
                let collector = self.players[i].carry.entity_id;
                let take = TakeItemEntity {
                    item: id,
                    collector,
                    amount: 1,
                };
                for o in &self.players {
                    if seen.contains(&o.uuid()) || o.carry.entity_id == collector {
                        o.send(&take);
                    }
                }
                self.projectiles[k].removed = true;
                break;
            }
        }
    }

    fn projectile_data(&self, p: &Projectile, v: ProtocolVersion) -> Option<SetEntityData> {
        match &p.kind {
            Kind::Arrow {
                crit,
                ammo,
                spectral,
                in_ground,
                ..
            } => Some(SetEntityData {
                entity_id: p.id,
                entries: arrow_metadata(
                    *crit,
                    p.pierce,
                    *in_ground,
                    (!spectral).then(|| match ammo.get(CompKind::PotionContents) {
                        Some(Comp::Potion(name)) => {
                            potion_color(&self.globals, self.globals.effects.potion(name))
                        }
                        _ => -1,
                    }),
                    v,
                ),
            }),
            Kind::Trident {
                in_ground,
                foil,
                loyalty,
                ..
            } => {
                let mut entries = arrow_metadata(false, 0, *in_ground, None, v);
                if p.no_physics {
                    entries[0].value = DataValue::Byte(2);
                }
                entries.push(DataEntry {
                    index: if v >= ProtocolVersion::V768 { 11 } else { 10 },
                    serializer: 0,
                    value: DataValue::Byte(*loyalty as i8),
                });
                entries.push(DataEntry {
                    index: if v >= ProtocolVersion::V768 { 12 } else { 11 },
                    serializer: 8,
                    value: DataValue::Bool(*foil),
                });
                Some(SetEntityData {
                    entity_id: p.id,
                    entries,
                })
            }
            Kind::Firework {
                item,
                shot_at_angle,
                attached,
                ..
            } => {
                let mut raw = Vec::new();
                put_slot(&mut raw, self.globals.ids[&v].items.encode(item).as_ref(), v);
                let mut entries = vec![
                    DataEntry {
                        index: 8,
                        serializer: 7,
                        value: DataValue::Raw(raw),
                    },
                    DataEntry {
                        index: 10,
                        serializer: 8,
                        value: DataValue::Bool(*shot_at_angle),
                    },
                ];
                if let Some(target) = attached.and_then(|player| self.index(player)) {
                    entries.insert(
                        1,
                        DataEntry {
                            index: 9,
                            serializer: mc_proto::entity_data::optional_unsigned_int(v),
                            value: DataValue::OptUnsignedInt(Some(self.players[target].carry.entity_id)),
                        },
                    );
                }
                Some(SetEntityData {
                    entity_id: p.id,
                    entries,
                })
            }
            Kind::Potion(stack) => {
                let mut raw = Vec::new();
                put_slot(&mut raw, self.globals.ids[&v].items.encode(stack).as_ref(), v);
                Some(SetEntityData {
                    entity_id: p.id,
                    entries: vec![DataEntry {
                        index: 8,
                        serializer: 7,
                        value: DataValue::Raw(raw),
                    }],
                })
            }
            _ => None,
        }
    }

    /// ChunkMap.addEntity pairs viewers immediately, before the first entity tick.
    pub(super) fn track_projectile(&mut self, k: usize) {
        if self.projectiles[k].removed {
            return;
        }
        for vi in 0..self.players.len() {
            let (p, viewer) = (&self.projectiles[k], &self.players[vi]);
            let chunk = ChunkPos::new((p.pos[0].floor() as i32) >> 4, (p.pos[2].floor() as i32) >> 4);
            let should = (self.registry.combat_scope.is_none()
                || p.owner
                    .is_none_or(|u| u == viewer.uuid() || self.can_see(viewer.uuid(), u)))
                && in_range(viewer.pos, p.pos, PROJECTILE_RANGE, self.view_distance)
                && viewer.view.sent.contains(&chunk);
            let tracked = p.seen_by.contains(&viewer.uuid());
            let version = viewer.carry.version;
            if should && !tracked {
                viewer.send(&AddEntity {
                    id: p.id,
                    uuid: p.uuid,
                    entity_type: self.entity_type_id(
                        version,
                        match &p.kind {
                            Kind::Potion(item)
                                if self.globals.items.info(item.item).name
                                    == "minecraft:lingering_potion" =>
                            {
                                "minecraft:lingering_potion"
                            }
                            kind => kind.entity_type(),
                        },
                    ),
                    pos: p.pos,
                    velocity: p.vel,
                    pitch: mc_proto::buf::pack_degrees(p.pitch),
                    yaw: mc_proto::buf::pack_degrees(p.yaw),
                    head_yaw: 0,
                    data: match p.kind {
                        Kind::Spike { state, .. } => self.proto_state(state, version),
                        _ => p.owner_id,
                    },
                });
                if let Some(data) = self.projectile_data(p, version) {
                    viewer.send(&data);
                }
                let uuid = viewer.uuid();
                self.projectiles[k].seen_by.insert(uuid);
            } else if !should && tracked {
                viewer.send(&RemoveEntities(vec![p.id]));
                let uuid = viewer.uuid();
                self.projectiles[k].seen_by.remove(&uuid);
            }
        }
    }

    pub(super) fn track_projectiles(&mut self) {
        let mut k = 0;
        while k < self.projectiles.len() {
            if self.projectiles[k].removed {
                let p = self.projectiles.swap_remove(k);
                let gone = RemoveEntities(vec![p.id]);
                for o in &self.players {
                    if p.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.projectiles.len() {
            self.track_projectile(k);
        }
        for k in 0..self.projectiles.len() {
            let p = &mut self.projectiles[k];
            if p.seen_by.is_empty() {
                let (pos, vel, yaw, pitch) = (p.pos, p.vel, p.yaw, p.pitch);
                p.tracker.idle_moving(pos, yaw, pitch, 0.0, vel);
                continue;
            }
            let ground = !p.no_physics
                && matches!(
                    p.kind,
                    Kind::Arrow { in_ground: true, .. } | Kind::Trident { in_ground: true, .. }
                );
            let vel = if ground { [0.0; 3] } else { p.vel };
            let ch = p
                .tracker
                .send_changes_moving(p.pos, p.yaw, p.pitch, 0.0, ground, false, vel);
            let p = &self.projectiles[k];
            for o in &self.players {
                if !p.seen_by.contains(&o.uuid()) {
                    continue;
                }
                let id = p.id;
                if let Some(m) = ch.motion {
                    o.send(&SetEntityMotion { id, velocity: m });
                }
                match ch.movement {
                    Movement::None => {}
                    Movement::Pos(d) => o.send(&MoveEntityPos(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: None,
                        on_ground: ground,
                    })),
                    Movement::Rot(y, x) => o.send(&MoveEntityRot(MoveEntity {
                        id,
                        delta: None,
                        rot: Some((y, x)),
                        on_ground: ground,
                    })),
                    Movement::PosRot(d, y, x) => o.send(&MoveEntityPosRot(MoveEntity {
                        id,
                        delta: Some(d),
                        rot: Some((y, x)),
                        on_ground: ground,
                    })),
                    Movement::Sync => {
                        if o.carry.version >= ProtocolVersion::V768 {
                            o.send(&EntityPositionSync {
                                id,
                                pos: p.pos,
                                delta: vel,
                                yaw: p.yaw,
                                pitch: p.pitch,
                                head_yaw: p.yaw,
                                on_ground: ground,
                            });
                        } else {
                            o.send(&TeleportEntityLegacy {
                                id,
                                pos: p.pos,
                                yaw: mc_proto::buf::pack_degrees(p.yaw),
                                pitch: mc_proto::buf::pack_degrees(p.pitch),
                                on_ground: ground,
                            });
                        }
                    }
                }
            }
        }
        for k in 0..self.projectiles.len() {
            if !self.projectiles[k].data_dirty {
                continue;
            }
            for player in &self.players {
                let p = &self.projectiles[k];
                if p.seen_by.contains(&player.uuid())
                    && let Some(data) = self.projectile_data(p, player.carry.version)
                {
                    player.send(&data);
                }
            }
            self.projectiles[k].data_dirty = false;
        }
        // A fireball burns from its second tick (`igniteForSeconds` after `baseTick`).
        for p in &self.projectiles {
            if p.is_fireball() && p.tick_count == 2 {
                let d = SetEntityData {
                    entity_id: p.id,
                    entries: vec![DataEntry {
                        index: 0,
                        serializer: 0,
                        value: DataValue::Byte(0x01),
                    }],
                };
                for o in &self.players {
                    if p.seen_by.contains(&o.uuid()) {
                        o.send(&d);
                    }
                }
            }
        }
    }
}

/// Arrow metadata layout; pre-1.20.5 color is RGB, newer clients use ARGB.
fn arrow_metadata(
    crit: bool,
    pierce: u8,
    in_ground: bool,
    color: Option<i32>,
    v: ProtocolVersion,
) -> Vec<DataEntry> {
    let mut entries = vec![
        DataEntry {
            index: 8,
            serializer: 0,
            value: DataValue::Byte(crit as i8),
        },
        DataEntry {
            index: 9,
            serializer: 0,
            value: DataValue::Byte(pierce as i8),
        },
    ];
    // 1.21.2 inserted AbstractArrow.IN_GROUND before Arrow's potion color.
    if v >= ProtocolVersion::V768 {
        entries.push(DataEntry {
            index: 10,
            serializer: 8,
            value: DataValue::Bool(in_ground),
        });
    }
    if let Some(color) = color {
        entries.push(DataEntry {
            index: if v >= ProtocolVersion::V768 { 11 } else { 10 },
            serializer: 1,
            value: DataValue::Int(if color != -1 && v >= ProtocolVersion::V766 {
                color | (0xFF000000u32 as i32)
            } else {
                color
            }),
        });
    }
    entries
}

/// The look vector (`Entity.calculateViewVector`).
fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    mc_types::mth::view_vector(yaw, pitch)
}

/// `PotionContents.getColorOptional`: amplifier-weighted mix of the effect colours.
fn potion_color(g: &crate::globals::Globals, effects: &[Effect]) -> i32 {
    let (mut r, mut gg, mut b, mut n) = (0i32, 0i32, 0i32, 0i32);
    for e in effects {
        let c = g.effects.defs[e.def].color;
        let w = e.amplifier + 1;
        r += w * ((c >> 16) & 0xFF);
        gg += w * ((c >> 8) & 0xFF);
        b += w * (c & 0xFF);
        n += w;
    }
    if n == 0 {
        return 0x385DC6; // water bottle blue
    }
    ((r / n) << 16) | ((gg / n) << 8) | (b / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_metadata_matches_each_protocols_ground_and_color_fields() {
        for v in ProtocolVersion::ALL {
            let data = arrow_metadata(true, 4, true, Some(0x123456), v);
            assert_eq!(data[0].value, DataValue::Byte(1));
            assert_eq!(data[1].value, DataValue::Byte(4));
            let ground = data
                .iter()
                .find(|entry| matches!(entry.value, DataValue::Bool(_)));
            assert_eq!(ground.is_some(), v >= ProtocolVersion::V768);
            let color = data.last().unwrap();
            assert_eq!(color.index, if v >= ProtocolVersion::V768 { 11 } else { 10 });
            assert_eq!(
                color.value,
                DataValue::Int(if v >= ProtocolVersion::V766 {
                    0xFF123456u32 as i32
                } else {
                    0x123456
                })
            );
            let spectral = arrow_metadata(false, 0, false, None, v);
            assert!(!spectral.iter().any(|entry| entry.serializer == 1));
            let empty = arrow_metadata(false, 0, false, Some(-1), v);
            assert_eq!(empty.last().unwrap().value, DataValue::Int(-1));
        }
    }

    #[test]
    fn dragon_fireball_splash_skips_the_owning_dragons_team() {
        use crate::instance::containers::test_support;

        let mut inst = test_support::instance();
        let (ally, _ally_out) = test_support::attach(&mut inst, "Ally", [0.5, 70.0, 0.5], 0);
        inst.set_player_team(ally, Some("red"));
        let did = inst.spawn_dragon([0.5, 120.0, 0.5], mc_types::BlockPos::new(0, 120, 0), Some("red"));

        // Only a team mate is within 4 blocks: the cloud stays on the impact point instead of
        // snapping onto the spared player.
        inst.launch_dragon_fireball(did, [2.5, 70.0, 0.5], [1.0, 0.0, 0.0]);
        inst.dragon_fireball_splash(0);
        assert_eq!(inst.clouds.len(), 1);
        assert_eq!(inst.clouds[0].pos, [2.5, 70.0, 0.5]);
        assert_eq!(inst.clouds[0].team.as_deref(), Some("red"));

        // A player outside that team still pulls the cloud onto themselves.
        let (_enemy, _enemy_out) = test_support::attach(&mut inst, "Enemy", [4.5, 70.0, 0.5], 0);
        inst.launch_dragon_fireball(did, [2.5, 70.0, 0.5], [1.0, 0.0, 0.0]);
        inst.dragon_fireball_splash(1);
        assert_eq!(inst.clouds.len(), 2);
        assert_eq!(inst.clouds[1].pos, [4.5, 70.0, 0.5]);
    }

    #[test]
    fn dragon_fireball_splash_snaps_without_a_team() {
        use crate::instance::containers::test_support;

        let mut inst = test_support::instance();
        let (victim, _out) = test_support::attach(&mut inst, "Victim", [0.5, 70.0, 0.5], 0);
        inst.set_player_team(victim, Some("red"));
        // A teamless (End) dragon has nobody to spare, so the snap stays vanilla.
        let did = inst.spawn_dragon([0.5, 120.0, 0.5], mc_types::BlockPos::new(0, 120, 0), None);
        inst.launch_dragon_fireball(did, [2.5, 70.0, 0.5], [1.0, 0.0, 0.0]);
        inst.dragon_fireball_splash(0);
        assert_eq!(inst.clouds.len(), 1);
        assert_eq!(inst.clouds[0].pos, [0.5, 70.0, 0.5]);
        assert_eq!(inst.clouds[0].team, None);
    }

    #[test]
    fn rain_clears_a_burning_arrow_only_under_open_sky() {
        use crate::instance::containers::test_support;

        let mut inst = test_support::instance();
        test_support::attach(&mut inst, "Archer", [0.5, 70.0, 0.5], 0);
        let arrow = Kind::Arrow {
            base_damage: 2.0,
            crit: false,
            weapon: ItemStack::new(inst.globals.items.get("bow").unwrap(), 1),
            ammo: ItemStack::new(inst.globals.items.get("arrow").unwrap(), 1),
            spectral: false,
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
        };
        inst.set_weather(true, false);
        let k = inst.spawn_projectile(0, arrow.clone(), [0.5, 70.5, 0.5], [0.0, 0.0, 0.0]);
        inst.projectiles[k].on_fire = true;
        inst.tick_projectiles();
        assert!(!inst.projectiles[k].on_fire, "rain clears AbstractArrow fire");

        // `Entity.isInRain` needs rain at the arrow: a solid block above blocks the sky.
        let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
        inst.place(mc_types::BlockPos::new(0, 72, 0), stone);
        let k = inst.spawn_projectile(0, arrow, [0.5, 70.5, 0.5], [0.0, 0.0, 0.0]);
        inst.projectiles[k].on_fire = true;
        inst.tick_projectiles();
        assert!(inst.projectiles[k].on_fire, "a roof shelters the arrow from rain");
    }

    #[test]
    fn a_thrown_snowball_knocks_a_mob_back_without_damage() {
        use crate::instance::containers::test_support;

        let mut inst = test_support::instance();
        test_support::attach(&mut inst, "Thrower", [0.5, 70.0, 0.5], 0);
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.spawn_projectile(0, Kind::Snowball, [0.5, 70.5, 0.5], [0.0, 0.0, 3.0]);
        inst.tick_projectiles();
        assert_eq!(
            inst.mobs[0].health, 20.0,
            "a snowball deals 0 damage to non-Blazes"
        );
        assert!(
            (inst.mobs[0].vel[2] - 0.4).abs() < 1.0E-9,
            "zero-damage thrown hits still apply the default 0.4 knockback"
        );
        assert_eq!(inst.mobs[0].hurt_time, 10);
    }
}
