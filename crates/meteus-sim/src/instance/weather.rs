//! Instance weather and `LightningBolt`: strike lifetime, repeated flashes, entity hits,
//! charged creepers and tracking. Natural rain/thunder scheduling is separate world work.

use super::Instance;
use crate::tracker::in_range;
use mc_proto::packets::play::*;
use mc_types::{BlockPos, ChunkPos};
use std::collections::HashSet;
use uuid::Uuid;
use vanilla_combat::DamageSource;

const LIGHTNING_RANGE: i32 = 64;

#[derive(Clone, Debug, Default)]
pub(super) struct Weather {
    pub(super) raining: bool,
    pub(super) thundering: bool,
    pub(super) clear_weather_time: i32,
    pub(super) rain_time: i32,
    pub(super) thunder_time: i32,
    pub(super) rain_level: f32,
    pub(super) o_rain_level: f32,
    pub(super) thunder_level: f32,
    pub(super) o_thunder_level: f32,
}

pub(super) struct Lightning {
    pub(super) id: i32,
    uuid: Uuid,
    pos: [f64; 3],
    life: i32,
    pub(super) flashes: i32,
    hit: HashSet<i32>,
    pub(super) seen_by: HashSet<Uuid>,
    pub(super) removed: bool,
}

impl Instance {
    pub(super) fn weather_packets(&self) -> Vec<GameEvent> {
        let mut packets = Vec::new();
        if self.weather.raining {
            packets.push(GameEvent { event: 1, param: 0.0 });
        }
        packets.push(GameEvent {
            event: 7,
            param: self.weather.rain_level,
        });
        packets.push(GameEvent {
            event: 8,
            param: self.weather.thunder_level,
        });
        packets
    }

    /// Sets this instance's rain/thunder state and immediately synchronizes every client.
    pub fn set_weather(&mut self, raining: bool, thundering: bool) {
        let was_raining = self.weather.raining;
        self.weather.raining = raining;
        self.weather.thundering = thundering;
        self.weather.rain_level = if raining { 1.0 } else { 0.0 };
        self.weather.o_rain_level = self.weather.rain_level;
        self.weather.thunder_level = if thundering { 1.0 } else { 0.0 };
        self.weather.o_thunder_level = self.weather.thunder_level;
        for player in &self.players {
            if was_raining != raining {
                player.send(&GameEvent {
                    event: if raining { 1 } else { 2 },
                    param: 0.0,
                });
            }
            for event in self.weather_packets() {
                player.send(&event);
            }
        }
    }

