//! Living-entity state of a player (`LivingEntity` / `Player` / `FoodData` fields) and the
//! pure parts of their per-tick upkeep: attributes from equipment, the server-side velocity
//! simulation, hunger.
//!
//! Server-side velocity matters for feel: vanilla runs `LivingEntity.travel` for every
//! player on the server, and knockback halves that velocity. On the ground it settles at
//! y = -0.0784, which is why a hit lifts a grounded player by min(0.4, -0.0392 + 0.4) = 0.3608.

use crate::item::{Comp, CompKind, ItemStack};
use crate::menu::{Inventory, OFFHAND};
use crate::physics;
use mc_data::blocks::BlockTable;
use mc_world::chunk::World;
use vanilla_combat::{Attr, AttributeMap, CombatData, Modifier, Slot};

/// Equipment slots of a player and their inventory index (`None` = selected hotbar slot).
pub const EQUIPMENT: [(Slot, Option<usize>); 6] = [
    (Slot::Mainhand, None),
    (Slot::Offhand, Some(OFFHAND)),
    (Slot::Feet, Some(36)),
    (Slot::Legs, Some(37)),
    (Slot::Chest, Some(38)),
    (Slot::Head, Some(39)),
];

pub fn equipped(inv: &Inventory, slot: Option<usize>) -> &ItemStack {
    match slot {
        None => inv.selected_item(),
        Some(i) => &inv.items[i],
    }
}

pub fn enchantments(s: &ItemStack) -> &[(String, i32)] {
    match s.get(CompKind::Enchantments) {
        Some(Comp::Enchantments(l)) => l,
        _ => &[],
    }
}

/// Attribute indices the server uses often.
#[derive(Clone, Copy, Debug)]
pub struct Attrs {
    pub armor: Attr,
    pub armor_toughness: Attr,
    pub attack_damage: Attr,
    pub attack_knockback: Attr,
    pub attack_speed: Attr,
    pub knockback_resistance: Attr,
    pub explosion_knockback_resistance: Attr,
    pub max_health: Attr,
    pub max_absorption: Attr,
    pub movement_speed: Attr,
    pub water_movement_efficiency: Attr,
    pub sneaking_speed: Attr,
    pub sweeping_damage_ratio: Attr,
    pub gravity: Attr,
    pub burning_time: Attr,
    pub safe_fall_distance: Attr,
    pub fall_damage_multiplier: Attr,
    pub entity_interaction_range: Attr,
    pub block_interaction_range: Attr,
}

impl Attrs {
    pub fn new(c: &CombatData) -> Self {
        let g = |n: &str| c.attrs.get(n).unwrap_or_else(|| panic!("attribute {n}"));
        Self {
            armor: g("minecraft:armor"),
            armor_toughness: g("minecraft:armor_toughness"),
            attack_damage: g("minecraft:attack_damage"),
            attack_knockback: g("minecraft:attack_knockback"),
            attack_speed: g("minecraft:attack_speed"),
            knockback_resistance: g("minecraft:knockback_resistance"),
            explosion_knockback_resistance: g("minecraft:explosion_knockback_resistance"),
            max_health: g("minecraft:max_health"),
            max_absorption: g("minecraft:max_absorption"),
            movement_speed: g("minecraft:movement_speed"),
            water_movement_efficiency: g("minecraft:water_movement_efficiency"),
            sneaking_speed: g("minecraft:sneaking_speed"),
            sweeping_damage_ratio: g("minecraft:sweeping_damage_ratio"),
            gravity: g("minecraft:gravity"),
            burning_time: g("minecraft:burning_time"),
            safe_fall_distance: g("minecraft:safe_fall_distance"),
            fall_damage_multiplier: g("minecraft:fall_damage_multiplier"),
            entity_interaction_range: g("minecraft:entity_interaction_range"),
            block_interaction_range: g("minecraft:block_interaction_range"),
        }
    }
}

/// Player state [`Living::travel`] reads besides its own velocity and attributes.
#[derive(Clone, Copy, Debug, Default)]
pub struct TravelInput {
    pub sneaking: bool,
    pub sprinting: bool,
    pub fall_flying: bool,
    /// `Entity.onGround()` before the step.
    pub on_ground: bool,
    pub dolphins_grace: bool,
    pub slow_falling: bool,
    /// Levitation amplifier.
    pub levitation: Option<i32>,
}

