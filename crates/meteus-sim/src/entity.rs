//! Non-player entities of an instance. P3 has item entities (`ItemEntity`); the other
//! vanilla entities join with the P4 crates.

use crate::item::ItemStack;
use crate::physics::{self, Aabb};
use crate::tracker::EntityTracker;
use mc_data::blocks::BlockTable;
use mc_data::items::ItemTable;
use mc_world::chunk::World;
use std::collections::HashSet;
use uuid::Uuid;

/// `ItemEntity` constants.
pub const ITEM_WIDTH: f64 = 0.25;
pub const ITEM_HEIGHT: f64 = 0.25;
/// Ticks until an item despawns (`entity-despawn-ranges`/item despawn rate: 6000).
pub const ITEM_LIFETIME: i32 = 6000;
/// `pickupDelay` value meaning "never".
pub const INFINITE_PICKUP_DELAY: i32 = 32767;
/// Tracking range of items (Spigot `entity-tracking-range.misc`).
pub const ITEM_TRACKING_RANGE: i32 = 96;

pub struct ItemEntity {
    pub id: i32,
    pub uuid: Uuid,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub on_ground: bool,
    pub stack: ItemStack,
    pub pickup_delay: i32,
    pub age: i32,
    /// Only this player may pick it up.
    pub target: Option<Uuid>,
    /// Generator drops in BedWars never merge.
    pub can_merge: bool,
    pub tick_count: i32,
    pub removed: bool,
    pub tracker: EntityTracker,
    pub seen_by: HashSet<Uuid>,
    pub data_dirty: bool,
    /// Block position changed this tick (merges every 2 ticks instead of 40).
    pub moved_block: bool,
    /// `ItemEntity.health`: explosions and fire destroy the item at 0.
    pub health: i32,
}

impl ItemEntity {
    pub fn new(id: i32, uuid: Uuid, pos: [f64; 3], vel: [f64; 3], stack: ItemStack) -> Self {
        Self {
            id,
            uuid,
            pos,
            vel,
            on_ground: false,
            stack,
            pickup_delay: 0,
            age: 0,
            target: None,
            can_merge: true,
            tick_count: 0,
            removed: false,
            tracker: EntityTracker::new(20, pos, 0.0, 0.0, 0.0, false).tracking_delta(vel),
            seen_by: HashSet::new(),
            data_dirty: false,
            moved_block: false,
            health: 5,
        }
    }

    pub fn bounding_box(&self) -> Aabb {
        physics::entity_box(self.pos, ITEM_WIDTH, ITEM_HEIGHT)
    }

    /// `ItemEntity.isMergable`.
    pub fn mergeable(&self, t: &ItemTable) -> bool {
        !self.removed
            && self.can_merge
            && self.pickup_delay != INFINITE_PICKUP_DELAY
            && self.age != -32768
            && self.age < ITEM_LIFETIME
            && self.stack.count < self.stack.max_stack_size(t)
    }

    /// `ItemEntity.tick` (movement, ageing); merging and pickup are done by the instance.
    pub fn tick(&mut self, world: &World, blocks: &BlockTable) {
        if self.pickup_delay > 0 && self.pickup_delay != INFINITE_PICKUP_DELAY {
            self.pickup_delay -= 1;
        }
        let old = self.pos;
        let contact =
            physics::apply_fluid_current_contact(world, blocks, self.bounding_box(), false, &mut self.vel);
        if contact.water {
            // setUnderwaterMovement
            self.vel = [
                self.vel[0] * 0.99,
                self.vel[1] + if self.vel[1] < 0.06 { 5.0E-4 } else { 0.0 },
                self.vel[2] * 0.99,
            ];
        } else if contact.lava {
            // setUnderLavaMovement
            self.vel = [
                self.vel[0] * 0.95,
                self.vel[1] + if self.vel[1] < 0.06 { 5.0E-4 } else { 0.0 },
                self.vel[2] * 0.95,
            ];
        } else {
            self.vel[1] -= 0.04;
        }
        let horizontal = self.vel[0] * self.vel[0] + self.vel[2] * self.vel[2];
        if !self.on_ground || horizontal > 1.0E-5 || (self.tick_count + self.id).rem_euclid(4) == 0 {
            let want = self.vel;
            let mv = physics::collide(world, blocks, self.bounding_box(), want);
            self.pos = [self.pos[0] + mv[0], self.pos[1] + mv[1], self.pos[2] + mv[2]];
            let vertical = (mv[1] - want[1]).abs() > 1.0E-7;
            self.on_ground = vertical && want[1] < 0.0;
            if (mv[0] - want[0]).abs() > 1.0E-7 {
                self.vel[0] = 0.0;
            }
            if (mv[2] - want[2]).abs() > 1.0E-7 {
                self.vel[2] = 0.0;
            }
            if vertical {
                self.vel[1] = 0.0;
            }
            let mut f = 0.98;
            if self.on_ground {
                let below = world.block(
                    self.pos[0].floor() as i32,
                    (self.pos[1] - 0.500001).floor() as i32,
                    self.pos[2].floor() as i32,
                );
                f = blocks.block_of(below).friction as f64 * 0.98;
            }
            self.vel = [self.vel[0] * f, self.vel[1] * 0.98, self.vel[2] * f];
            if self.on_ground && self.vel[1] < 0.0 {
                self.vel[1] *= -0.5;
            }
        }
        self.moved_block = (0..3).any(|k| old[k].floor() != self.pos[k].floor());
        if self.age != -32768 {
            self.age += 1;
        }
        self.tick_count += 1;
        // Despawn, and `Entity.checkBelowWorld` (64 blocks under the world).
        if self.age >= ITEM_LIFETIME || self.pos[1] < world.dim.min_y() as f64 - 64.0 {
            self.removed = true;
        }
    }
}