    /// `ServerLevel.advanceWeatherCycle`: advances clear/rain/thunder timers and gradually
    /// ramps rain/thunder levels by `0.01` per tick when `rules.do_weather_cycle` is enabled.
    pub(super) fn tick_weather(&mut self) {
        if !self.profile.rules.do_weather_cycle {
            return;
        }
        let was_raining = self.weather.raining;
        if self.weather.clear_weather_time > 0 {
            self.weather.clear_weather_time -= 1;
            self.weather.thunder_time = i32::from(!self.weather.thundering);
            self.weather.rain_time = i32::from(!self.weather.raining);
            self.weather.thundering = false;
            self.weather.raining = false;
        } else {
            if self.weather.thunder_time > 0 {
                self.weather.thunder_time -= 1;
                if self.weather.thunder_time == 0 {
                    self.weather.thundering = !self.weather.thundering;
                }
            } else if self.weather.thundering {
                self.weather.thunder_time = 3600 + self.rng.next_int(15600 - 3600 + 1);
            } else {
                self.weather.thunder_time = 12000 + self.rng.next_int(180000 - 12000 + 1);
            }

            if self.weather.rain_time > 0 {
                self.weather.rain_time -= 1;
                if self.weather.rain_time == 0 {
                    self.weather.raining = !self.weather.raining;
                }
            } else if self.weather.raining {
                self.weather.rain_time = 12000 + self.rng.next_int(24000 - 12000 + 1);
            } else {
                self.weather.rain_time = 12000 + self.rng.next_int(180000 - 12000 + 1);
            }
        }

        let w = &mut self.weather;
        w.o_thunder_level = w.thunder_level;
        w.thunder_level = (w.thunder_level + if w.thundering { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
        w.o_rain_level = w.rain_level;
        w.rain_level = (w.rain_level + if w.raining { 0.01 } else { -0.01 }).clamp(0.0, 1.0);

        let rain_toggled = was_raining != w.raining;
        let rain_changed = (w.rain_level - w.o_rain_level).abs() > f32::EPSILON;
        let thunder_changed = (w.thunder_level - w.o_thunder_level).abs() > f32::EPSILON;
        if !rain_toggled && !rain_changed && !thunder_changed {
            return;
        }
        let raining_now = w.raining;
        let rl = w.rain_level;
        let tl = w.thunder_level;
        for player in &self.players {
            if rain_toggled {
                player.send(&GameEvent {
                    event: if raining_now { 1 } else { 2 },
                    param: 0.0,
                });
            }
            if rain_changed || rain_toggled {
                player.send(&GameEvent { event: 7, param: rl });
            }
            if thunder_changed || rain_toggled {
                player.send(&GameEvent { event: 8, param: tl });
            }
        }
    }

    pub fn weather(&self) -> (bool, bool) {
        (self.weather.raining, self.weather.thundering)
    }

    /// `Level.canSeeSky`: vanilla checks `getBrightness(LightLayer.SKY, pos) >= 15`, so no block
    /// at or above this position may attenuate sky light (`getLightBlock`): water/lava are `1`
    /// and solid blocks `15`, while glass and air are `0` and let the sky through.
    pub fn can_see_sky(&self, pos: [f64; 3]) -> bool {
        let x = pos[0].floor() as i32;
        let y = pos[1].floor() as i32;
        let z = pos[2].floor() as i32;
        let max_y = self.world.dim.min_y() + self.world.dim.height() - 1;
        (y..=max_y).all(|y| self.maps.blocks.info(self.world.block(x, y, z)).light_block == 0)
    }

    fn channeling_level(&self, projectile: usize) -> i32 {
        match &self.projectiles[projectile].kind {
            super::projectiles::Kind::Trident { weapon, .. } => {
                crate::mining::enchantment_level(weapon, "minecraft:channeling")
            }
            _ => 0,
        }
    }

    /// Channeling's `post_attack`: a visible-sky entity is struck during thunder.
    pub(super) fn channeling_entity(&mut self, projectile: usize, pos: [f64; 3]) {
        if self.channeling_level(projectile) > 0 && self.weather.thundering && self.can_see_sky(pos) {
            self.strike_lightning(pos);
            self.play_sound(pos, "minecraft:item.trident.thunder", 6, 5.0, 1.0);
        }
    }

    /// Channeling's `hit_block`: only a visible-sky lightning rod attracts the strike.
    pub(super) fn channeling_block(&mut self, projectile: usize, pos: BlockPos) {
        if self.channeling_level(projectile) > 0
            && self.weather.thundering
            && self.in_tag(self.block_at(pos), "minecraft:lightning_rods")
            && self.can_see_sky([pos.x as f64 + 0.5, pos.y as f64 + 1.0, pos.z as f64 + 0.5])
        {
            let at = [pos.x as f64 + 0.5, pos.y as f64 + 1.0, pos.z as f64 + 0.5];
            self.strike_lightning(at);
            self.play_sound(at, "minecraft:item.trident.thunder", 6, 5.0, 1.0);
        }
    }

    /// Adds a non-visual-only lightning strike and pairs it with viewers immediately.
    pub fn strike_lightning(&mut self, pos: [f64; 3]) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid =
            Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000);
        let flashes = self.rng.next_int(3) + 1;
        self.lightning.push(Lightning {
            id,
            uuid,
            pos,
            life: 2,
            flashes,
            hit: HashSet::new(),
            seen_by: HashSet::new(),
            removed: false,
        });
        self.track_lightning_at(self.lightning.len() - 1);
        id
    }