pub struct Living {
    pub health: f32,
    pub absorption: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    food_timer: i32,
    pub invulnerable_time: i32,
    pub last_hurt: f32,
    pub hurt_time: i32,
    pub attack_ticker: i32,
    last_main: ItemStack,
    /// Server-side `deltaMovement`.
    pub velocity: [f64; 3],
    /// `hurtMarked`: send the velocity to the player (and trackers) this tick.
    pub hurt_marked: bool,
    /// Vertical and horizontal collisions in the last server travel step.
    pub collided_below: bool,
    pub horizontal_collision: bool,
    pub fall_distance: f64,
    pub current_impulse_impact_pos: Option<[f64; 3]>,
    pub ignore_fall_damage_from_current_impulse: bool,
    pub impulse_reset_grace: i32,
    pub dead: bool,
    pub death_ticks: i32,
    pub effects: Vec<crate::effects::Effect>,
    /// `remainingFireTicks`.
    pub fire_ticks: i32,
    /// `Entity.ticksFrozen`, and the step of it the clients were told.
    pub frozen_ticks: i32,
    pub frozen_shown: i32,
    pub attrs: AttributeMap,
    sent_attrs: Option<AttributeMap>,
    equipment: [ItemStack; EQUIPMENT.len()],
    equip_mods: Vec<(Attr, String)>,
    sent_health: Option<(f32, i32, bool)>,
    pub absorption_dirty: bool,
}

impl Living {
    pub fn new(c: &CombatData) -> Self {
        Self {
            health: 20.0,
            absorption: 0.0,
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            food_timer: 0,
            invulnerable_time: 0,
            last_hurt: 0.0,
            hurt_time: 0,
            attack_ticker: 0,
            last_main: ItemStack::EMPTY,
            velocity: [0.0; 3],
            hurt_marked: false,
            collided_below: false,
            horizontal_collision: false,
            fall_distance: 0.0,
            current_impulse_impact_pos: None,
            ignore_fall_damage_from_current_impulse: false,
            impulse_reset_grace: 0,
            dead: false,
            death_ticks: 0,
            effects: Vec::new(),
            fire_ticks: 0,
            frozen_ticks: 0,
            frozen_shown: 0,
            attrs: AttributeMap::new(&c.attrs, &c.player_base),
            sent_attrs: None,
            equipment: std::array::from_fn(|_| ItemStack::EMPTY),
            equip_mods: Vec::new(),
            sent_health: None,
            absorption_dirty: false,
        }
    }

    /// Back to a fresh life (respawn).
    pub fn reset(&mut self, c: &CombatData) {
        let attrs = std::mem::replace(&mut self.attrs, AttributeMap::new(&c.attrs, &c.player_base));
        *self = Living {
            sent_attrs: None,
            ..Living::new(c)
        };
        drop(attrs);
    }

    pub fn max_health(&self, a: &Attrs) -> f32 {
        self.attrs.value(a.max_health) as f32
    }

    /// `Player.getCurrentItemAttackStrengthDelay`.
    pub fn attack_delay(&self, a: &Attrs) -> f32 {
        (1.0 / self.attrs.value(a.attack_speed) * 20.0) as f32
    }

    /// `Player.getAttackStrengthScale(adjust)`.
    pub fn attack_strength(&self, a: &Attrs, adjust: f32) -> f32 {
        ((self.attack_ticker as f32 + adjust) / self.attack_delay(a)).clamp(0.0, 1.0)
    }

    pub fn heal(&mut self, amount: f32, a: &Attrs) {
        if self.health > 0.0 {
            self.health = (self.health + amount).min(self.max_health(a));
        }
    }

    pub fn add_exhaustion(&mut self, amount: f32) {
        self.exhaustion = (self.exhaustion + amount).min(40.0);
    }

    /// `LivingEntity.collectEquipmentChanges` + attribute modifiers of the worn items and
    /// their enchantments (`EnchantmentHelper.forEachModifier`). Returns true on change.
    pub fn refresh_equipment(&mut self, inv: &Inventory, c: &CombatData) -> bool {
        if EQUIPMENT
            .iter()
            .enumerate()
            .all(|(k, (_, i))| equipped(inv, *i) == &self.equipment[k])
        {
            return false;
        }
        for (a, id) in self.equip_mods.drain(..) {
            self.attrs.remove(a, &id);
        }
        for (slot, i) in EQUIPMENT {
            let stack = equipped(inv, i);
            if stack.is_empty() {
                continue;
            }
            for m in c.item_modifiers(stack.item.0) {
                if m.slots.test(slot) {
                    self.attrs.add(
                        m.attr,
                        Modifier {
                            id: m.id.clone(),
                            amount: m.amount,
                            op: m.op,
                        },
                    );
                    self.equip_mods.push((m.attr, m.id.clone()));
                }
            }
            for (key, level) in enchantments(stack) {
                let Some(def) = c.enchantments.get(key) else {
                    continue;
                };
                if !def.in_slot(slot) {
                    continue;
                }
                for e in &def.attributes {
                    let id = format!("{}/{}", e.id, slot_name(slot));
                    self.attrs.add(
                        e.attr,
                        Modifier {
                            id: id.clone(),
                            amount: e.amount.calculate(*level) as f64,
                            op: e.op,
                        },
                    );
                    self.equip_mods.push((e.attr, id));
                }
            }
        }
        for (k, (_, i)) in EQUIPMENT.iter().enumerate() {
            let stack = equipped(inv, *i);
            if stack != &self.equipment[k] {
                self.equipment[k] = stack.clone();
            }
        }
        true
    }

