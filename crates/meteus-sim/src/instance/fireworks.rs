//! FireworkRocketEntity flight, collision and Paper's cancellable radial explosion.
use super::{Instance, projectiles::Kind};
use crate::hooks as hk;
use crate::item::{Comp, CompKind, ItemStack};
use crate::menu::OFFHAND;
use crate::physics;
use mc_proto::packets::combat::EntityEvent;
use mc_proto::packets::inventory::UseItemOn;

impl Instance {
    pub(super) fn use_boost_rocket(&mut self, i: usize, hand: i32) -> bool {
        let p = &self.players[i];
        let slot = if hand == 1 { OFFHAND } else { p.inventory.selected };
        let item = p.inventory.items[slot].clone();
        if item.is_empty() || self.globals.items.info(item.item).name != "minecraft:firework_rocket" {
            return false;
        }
        if !p.gliding() || p.living.dead || p.game_mode == 3 {
            return true;
        }
        let (player, pos) = (p.uuid(), p.pos);
        let velocity = [
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
            0.05,
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
        ];
        let mut kind = self.firework_kind(&item, false);
        if let Kind::Firework { attached, .. } = &mut kind {
            *attached = Some(player);
        }
        let k = self.spawn_projectile(i, kind, pos, velocity);
        self.projectiles[k].yaw = 0.0;
        self.projectiles[k].pitch = 0.0;
        let mut event = hk::ElytraBoost {
            player,
            projectile: self.projectiles[k].id,
            hand,
            item: item.clone(),
            consume: true,
            cancelled: false,
        };
        self.fire(&mut event);
        if event.cancelled || self.index(player).is_none() || !self.add_projectile(k) {
            self.projectiles[k].removed = true;
            if let Some(i) = self.index(player) {
                self.force_held_slot(i);
            }
            return true;
        }
        let Some(i) = self.index(player) else {
            return true;
        };
        if event.consume && self.players[i].game_mode != 1 {
            if self.players[i].inventory.items[slot].same_item_same_components(&item) {
                self.players[i].inventory.items[slot].shrink(1);
            }
        } else {
            self.force_held_slot(i);
        }
        true
    }