    fn lightning_fire(&mut self, pos: [f64; 3], extra: i32) {
        if !self.profile.rules.fire_spread || !matches!(self.profile.difficulty, 2 | 3) {
            return;
        }
        let base = BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        );
        self.try_place_fire(base);
        for _ in 0..extra {
            let offset = BlockPos::new(
                base.x + self.rng.next_int(3) - 1,
                base.y + self.rng.next_int(3) - 1,
                base.z + self.rng.next_int(3) - 1,
            );
            self.try_place_fire(offset);
        }
    }

    pub(super) fn tick_lightning(&mut self) {
        for k in 0..self.lightning.len() {
            if self.lightning[k].removed {
                continue;
            }
            let pos = self.lightning[k].pos;
            if self.lightning[k].life == 2 {
                self.lightning_fire(pos, 4);
            }
            self.lightning[k].life -= 1;
            if self.lightning[k].life < 0 {
                if self.lightning[k].flashes == 0 {
                    self.lightning[k].removed = true;
                } else {
                    let delay = self.rng.next_int(10);
                    if self.lightning[k].life < -delay {
                        self.lightning[k].flashes -= 1;
                        self.lightning[k].life = 1;
                        self.lightning_fire(pos, 0);
                    }
                }
            }
            if self.lightning[k].life < 0 {
                continue;
            }
            let id = self.lightning[k].id;
            let area = [
                pos[0] - 3.0,
                pos[1] - 3.0,
                pos[2] - 3.0,
                pos[0] + 3.0,
                pos[1] + 9.0,
                pos[2] + 3.0,
            ];
            let uuids: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
            for uuid in uuids {
                let Some(t) = self.index(uuid) else { continue };
                let player = &self.players[t];
                if player.living.dead
                    || self.lightning[k].hit.contains(&player.carry.entity_id)
                    || !crate::physics::intersects(
                        &area,
                        &crate::physics::entity_box(player.pos, 0.6, player.height()),
                    )
                {
                    continue;
                }
                self.lightning[k].hit.insert(player.carry.entity_id);
                // `Entity.thunderHit`: `setRemainingFireTicks(remainingFireTicks + 1)`, then
                // `if (remainingFireTicks == 0) igniteForSeconds(8.0F)`. `Player`
                // `setRemainingFireTicks` caps invulnerable (creative/spectator) players at 1,
                // including the clamp applied by `igniteForTicks`.
                let invulnerable = matches!(self.players[t].game_mode, 1 | 3);
                let mut fire_ticks = self.players[t].living.fire_ticks + 1;
                if invulnerable {
                    fire_ticks = fire_ticks.min(1);
                }
                self.players[t].living.fire_ticks = fire_ticks;
                if fire_ticks == 0 {
                    self.ignite(t, if invulnerable { 1 } else { 160 });
                }
                let ty = self
                    .globals
                    .combat
                    .damage
                    .index("minecraft:lightning_bolt")
                    .unwrap_or(0);
                self.hurt(
                    t,
                    DamageSource {
                        ty,
                        causing: None,
                        direct: Some((id, "minecraft:lightning_bolt".into())),
                        position: Some(pos),
                    },
                    5.0,
                );
            }
            for mi in 0..self.mobs.len() {
                let mob_id = self.mobs[mi].id;
                if self.mobs[mi].removed
                    || self.mobs[mi].dead
                    || self.lightning[k].hit.contains(&mob_id)
                    || !crate::physics::intersects(&area, &self.mobs[mi].bounding_box())
                {
                    continue;
                }
                self.lightning[k].hit.insert(mob_id);
                // `Entity.thunderHit`: `setRemainingFireTicks(remainingFireTicks + 1)` (a set,
                // not a max), then `if (remainingFireTicks == 0) igniteForSeconds(8.0F)`.
                // `igniteForTicks(160)` takes the max, so only a -1 -> 0 transition ignites.
                let previous_fire = self.mobs[mi].fire_ticks;
                let mut fire_ticks = previous_fire + 1;
                if fire_ticks == 0 {
                    fire_ticks = 160;
                }
                self.mobs[mi].fire_ticks = fire_ticks;
                if previous_fire <= 0 {
                    self.mobs[mi].fire_dirty = true;
                }
                let ty = self
                    .globals
                    .combat
                    .damage
                    .index("minecraft:lightning_bolt")
                    .unwrap_or(0);
                self.hurt_mob(
                    mi,
                    DamageSource {
                        ty,
                        causing: None,
                        direct: Some((id, "minecraft:lightning_bolt".into())),
                        position: Some(pos),
                    },
                    5.0,
                    None,
                    None,
                    None,
                );
                self.mobs[mi].set_creeper_powered_flag(true);
                self.mobs[mi].data_dirty = true;
            }
        }
    }

    pub(super) fn track_lightning(&mut self) {
        let mut k = 0;
        while k < self.lightning.len() {
            if self.lightning[k].removed {
                let lightning = self.lightning.swap_remove(k);
                let gone = RemoveEntities(vec![lightning.id]);
                for player in &self.players {
                    if lightning.seen_by.contains(&player.uuid()) {
                        player.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.lightning.len() {
            self.track_lightning_at(k);
        }
    }

    fn track_lightning_at(&mut self, k: usize) {
        for viewer_index in 0..self.players.len() {
            let (lightning, viewer) = (&self.lightning[k], &self.players[viewer_index]);
            let chunk = ChunkPos::new(
                (lightning.pos[0].floor() as i32) >> 4,
                (lightning.pos[2].floor() as i32) >> 4,
            );
            let should = in_range(viewer.pos, lightning.pos, LIGHTNING_RANGE, self.view_distance)
                && viewer.view.sent.contains(&chunk);
            let tracked = lightning.seen_by.contains(&viewer.uuid());
            if should && !tracked {
                viewer.send(&AddEntity {
                    id: lightning.id,
                    uuid: lightning.uuid,
                    entity_type: self.entity_type_id(viewer.carry.version, "minecraft:lightning_bolt"),
                    pos: lightning.pos,
                    velocity: [0.0; 3],
                    pitch: 0,
                    yaw: 0,
                    head_yaw: 0,
                    data: 0,
                });
                let uuid = viewer.uuid();
                self.lightning[k].seen_by.insert(uuid);
            } else if !should && tracked {
                viewer.send(&RemoveEntities(vec![lightning.id]));
                let uuid = viewer.uuid();
                self.lightning[k].seen_by.remove(&uuid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::containers::test_support;
    use mc_data::blocks::BlockState;

    #[test]
    fn lightning_hits_mobs_through_hurt_mob_and_ignites_them() {
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.strike_lightning([0.5, 70.0, 1.5]);
        inst.tick_lightning();
        let mob = &inst.mobs[0];
        assert!(mob.is_powered(), "creeper must be charged by lightning");
        assert_eq!(mob.health, 15.0, "thunderHit deals 5 lightning damage");
        assert_eq!(mob.hurt_time, 10, "damage must run through the hurt pipeline");
        assert_eq!(
            mob.fire_ticks, 1,
            "Entity.thunderHit adds one fire tick from zero; the 8s branch needs == 0"
        );
        assert!(mob.fire_dirty, "the new fire state must be synchronized");
        assert!(!mob.dead && !mob.removed);

        // A lethal strike uses the normal death path (dying body, drops, XP) instead of
        // silently flagging the mob as removed.
        let mut inst = test_support::instance();
        inst.spawn_creeper([0.5, 70.0, 1.5]);
        inst.mobs[0].health = 3.0;
        inst.strike_lightning([0.5, 70.0, 1.5]);
        inst.tick_lightning();
        assert!(inst.mobs[0].dead, "lethal lightning must kill through kill_mob");
        assert!(
            !inst.mobs[0].removed,
            "the dying mob stays for its death animation"
        );
        assert!(!inst.orbs.is_empty(), "creeper death drops XP");
    }

    #[test]
    fn can_see_sky_blocks_fluids_but_not_glass() {
        let mut inst = test_support::instance();
        let pos = [0.5, 70.0, 0.5];
        let above = BlockPos::new(0, 71, 0);
        assert!(inst.can_see_sky(pos));
        let glass = inst.maps.blocks.state("minecraft:glass", &[]).unwrap();
        inst.place(above, glass);
        assert!(
            inst.can_see_sky(pos),
            "glass has light_block 0 and keeps sky light 15"
        );
        let water = inst
            .maps
            .blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        inst.place(above, water);
        assert!(
            !inst.can_see_sky(pos),
            "water attenuates sky light (light_block 1)"
        );
        let lava = inst
            .maps
            .blocks
            .state("minecraft:lava", &[("level".into(), "0".into())])
            .unwrap();
        inst.place(above, lava);
        assert!(
            !inst.can_see_sky(pos),
            "lava attenuates sky light (light_block 1)"
        );
        let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
        inst.place(above, stone);
        assert!(!inst.can_see_sky(pos), "solid blocks still block the sky");
        inst.place(above, BlockState::AIR);
        assert!(inst.can_see_sky(pos));
    }
}