    /// Attack strength upkeep of `Player.tick`.
    pub fn tick_attack(&mut self, main: &ItemStack) {
        self.tick_attack_with_swap(main, false);
    }

    pub fn tick_attack_with_swap(&mut self, main: &ItemStack, preserve: bool) {
        self.attack_ticker = self.attack_ticker.saturating_add(1);
        if self.last_main != *main {
            if !self.last_main.same_item(main) {
                self.attack_ticker = if preserve { self.attack_ticker.min(101) } else { 0 };
            }
            self.last_main = main.clone();
        }
    }

    /// Client-syncable attributes that changed since the last call.
    pub fn attribute_changes(&mut self, c: &CombatData) -> Vec<Attr> {
        let changed: Vec<Attr> = match &self.sent_attrs {
            None => (0..c.attrs.len()).map(Attr).collect(),
            Some(old) => self.attrs.changed_since(old),
        };
        if changed.is_empty() && self.sent_attrs.is_some() {
            return Vec::new();
        }
        let out: Vec<Attr> = changed
            .into_iter()
            .filter(|a| c.attrs.defs[a.0].client_syncable)
            .collect();
        self.sent_attrs = Some(self.attrs.clone());
        out
    }

    /// `ServerPlayer.doTick` health check: health, food, saturation==0 changed.
    pub fn health_changed(&mut self) -> bool {
        let now = (self.health, self.food, self.saturation == 0.0);
        if self.sent_health != Some(now) {
            self.sent_health = Some(now);
            true
        } else {
            false
        }
    }

    pub fn force_health_resend(&mut self) {
        self.sent_health = None;
        self.sent_attrs = None;
    }