    /// `FireworkRocketItem.useOn`: the item launch event precedes entity tracking
    /// and consumption. The rocket retains the complete source stack data.
    pub(super) fn use_firework_on(&mut self, i: usize, use_on: &UseItemOn) -> bool {
        let p = &self.players[i];
        let slot = if use_on.hand == 1 {
            OFFHAND
        } else {
            p.inventory.selected
        };
        let item = p.inventory.items[slot].clone();
        if item.is_empty() || self.globals.items.info(item.item).name != "minecraft:firework_rocket" {
            return false;
        }
        if p.gliding() {
            return false;
        }
        if self.restricted(i) || p.pending_teleport.is_some() {
            return true;
        }
        let player = p.uuid();
        const NORMALS: [[f64; 3]; 6] = [
            [0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ];
        let block = [use_on.pos.x, use_on.pos.y, use_on.pos.z];
        let normal = NORMALS[use_on.face.clamp(0, 5) as usize];
        let pos =
            std::array::from_fn(|axis| block[axis] as f64 + use_on.cursor[axis] as f64 + normal[axis] * 0.15);
        let velocity = [
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
            0.05,
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
        ];
        let kind = self.firework_kind(&item, false);
        let k = self.spawn_projectile(i, kind, pos, velocity);
        // The constructor leaves rotation at zero until the first entity tick.
        self.projectiles[k].yaw = 0.0;
        self.projectiles[k].pitch = 0.0;
        let Some(consume) = self.player_launch_hook(i, k, use_on.hand, &item) else {
            return true;
        };
        let Some(i) = self.index(player) else {
            return true;
        };
        if consume && self.players[i].game_mode != 1 {
            // A handler can replace the hand stack; never consume that replacement.
            if self.players[i].inventory.items[slot].same_item_same_components(&item) {
                self.players[i].inventory.items[slot].shrink(1);
            }
        } else {
            self.force_held_slot(i);
        }
        true
    }

    pub(super) fn firework_kind(&mut self, item: &ItemStack, shot_at_angle: bool) -> Kind {
        let flight = match item.get(CompKind::Fireworks) {
            Some(Comp::Fireworks(fireworks)) => Some(fireworks.flight_duration),
            _ => self.globals.items.info(item.item).fireworks_flight_duration,
        };
        Kind::Firework {
            item: item.clone(),
            lifetime: lifetime(flight, self.rng.next_int(6), self.rng.next_int(7)),
            shot_at_angle,
            horizontal_collision: false,
            attached: None,
        }
    }

    /// Spawns a firework rocket at `pos` attributed to `owner`, firing launch hooks and tracking.
    pub fn spawn_firework(&mut self, owner: uuid::Uuid, pos: [f64; 3], item: ItemStack) -> Option<i32> {
        let i = self.index(owner)?;
        let velocity = [
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
            0.05,
            0.002297 * (self.rng.next_f64() - self.rng.next_f64()),
        ];
        let kind = self.firework_kind(&item, false);
        let k = self.spawn_projectile(i, kind, pos, velocity);
        self.projectiles[k].yaw = 0.0;
        self.projectiles[k].pitch = 0.0;
        let id = self.projectiles[k].id;
        if self.add_projectile(k) {
            Some(id)
        } else {
            self.projectiles[k].removed = true;
            None
        }
    }

    pub(super) fn tick_firework(&mut self, k: usize) {
        if let Kind::Firework {
            attached: Some(player),
            ..
        } = self.projectiles[k].kind
        {
            self.tick_attached_firework(k, player);
            return;
        }
        let p = &mut self.projectiles[k];
        let Kind::Firework {
            shot_at_angle,
            horizontal_collision,
            ..
        } = p.kind
        else {
            return;
        };
        p.vel = velocity(p.vel, shot_at_angle, horizontal_collision);
        let from = p.pos;
        let motion = p.vel;
        if !p.left_owner {
            let owner_box = p
                .owner
                .and_then(|owner| self.players.iter().find(|player| player.uuid() == owner))
                .map(|player| physics::entity_box(player.pos, 0.6, player.height()));
            let mut area = p.bounding_box();
            for axis in 0..3 {
                if motion[axis] < 0.0 {
                    area[axis] += motion[axis];
                } else {
                    area[axis + 3] += motion[axis];
                }
            }
            let area = physics::inflate(area, 1.0, 1.0, 1.0);
            p.left_owner = owner_box.is_none_or(|owner| !physics::intersects(&owner, &area));
        }
        let to = std::array::from_fn(|axis| from[axis] + motion[axis]);
        let block_hit = physics::clip_blocks(&self.world, &self.maps.blocks, from, to);
        let target = self.projectile_target(
            &self.projectiles[k],
            from,
            block_hit.map_or(to, |(point, _, _)| point),
        );
        let movement = physics::collide(
            &self.world,
            &self.maps.blocks,
            self.projectiles[k].bounding_box(),
            motion,
        );
        let p = &mut self.projectiles[k];
        p.old_pos = from;
        p.pos = std::array::from_fn(|axis| from[axis] + movement[axis]);
        if let Kind::Firework {
            horizontal_collision, ..
        } = &mut p.kind
        {
            *horizontal_collision = movement[0] != motion[0] || movement[2] != motion[2];
        }
        let horizontal = (motion[0] * motion[0] + motion[2] * motion[2]).sqrt();
        p.yaw = motion[0].atan2(motion[2]).to_degrees() as f32;
        p.pitch = motion[1].atan2(horizontal).to_degrees() as f32;
        if p.pos[1] < self.world.dim.min_y() as f64 - 64.0 {
            p.removed = true;
            return;
        }
        self.finish_firework_tick(k, target.is_some() || block_hit.is_some(), target.is_some());
    }

    fn tick_attached_firework(&mut self, k: usize, player: uuid::Uuid) {
        let old_pos = self.projectiles[k].pos;
        if let Some(i) = self.index(player) {
            let p = &mut self.players[i];
            let mut offset = [0.0; 3];
            let mut boosted = false;
            if p.gliding() {
                let look = mc_types::mth::view_vector(p.yaw, p.pitch);
                p.living.velocity = physics::firework_boost(p.living.velocity, look);
                boosted = true;
                let rocket = |slot: usize| {
                    let stack = &p.inventory.items[slot];
                    !stack.is_empty()
                        && self.globals.items.info(stack.item).name == "minecraft:firework_rocket"
                };
                let off_only = rocket(OFFHAND) && !rocket(p.inventory.selected);
                let right = (p.carry.client_info.main_hand == 1) != off_only;
                offset = mc_types::mth::view_vector(p.yaw + if right { 80.0 } else { -80.0 }, 0.0)
                    .map(|v| v * 0.5);
            }
            self.projectiles[k].pos = std::array::from_fn(|axis| p.pos[axis] + offset[axis]);
            self.projectiles[k].vel = p.living.velocity;
            let vel = p.living.velocity;
            if boosted && !p.living.hurt_marked {
                self.notify_guard_velocity(i, vel);
            }
        }
        let p = &mut self.projectiles[k];
        p.old_pos = old_pos;
        let horizontal = (p.vel[0] * p.vel[0] + p.vel[2] * p.vel[2]).sqrt();
        p.yaw = p.vel[0].atan2(p.vel[2]).to_degrees() as f32;
        p.pitch = p.vel[1].atan2(horizontal).to_degrees() as f32;
        let from = p.pos;
        let to = std::array::from_fn(|axis| from[axis] + p.vel[axis]);
        let block = physics::clip_blocks(&self.world, &self.maps.blocks, from, to);
        let hit = self
            .projectile_target(
                &self.projectiles[k],
                from,
                block.map_or(to, |(point, _, _)| point),
            )
            .is_some();
        self.finish_firework_tick(k, hit || block.is_some(), hit);
    }

    fn finish_firework_tick(&mut self, k: usize, hit: bool, entity_hit: bool) {
        let p = &self.projectiles[k];
        let Kind::Firework {
            ref item, lifetime, ..
        } = p.kind
        else {
            return;
        };
        let has_explosion = explosion_count(item) > 0;
        let expired = p.tick_count > lifetime;
        let first_tick = p.tick_count == 1;
        let pos = p.pos;
        if entity_hit || (hit && has_explosion) {
            self.firework_explode(k);
        }
        if first_tick {
            self.play_sound(pos, "minecraft:entity.firework_rocket.launch", 8, 3.0, 1.0);
        }
        if expired && !self.projectiles[k].removed {
            self.firework_explode(k);
        }
    }

    fn firework_explode(&mut self, k: usize) {
        let p = &self.projectiles[k];
        if p.removed {
            return;
        }
        let Kind::Firework { item, attached, .. } = &p.kind else {
            return;
        };
        let count = explosion_count(item);
        let attached = *attached;
        let (id, owner, origin, pos) = (p.id, p.owner, p.origin, p.pos);
        let mut event = hk::FireworkExplode {
            entity: id,
            owner,
            pos,
            cancelled: false,
        };
        self.fire(&mut event);
        if event.cancelled {
            return;
        }
        self.projectiles[k].removed = true;
        let event = EntityEvent {
            entity_id: id,
            event: 17,
        };
        for viewer in &self.players {
            if self.projectiles[k].seen_by.contains(&viewer.uuid()) {
                viewer.send(&event);
            }
        }
        if count == 0 {
            return;
        }
        if let Some(player) = attached
            && self.can_affect(owner, origin, player, false)
            && let Some(i) = self.index(player)
        {
            let source = self.projectile_source(k, "minecraft:fireworks");
            self.hurt(i, source, 5.0 + count as f32 * 2.0);
        }
        let area = physics::inflate(self.projectiles[k].bounding_box(), 5.0, 5.0, 5.0);
        let players: Vec<_> = self.players.iter().map(|player| player.uuid()).collect();
        for player in players {
            if Some(player) == attached || !self.can_affect(owner, origin, player, false) {
                continue;
            }
            let Some(i) = self.index(player) else { continue };
            let target = &self.players[i];
            if owner.is_some_and(|owner| target.hidden_from.contains(&owner)) {
                continue;
            }
            let height = target.height();
            if !physics::intersects(&area, &physics::entity_box(target.pos, 0.6, height)) {
                continue;
            }
            let d2: f64 = (0..3).map(|axis| (target.pos[axis] - pos[axis]).powi(2)).sum();
            if d2 > 25.0 {
                continue;
            }
            let visible = [0.0, 0.5].into_iter().any(|fraction| {
                physics::clip_blocks(
                    &self.world,
                    &self.maps.blocks,
                    pos,
                    [target.pos[0], target.pos[1] + height * fraction, target.pos[2]],
                )
                .is_none()
            });
            if visible {
                let damage = damage(count, d2.sqrt() as f32);
                let source = self.projectile_source(k, "minecraft:fireworks");
                self.hurt(i, source, damage);
            }
        }
    }
}

fn explosion_count(item: &ItemStack) -> usize {
    match item.get(CompKind::Fireworks) {
        Some(Comp::Fireworks(fireworks)) => fireworks.explosions().len(),
        _ => 0,
    }
}

fn lifetime(flight: Option<u8>, random_six: i32, random_seven: i32) -> i32 {
    10 * (1 + flight.unwrap_or(0) as i32) + random_six + random_seven
}

fn velocity(mut motion: [f64; 3], shot_at_angle: bool, horizontal_collision: bool) -> [f64; 3] {
    if !shot_at_angle {
        let multiplier = if horizontal_collision { 1.0 } else { 1.15 };
        motion[0] *= multiplier;
        motion[2] *= multiplier;
        motion[1] += 0.04;
    }
    motion
}

fn damage(explosions: usize, distance: f32) -> f32 {
    if explosions == 0 || distance > 5.0 {
        return 0.0;
    }
    (5.0 + explosions as f32 * 2.0) * (((5.0 - distance as f64) / 5.0).sqrt() as f32)
}

#[cfg(test)]
mod tests {
    use super::super::combat::test_support;
    use super::*;