/// `ItemEntity.merge(destination, origin, max)`: moves what fits from `origin` to `dest`.
pub fn merge_stacks(dest: &mut ItemStack, origin: &mut ItemStack, t: &ItemTable) {
    let max = dest.max_stack_size(t).min(64);
    let n = (max - dest.count).min(origin.count);
    if n > 0 {
        dest.grow(n);
        origin.shrink(n);
    }
}

/// `ItemEntity.areMergable`.
pub fn stacks_mergeable(dest: &ItemStack, origin: &ItemStack, t: &ItemTable) -> bool {
    origin.count + dest.count <= origin.max_stack_size(t) && dest.same_item_same_components(origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick_item(world: &World, blocks: &BlockTable, pos: [f64; 3], vel: [f64; 3]) -> [f64; 3] {
        let mut e = ItemEntity::new(1, Uuid::from_u128(1), pos, vel, ItemStack::EMPTY);
        e.on_ground = true;
        e.tick_count = 0;
        // (tick_count + id) % 4 != 0 and no horizontal motion skips the move/friction block.
        e.tick(world, blocks);
        e.vel
    }

    #[test]
    fn item_fluid_movement_uses_box_contact_not_the_feet_block() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let water = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        let lava = blocks
            .state("minecraft:lava", &[("level".into(), "0".into())])
            .unwrap();

        // Feet block x=8 is air; the item box overlaps the water column at x=9.
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        world.set_block(9, 64, 8, water, &blocks);
        let edge = tick_item(&world, &blocks, [8.95, 64.4, 8.5], [0.002, -0.5, 0.0]);
        assert!((edge[0] - 0.002 * 0.99).abs() < 1e-12, "{edge:?}");
        assert!((edge[1] + 0.4995).abs() < 1e-12, "{edge:?}");

        // Just below the surface inside the feet block: still touching water (old code's
        // extra -0.1 margin treated this as air).
        let mut inside = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        inside.set_block(8, 64, 8, water, &blocks);
        let deep = tick_item(&inside, &blocks, [8.5, 64.8, 8.5], [0.002, -0.5, 0.0]);
        assert!((deep[0] - 0.002 * 0.99).abs() < 1e-12, "{deep:?}");
        assert!((deep[1] + 0.4995).abs() < 1e-12, "{deep:?}");
        // Above the surface: no contact, so plain gravity applies.
        let above = tick_item(&inside, &blocks, [8.5, 64.9, 8.5], [0.002, -0.5, 0.0]);
        assert!((above[0] - 0.002).abs() < 1e-12, "{above:?}");
        assert!((above[1] + 0.54).abs() < 1e-12, "{above:?}");

        // Lava edge contact uses lava drag (0.95) instead of gravity.
        let mut lava_world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        lava_world.set_block(9, 64, 8, lava, &blocks);
        let lava_edge = tick_item(&lava_world, &blocks, [8.95, 64.4, 8.5], [0.002, -0.5, 0.0]);
        assert!((lava_edge[0] - 0.002 * 0.95).abs() < 1e-12, "{lava_edge:?}");
        assert!((lava_edge[1] + 0.4995).abs() < 1e-12, "{lava_edge:?}");
    }
}