    /// `FoodData.tick` (difficulty normal). Returns damage to deal by starvation.
    pub fn tick_food(&mut self, a: &Attrs, natural_regen: bool) -> Option<f32> {
        if self.exhaustion > 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1).max(0);
            }
        }
        let hurt = self.health > 0.0 && self.health < self.max_health(a);
        if natural_regen && self.saturation > 0.0 && hurt && self.food >= 20 {
            self.food_timer += 1;
            if self.food_timer >= 10 {
                let m = self.saturation.min(6.0);
                self.heal(m / 6.0, a);
                self.add_exhaustion(m);
                self.food_timer = 0;
            }
        } else if natural_regen && self.food >= 18 && hurt {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                self.heal(1.0, a);
                self.add_exhaustion(6.0);
                self.food_timer = 0;
            }
        } else if self.food <= 0 {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                self.food_timer = 0;
                if self.health > 1.0 {
                    return Some(1.0);
                }
            }
        } else {
            self.food_timer = 0;
        }
        None
    }

    /// One server travel step (`aiStep` thresholds + `travelInAir`/`travelInFluid` without
    /// input) from the client's last position. Updates the velocity and `collided_below`.
    pub fn travel(
        &mut self,
        pos: [f64; 3],
        input: TravelInput,
        a: &Attrs,
        world: &World,
        blocks: &BlockTable,
    ) {
        let TravelInput {
            sneaking,
            sprinting,
            fall_flying,
            ..
        } = input;
        let mut v = self.velocity;
        if v[0] * v[0] + v[2] * v[2] < 9.0E-6 {
            v[0] = 0.0;
            v[2] = 0.0;
        }
        if v[1].abs() < 0.003 {
            v[1] = 0.0;
        }
        let height = if sneaking { 1.5 } else { 1.8 };
        let bb = physics::entity_box(pos, 0.6, height);
        let contact = physics::apply_fluid_current_contact(world, blocks, bb, true, &mut v);
        let base_gravity = self.attrs.value(a.gravity);
        // `LivingEntity.getEffectiveGravity`: Slow Falling caps gravity while not rising.
        let effective_gravity = |vy: f64| {
            if input.slow_falling && vy <= 0.0 {
                base_gravity.min(0.01)
            } else {
                base_gravity
            }
        };
        let is_falling = v[1] <= 0.0;
        let gravity = effective_gravity(v[1]);
        // `handleRelativeFrictionAndCalculateMovement` -> `handleOnClimbable` runs on the
        // pre-move velocity only in the air branch; the fluid branch applies its ladder lift
        // after `move`.
        if !contact.water && !contact.lava && physics::on_climbable(world, blocks, pos, fall_flying) {
            self.fall_distance = 0.0;
            let feet = world.block(
                pos[0].floor() as i32,
                pos[1].floor() as i32,
                pos[2].floor() as i32,
            );
            let scaffolding = blocks.block_of(feet).name == "minecraft:scaffolding";
            v[0] = v[0].clamp(-0.15, 0.15);
            v[2] = v[2].clamp(-0.15, 0.15);
            v[1] = v[1].max(-0.15);
            if v[1] < 0.0 && !scaffolding && sneaking {
                v[1] = 0.0;
            }
        }
        let mv = physics::collide(world, blocks, bb, v);
        let vertical = (mv[1] - v[1]).abs() > 1.0E-7;
        self.collided_below = vertical && v[1] < 0.0;
        self.horizontal_collision = (mv[0] - v[0]).abs() > 1.0E-7 || (mv[2] - v[2]).abs() > 1.0E-7;
        let mut after = mv;
        if vertical {
            after[1] = 0.0;
        }
        let to = [pos[0] + mv[0], pos[1] + mv[1], pos[2] + mv[2]];
        // The post-move `onClimbable()` in `travelInWater` and
        // `handleRelativeFrictionAndCalculateMovement` queries the block state at the new position.
        let post_climbable = physics::on_climbable(world, blocks, to, fall_flying);
        if contact.water {
            // `travelInWater` without input, including `getFluidFallingAdjustedMovement`.
            // Water movement efficiency (Depth Strider) and Dolphin's Grace change the
            // horizontal drag; all of it is float arithmetic.
            let mut slow = if sprinting { 0.9_f32 } else { 0.8_f32 };
            let mut water_walker = self.attrs.value(a.water_movement_efficiency) as f32;
            if !input.on_ground {
                water_walker *= 0.5;
            }
            if water_walker > 0.0 {
                slow += (0.54600006_f32 - slow) * water_walker;
            }
            if input.dolphins_grace {
                slow = 0.96;
            }
            let slow = slow as f64;
            let mut ladder = after;
            if self.horizontal_collision && post_climbable {
                ladder[1] = 0.2;
            }
            let movement = [ladder[0] * slow, ladder[1] * 0.8_f32 as f64, ladder[2] * slow];
            self.velocity = fluid_falling_adjusted(gravity, is_falling, sprinting, movement);
        } else if contact.lava {
            // `travelInLava`: shallow lava uses the same falling adjustment as water; deep
            // lava simply scales the movement and then applies gravity. Player eye height
            // is always >= 0.4, so `getFluidJumpThreshold` is 0.4.
            let shallow = fluid_height(world, blocks, bb, true) <= 0.4;
            let mut movement = if shallow {
                let movement = [after[0] * 0.5, after[1] * 0.8, after[2] * 0.5];
                fluid_falling_adjusted(gravity, is_falling, sprinting, movement)
            } else {
                [after[0] * 0.5, after[1] * 0.5, after[2] * 0.5]
            };
            if gravity != 0.0 {
                movement[1] -= gravity / 4.0;
            }
            self.velocity = movement;
        } else {
            // `(horizontalCollision || jumping) && onClimbable()` lifts the returned movement
            // to 0.2; the server has no jump input, so only a horizontal collision applies.
            if self.horizontal_collision && post_climbable {
                after[1] = 0.2;
            }
            let friction = if self.collided_below {
                let below = world.block(
                    pos[0].floor() as i32,
                    (pos[1] - 0.500001).floor() as i32,
                    pos[2].floor() as i32,
                );
                blocks.block_of(below).friction as f64 * 0.91
            } else {
                0.91
            };
            // `travelInAir`: Levitation replaces gravity.
            let y = match input.levitation {
                Some(amp) => after[1] + (0.05 * (amp as f64 + 1.0) - after[1]) * 0.2,
                None => after[1] - effective_gravity(after[1]),
            } * 0.98;
            self.velocity = [after[0] * friction, y, after[2] * friction];
        }
    }

    /// Server travel while fall flying; returns fly-into-wall damage after clipping.
    pub fn travel_gliding(
        &mut self,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        gravity: f64,
        world: &World,
        blocks: &BlockTable,
    ) -> f32 {
        let old_speed = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
        let velocity = physics::gliding_velocity(self.velocity, yaw, pitch, gravity);
        let movement = physics::collide(world, blocks, physics::entity_box(pos, 0.6, 0.6), velocity);
        self.collided_below = movement[1] != velocity[1] && velocity[1] < 0.0;
        self.horizontal_collision = movement[0] != velocity[0] || movement[2] != velocity[2];
        self.velocity = std::array::from_fn(|axis| {
            if movement[axis] != velocity[axis] {
                0.0
            } else {
                velocity[axis]
            }
        });
        if movement[0] != velocity[0] || movement[2] != velocity[2] {
            let new_speed =
                (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
            ((old_speed - new_speed) * 10.0 - 3.0).max(0.0) as f32
        } else {
            0.0
        }
    }

    /// `Player.setIgnoreFallDamageFromCurrentImpulse`: grants 40 ticks of post-impulse grace.
    pub fn set_ignore_fall_damage_from_current_impulse(&mut self, ignore: bool) {
        self.ignore_fall_damage_from_current_impulse = ignore;
        if ignore {
            self.impulse_reset_grace = self.impulse_reset_grace.max(40);
        } else {
            self.impulse_reset_grace = 0;
        }
    }

    pub fn tick_impulse_grace(&mut self) {
        if self.impulse_reset_grace > 0 {
            self.impulse_reset_grace -= 1;
        }
    }

    pub fn reset_impulse_context(&mut self) {
        self.impulse_reset_grace = 0;
        self.current_impulse_impact_pos = None;
        self.ignore_fall_damage_from_current_impulse = false;
    }

    pub fn try_reset_impulse_context(&mut self) {
        if self.impulse_reset_grace == 0 {
            self.reset_impulse_context();
        }
    }

    /// `Entity.checkFallDamage` from a client move: returns the fall distance to turn into
    /// damage when the player lands.
    pub fn check_fall(&mut self, dy: f64, on_ground: bool, in_water: bool) -> Option<f64> {
        if in_water {
            self.fall_distance = 0.0;
            self.reset_impulse_context();
            return None;
        }
        if on_ground {
            let d = self.fall_distance;
            self.fall_distance = 0.0;
            if d > 0.0 {
                Some(d)
            } else {
                self.try_reset_impulse_context();
                None
            }
        } else {
            if dy < 0.0 {
                self.fall_distance -= dy;
            }
            None
        }
    }
}