    #[test]
    fn attached_firework_glider_boost_reports_guard_velocity() {
        let mut d = test_support::Driver::new();
        let elytra = d.instance.globals.items.get("elytra").unwrap();
        {
            let p = &mut d.instance.players[0];
            p.inventory.items[38] = ItemStack::new(elytra, 1);
            p.on_ground = false;
            p.flying = false;
            p.living.velocity = [0.0, 0.0, 0.0];
        }
        d.instance.start_gliding(0);
        assert!(d.instance.players[0].gliding());
        let rocket = ItemStack::new(d.instance.globals.items.get("firework_rocket").unwrap(), 1);
        let mut kind = d.instance.firework_kind(&rocket, false);
        if let Kind::Firework { attached, .. } = &mut kind {
            *attached = Some(d.player);
        }
        let k = d
            .instance
            .spawn_projectile(0, kind, [0.5, 70.5, 0.5], [0.0, 0.05, 0.0]);
        test_support::take_velocities();

        d.instance.tick_attached_firework(k, d.player);

        let after = d.instance.players[0].living.velocity;
        assert_ne!(after, [0.0, 0.0, 0.0], "the gliding boost changes velocity");
        assert_eq!(
            test_support::take_velocities(),
            vec![(d.player, after)],
            "the attached firework boost is reported to the guard with the final velocity"
        );
    }