/// `LivingEntity.getFluidFallingAdjustedMovement`: gravity is applied in 1/16 steps while
/// sinking, with the small terminal velocity snap near 0.005. Sprinting skips the adjustment.
fn fluid_falling_adjusted(gravity: f64, is_falling: bool, sprinting: bool, movement: [f64; 3]) -> [f64; 3] {
    if gravity == 0.0 || sprinting {
        return movement;
    }
    let y =
        if is_falling && (movement[1] - 0.005).abs() >= 0.003 && (movement[1] - gravity / 16.0).abs() < 0.003
        {
            -0.003
        } else {
            movement[1] - gravity / 16.0
        };
    [movement[0], y, movement[2]]
}

/// `Entity.getFluidHeight(TagKey)`: the highest fluid surface touched by the deflated box,
/// measured from the box's minimum Y. Mirrors the sampling in `apply_fluid_current_contact`.
fn fluid_height(world: &World, blocks: &BlockTable, entity_box: physics::Aabb, lava: bool) -> f64 {
    let area = physics::inflate(entity_box, -0.001, -0.001, -0.001);
    let lo = [
        area[0].floor() as i32,
        area[1].floor() as i32,
        area[2].floor() as i32,
    ];
    let hi = [
        area[3].ceil() as i32 - 1,
        area[4].ceil() as i32 - 1,
        area[5].ceil() as i32 - 1,
    ];
    let mut height = 0.0f64;
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let Some(fluid) = blocks.info(world.block(x, y, z)).fluid else {
                    continue;
                };
                if fluid.lava != lava {
                    continue;
                }
                let stacked = blocks
                    .info(world.block(x, y + 1, z))
                    .fluid
                    .is_some_and(|other| other.lava == fluid.lava);
                let top = y as f64 + if stacked { 1.0 } else { fluid.height as f64 };
                if top < area[1] {
                    continue;
                }
                height = height.max(top - area[1]);
            }
        }
    }
    height
}

pub fn slot_name(s: Slot) -> &'static str {
    match s {
        Slot::Mainhand => "mainhand",
        Slot::Offhand => "offhand",
        Slot::Feet => "feet",
        Slot::Legs => "legs",
        Slot::Chest => "chest",
        Slot::Head => "head",
        Slot::Body => "body",
        Slot::Saddle => "saddle",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounded_velocity_settles_at_minus_0_0784() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let blocks = BlockTable::load(&dir).unwrap();
        let a = Attrs::new(&c);
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        for x in -2..=2 {
            for z in -2..=2 {
                world.set_block(x, 63, z, stone, &blocks);
            }
        }
        let mut l = Living::new(&c);
        for _ in 0..5 {
            l.travel([0.5, 64.0, 0.5], TravelInput::default(), &a, &world, &blocks);
        }
        assert!((l.velocity[1] + 0.0784).abs() < 1e-9, "{:?}", l.velocity);
        // Knockback on the ground: min(0.4, vy / 2 + 0.4) = 0.3608.
        assert!(((l.velocity[1] / 2.0 + 0.4f64).min(0.4) - 0.3608).abs() < 1e-9);
        // In the air the velocity keeps falling.
        let mut air = Living::new(&c);
        air.travel([0.5, 70.0, 0.5], TravelInput::default(), &a, &world, &blocks);
        air.travel([0.5, 70.0, 0.5], TravelInput::default(), &a, &world, &blocks);
        assert!(air.velocity[1] < -0.15);
    }

    #[test]
    fn sword_attributes_follow_the_hand() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let a = Attrs::new(&c);
        let mut inv = Inventory::default();
        inv.items[0] = ItemStack::new(items.get("diamond_sword").unwrap(), 1);
        inv.items[38] = ItemStack::new(items.get("diamond_chestplate").unwrap(), 1)
            .with(Comp::Enchantments(vec![("minecraft:protection".into(), 4)]));
        let mut l = Living::new(&c);
        assert!(l.refresh_equipment(&inv, &c));
        assert_eq!(l.attrs.value(a.attack_damage), 7.0);
        assert!((l.attrs.value(a.attack_speed) - 1.6).abs() < 1e-6);
        assert_eq!(l.attrs.value(a.armor), 8.0);
        assert!((l.attack_delay(&a) - 12.5).abs() < 1e-4);
        inv.selected = 1;
        assert!(l.refresh_equipment(&inv, &c));
        assert_eq!(l.attrs.value(a.attack_damage), 1.0);
        assert!(!l.refresh_equipment(&inv, &c), "no change, no work");
    }

    #[test]
    fn equipment_refresh_ignores_unrelated_slots_and_matches_values() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let mut inv = Inventory::default();
        inv.items[36] = ItemStack::new(items.get("diamond_boots").unwrap(), 1);
        inv.items[38] = ItemStack::new(items.get("diamond_chestplate").unwrap(), 1);
        inv.items[1] = ItemStack::new(items.get("stone").unwrap(), 4);
        let mut l = Living::new(&c);
        assert!(l.refresh_equipment(&inv, &c));
        let values =
            |l: &Living| -> Vec<f64> { (0..c.attrs.len()).map(|i| l.attrs.value(Attr(i))).collect() };
        let before = values(&l);
        inv.items[1] = ItemStack::new(items.get("stone").unwrap(), 12);
        assert!(!l.refresh_equipment(&inv, &c));
        assert_eq!(values(&l), before);
        inv.items[36] = ItemStack::new(items.get("diamond_leggings").unwrap(), 1);
        assert!(l.refresh_equipment(&inv, &c));
        assert_ne!(values(&l), before);
    }

    #[test]
    fn attribute_changes_sends_base_only_attributes_after_join_and_respawn() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let a = Attrs::new(&c);
        assert!(c.attrs.defs[a.max_health.0].client_syncable);
        let syncable: Vec<Attr> = (0..c.attrs.len())
            .map(Attr)
            .filter(|a| c.attrs.defs[a.0].client_syncable)
            .collect();
        let mut l = Living::new(&c);
        // Base values without any item modifiers must still be sent on first sync.
        l.attrs.set_base(a.max_health, 30.0);
        assert_eq!(l.attribute_changes(&c), syncable);
        assert!(l.attribute_changes(&c).is_empty());
        l.attrs.set_base(a.max_health, 32.0);
        assert_eq!(l.attribute_changes(&c), vec![a.max_health]);
        assert!(l.attribute_changes(&c).is_empty());
        // `force_health_resend` (join/respawn) also resends base values.
        l.force_health_resend();
        assert_eq!(l.attribute_changes(&c), syncable);
        assert!(l.attribute_changes(&c).is_empty());
    }

    #[test]
    fn travel_fluid_branch_follows_box_contact_instead_of_feet_block() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let blocks = BlockTable::load(&dir).unwrap();
        let a = Attrs::new(&c);
        let gravity = Living::new(&c).attrs.value(a.gravity);
        let water = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        let lava = blocks
            .state("minecraft:lava", &[("level".into(), "0".into())])
            .unwrap();

        // Feet block is water, but the box is entirely above the surface: air branch.
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        world.set_block(8, 64, 8, water, &blocks);
        let mut above = Living::new(&c);
        above.travel([8.5, 64.9, 8.5], TravelInput::default(), &a, &world, &blocks);
        assert!(
            (above.velocity[1] + gravity * 0.98).abs() < 1e-12,
            "{:?}",
            above.velocity
        );

        // Feet block is air, but the entity box overlaps the neighbouring water column.
        world.set_block(9, 64, 8, water, &blocks);
        let mut edge = Living::new(&c);
        edge.travel([8.71, 64.4, 8.5], TravelInput::default(), &a, &world, &blocks);
        assert!(
            (edge.velocity[1] + gravity / 16.0).abs() < 1e-12,
            "{:?}",
            edge.velocity
        );

        // Lava edge contact: the box is deep in lava (height > 0.4), so movement scales by
        // 0.5 and gravity / 4 is added.
        let mut lava_world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        lava_world.set_block(9, 64, 8, lava, &blocks);
        let mut lava_edge = Living::new(&c);
        lava_edge.velocity = [0.2, 0.0, 0.0];
        lava_edge.travel(
            [8.71, 64.4, 8.5],
            TravelInput::default(),
            &a,
            &lava_world,
            &blocks,
        );
        assert!(
            (lava_edge.velocity[0] - 0.1).abs() < 1e-12,
            "{:?}",
            lava_edge.velocity
        );
        assert!(
            (lava_edge.velocity[1] + gravity / 4.0).abs() < 1e-12,
            "{:?}",
            lava_edge.velocity
        );

        // Shallow lava (fluid height <= 0.4) uses y * 0.8, the falling adjustment and then
        // the gravity / 4 term; x/z still scale by 0.5.
        let mut shallow = Living::new(&c);
        shallow.velocity = [0.2, 0.0, 0.0];
        shallow.travel(
            [8.71, 64.6, 8.5],
            TravelInput::default(),
            &a,
            &lava_world,
            &blocks,
        );
        assert!(
            (shallow.velocity[0] - 0.1).abs() < 1e-12,
            "{:?}",
            shallow.velocity
        );
        assert!(
            (shallow.velocity[1] + gravity / 16.0 + gravity / 4.0).abs() < 1e-12,
            "{:?}",
            shallow.velocity
        );

        // Touching both water and lava takes the water branch (isInWater first).
        let mut mixed = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        mixed.set_block(8, 64, 8, water, &blocks);
        mixed.set_block(9, 64, 8, lava, &blocks);
        let mut both = Living::new(&c);
        both.velocity = [0.2, 0.0, 0.0];
        both.travel([8.71, 64.4, 8.5], TravelInput::default(), &a, &mixed, &blocks);
        // `getWaterSlowDown()` is the float 0.8F.
        assert!(
            (both.velocity[0] - 0.2 * 0.8_f32 as f64).abs() < 1e-12,
            "{:?}",
            both.velocity
        );
    }

    #[test]
    fn water_travel_uses_movement_efficiency_and_dolphins_grace() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let blocks = BlockTable::load(&dir).unwrap();
        let a = Attrs::new(&c);
        let water = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        for y in 64..=66 {
            for x in 7..=9 {
                for z in 7..=9 {
                    world.set_block(x, y, z, water, &blocks);
                }
            }
        }
        let step = |efficiency: f64, input: TravelInput| {
            let mut l = Living::new(&c);
            l.attrs.set_base(a.water_movement_efficiency, efficiency);
            l.velocity = [0.2, 0.0, 0.0];
            l.travel([8.5, 64.4, 8.5], input, &a, &world, &blocks);
            l.velocity[0]
        };
        let near = |got: f64, slow: f32| {
            assert!(
                (got - 0.2 * slow as f64).abs() < 1e-12,
                "{got} is not 0.2 * {slow}"
            );
        };
        let grounded = TravelInput {
            on_ground: true,
            ..Default::default()
        };
        near(step(0.0, grounded), 0.8);
        // Depth Strider III on the ground drags like land; swimming gets half of it.
        near(step(1.0, grounded), 0.8 + (0.54600006 - 0.8));
        near(step(1.0, TravelInput::default()), 0.8 + (0.54600006 - 0.8) * 0.5);
        // Dolphin's Grace overrides both.
        let grace = TravelInput {
            dolphins_grace: true,
            ..grounded
        };
        near(step(1.0, grace), 0.96);
    }

    #[test]
    fn air_travel_follows_slow_falling_and_levitation() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let blocks = BlockTable::load(&dir).unwrap();
        let a = Attrs::new(&c);
        let world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let settle = |input: TravelInput| {
            let mut l = Living::new(&c);
            for _ in 0..200 {
                l.travel([0.5, 100.0, 0.5], input, &a, &world, &blocks);
            }
            l.velocity[1]
        };
        // Terminal velocities: -0.01 * 0.98 / 0.02 and a steady climb. Without the effects the
        // stored velocity (sent back with every hit) ran away to -3.8.
        let slow = settle(TravelInput {
            slow_falling: true,
            ..Default::default()
        });
        assert!((-0.5..-0.4).contains(&slow), "{slow}");
        let up = settle(TravelInput {
            levitation: Some(1),
            ..Default::default()
        });
        assert!(up > 0.05 && up < 0.1, "{up}");
    }

    #[test]
    fn vines_do_not_catch_a_fall_flying_player() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&dir).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let vine = blocks
            .state("minecraft:vine", &[("north".into(), "true".into())])
            .unwrap();
        let ladder = blocks
            .state("minecraft:ladder", &[("facing".into(), "south".into())])
            .unwrap();
        world.set_block(0, 70, 0, vine, &blocks);
        world.set_block(1, 70, 0, ladder, &blocks);
        assert!(physics::on_climbable(&world, &blocks, [0.5, 70.0, 0.5], false));
        assert!(!physics::on_climbable(&world, &blocks, [0.5, 70.0, 0.5], true));
        assert!(physics::on_climbable(&world, &blocks, [1.5, 70.0, 0.5], true));
    }

    #[test]
    fn travel_handles_climbable_clamp_sneak_and_ladder_lift() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&dir).unwrap();
        let c = CombatData::load(&dir, &items).unwrap();
        let blocks = BlockTable::load(&dir).unwrap();
        let a = Attrs::new(&c);
        let gravity = Living::new(&c).attrs.value(a.gravity);
        let ladder = blocks
            .state("minecraft:ladder", &[("facing".to_string(), "south".to_string())])
            .unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();

        // `handleOnClimbable` clamps the pre-move air velocity to +-0.15 and resets fall distance.
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        world.set_block(0, 70, 0, ladder, &blocks);
        let mut l = Living::new(&c);
        l.velocity = [0.3, -0.5, 0.3];
        l.fall_distance = 8.0;
        l.travel([0.5, 70.0, 0.5], TravelInput::default(), &a, &world, &blocks);
        assert!((l.velocity[0] - 0.15 * 0.91).abs() < 1e-12, "{:?}", l.velocity);
        assert!((l.velocity[2] - 0.15 * 0.91).abs() < 1e-12, "{:?}", l.velocity);
        assert!(
            (l.velocity[1] - (-0.15 - gravity) * 0.98).abs() < 1e-12,
            "{:?}",
            l.velocity
        );
        assert_eq!(l.fall_distance, 0.0);

        // Sneaking suppresses downward movement on a ladder (scaffolding is exempt).
        let mut l = Living::new(&c);
        l.velocity = [0.0, -0.5, 0.0];
        let sneaking = TravelInput {
            sneaking: true,
            ..Default::default()
        };
        l.travel([0.5, 70.0, 0.5], sneaking, &a, &world, &blocks);
        assert!(
            (l.velocity[1] - (-gravity * 0.98)).abs() < 1e-12,
            "{:?}",
            l.velocity
        );

        // The post-move `onClimbable()` lift sets the returned movement.y to 0.2 after a
        // horizontal collision while the box is still inside the ladder cell.
        let mut walled = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        walled.set_block(0, 65, 0, ladder, &blocks);
        walled.set_block(1, 65, 0, stone, &blocks);
        let mut l = Living::new(&c);
        l.velocity = [0.1, 0.0, 0.0];
        l.travel([0.7, 65.0, 0.5], TravelInput::default(), &a, &walled, &blocks);
        assert!(l.horizontal_collision);
        assert_eq!(l.velocity[0], 0.0);
        assert!(
            (l.velocity[1] - ((0.2 - gravity) * 0.98)).abs() < 1e-12,
            "{:?}",
            l.velocity
        );
    }
}