    #[test]
    fn lifetime_follows_flight_and_two_independent_random_bounds() {
        assert_eq!(lifetime(None, 0, 0), 10);
        assert_eq!(lifetime(Some(1), 0, 0), 20);
        assert_eq!(lifetime(Some(1), 5, 6), 31);
        assert_eq!(lifetime(Some(3), 5, 6), 51);
        assert_eq!(lifetime(Some(255), 5, 6), 2571);
    }
    #[test]
    fn crossbow_rockets_keep_velocity_while_vertical_rockets_accelerate() {
        assert_eq!(velocity([1.0, 2.0, 3.0], true, false), [1.0, 2.0, 3.0]);
        assert_eq!(
            velocity([1.0, 2.0, 3.0], false, false),
            [1.15, 2.04, 3.4499999999999997]
        );
        assert_eq!(velocity([1.0, 2.0, 3.0], false, true), [1.0, 2.04, 3.0]);
    }
    #[test]
    fn damage_counts_stars_and_falls_with_square_root_of_distance() {
        assert_eq!(damage(0, 0.0), 0.0);
        assert_eq!(damage(1, 0.0), 7.0);
        assert_eq!(damage(2, 0.0), 9.0);
        assert_eq!(damage(1, 3.75), 3.5);
        assert_eq!(damage(1, 5.0), 0.0);
        assert_eq!(damage(1, 5.1), 0.0);
    }
}
