//! The cold of 26.4: the `freezing` effect with its slowdown and damage, ice balls, and
//! brittle ice that cracks under a player's feet.
//!
//! The slowdown is the one of powder snow (`LivingEntity.tryAddFrost`), which every supported
//! client works out itself from `ticksFrozen`. Clients without the effect therefore still see
//! the frost on the screen and walk as slowly as everyone else; only the icon is missing.

use super::Instance;
use super::ticks::Scheduled;
use crate::living::EQUIPMENT;
use mc_data::blocks::BlockState;
use mc_proto::packets::play::{DataEntry, DataValue, LevelEvent, SetEntityData};
use mc_types::BlockPos;
use uuid::Uuid;
use vanilla_combat::DamageSource;
use vanilla_combat::attributes::{Modifier, Op};

/// `Entity.getTicksRequiredToFreeze`.
const FULLY_FROZEN: i32 = 140;
/// Clients hear about the frost in steps of this many ticks: five speeds instead of 140 keep
/// the traffic and the guard's list of possible client states short.
const FROST_STEP: i32 = 28;
const FROST_MODIFIER: &str = "minecraft:powder_snow";

/// How cold things behave in an instance. The release notes give the behaviour, not all
/// numbers; the defaults are the values METEUS settled on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrostRules {
    /// Damage of an ice ball at throwing speed (1.5 blocks per tick); it grows with the speed.
    pub ice_ball_damage: f32,
    /// Ticks of `freezing` an ice ball leaves.
    pub ice_ball_freeze: i32,
    /// Ticks between two crack stages of brittle ice (four stages until it breaks).
    pub crack_ticks: u64,
    /// Brittle ice goes on cracking once stepped on, also after the player left.
    pub keep_cracking: bool,
    /// Leather armour keeps the frost off, as in vanilla. Off where everyone wears it.
    pub leather_protects: bool,
}

impl Default for FrostRules {
    fn default() -> Self {
        Self {
            ice_ball_damage: 2.0,
            ice_ball_freeze: 0,
            crack_ticks: 10,
            keep_cracking: false,
            leather_protects: true,
        }
    }
}

/// `Entity.DATA_TICKS_FROZEN`.
pub(super) fn frozen_entry(ticks: i32) -> DataEntry {
    DataEntry {
        index: 7,
        serializer: 1,
        value: DataValue::Int(ticks),
    }
}

impl Instance {
    pub fn set_frost_rules(&mut self, rules: FrostRules) {
        self.frost = rules;
    }

    pub fn frost_rules(&self) -> FrostRules {
        self.frost
    }

    /// `Entity.getTicksFrozen` (140 = fully frozen).
    pub fn frozen_ticks(&self, u: Uuid) -> i32 {
        self.index(u).map_or(0, |i| self.players[i].living.frozen_ticks)
    }

    /// `Entity.canFreeze` and what the notes of 26.4 add: any leather piece, fire or lava
    /// keeps the player warm.
    fn can_freeze(&self, i: usize) -> bool {
        let p = &self.players[i];
        if matches!(p.game_mode, 1 | 3) || p.living.fire_ticks > 0 || p.in_lava {
            return false;
        }
        !self.frost.leather_protects
            || !EQUIPMENT.iter().any(|(_, slot)| {
                let s = crate::living::equipped(&p.inventory, *slot);
                slot.is_some_and(|n| (36..40).contains(&n))
                    && !s.is_empty()
                    && self
                        .globals
                        .items
                        .info(s.item)
                        .name
                        .starts_with("minecraft:leather_")
            })
    }

    /// `LivingEntity.aiStep`, the freezing part.
    pub(super) fn tick_frost(&mut self) {
        let Some(def) = self.globals.effects.get("minecraft:freezing") else {
            return;
        };
        let mut hurt = Vec::new();
        for i in 0..self.players.len() {
            let l = &self.players[i].living;
            let affected = !l.effects.is_empty() && l.effects.iter().any(|e| e.def == def);
            if !affected && l.frozen_ticks == 0 {
                continue;
            }
            let cold = affected && !l.dead && self.can_freeze(i);
            let l = &mut self.players[i].living;
            l.frozen_ticks = if cold {
                (l.frozen_ticks + 1).min(FULLY_FROZEN)
            } else {
                (l.frozen_ticks - 2).max(0)
            };
            if cold && l.frozen_ticks == FULLY_FROZEN && self.ticks.is_multiple_of(40) {
                hurt.push(self.players[i].uuid());
            }
            self.show_frost(i);
            if cold && self.ticks.is_multiple_of(10) {
                let p = &self.players[i];
                let mid = [p.pos[0], p.pos[1] + 1.0, p.pos[2]];
                self.spawn_particle(mid, "minecraft:freezing", [0.3, 0.5, 0.3], 0.0, 3, false);
            }
        }
        let ty = self.globals.combat.damage.index("minecraft:freeze").unwrap_or(0);
        for u in hurt {
            if let Some(i) = self.index(u) {
                let src = DamageSource {
                    ty,
                    causing: None,
                    direct: None,
                    position: None,
                };
                self.hurt(i, src, 1.0);
            }
        }
    }

    /// Tells the player and everyone who sees them when the frost reaches another step.
    pub(super) fn show_frost(&mut self, i: usize) {
        let speed = self.globals.attrs.movement_speed;
        let p = &mut self.players[i];
        let step = p.living.frozen_ticks / FROST_STEP * FROST_STEP;
        if step == p.living.frozen_shown {
            return;
        }
        p.living.frozen_shown = step;
        p.living.attrs.remove(speed, FROST_MODIFIER);
        if step > 0 {
            p.living.attrs.add(
                speed,
                Modifier {
                    id: FROST_MODIFIER.into(),
                    amount: f64::from(-0.05_f32 * (step as f32 / FULLY_FROZEN as f32)),
                    op: Op::AddValue,
                },
            );
        }
        let p = &self.players[i];
        let data = SetEntityData {
            entity_id: p.carry.entity_id,
            entries: vec![frozen_entry(step)],
        };
        p.send(&data);
        for (vi, o) in self.players.iter().enumerate() {
            if p.seen_slots.contains(vi) {
                o.send(&data);
            }
        }
    }

    /// The walking speed without the frost, while there is some.
    pub(super) fn unfrosted_speed(&self, i: usize, speed: f64) -> Option<f64> {
        let l = &self.players[i].living;
        if l.frozen_shown == 0 {
            return None;
        }
        // The frost is added to the base before the multiplying modifiers.
        let base = l.attrs.base(self.globals.attrs.movement_speed);
        let frost = f64::from(-0.05_f32 * (l.frozen_shown as f32 / FULLY_FROZEN as f32));
        Some(speed * base / (base + frost))
    }

    // ------------------------------------------------------------ ice balls

    /// "Damage scales with velocity": the configured damage at throwing speed.
    pub(super) fn ice_ball_damage(&self, k: usize) -> f32 {
        let v = self.projectiles[k].vel;
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        (self.frost.ice_ball_damage * (speed / 1.5) as f32).clamp(0.0, self.frost.ice_ball_damage * 2.0)
    }

    pub(super) fn ice_ball_hit_player(&mut self, k: usize, t: usize) {
        let damage = self.ice_ball_damage(k);
        let src = self.projectile_source(k, "minecraft:thrown");
        let victim = self.players[t].uuid();
        let ticks = self.frost.ice_ball_freeze;
        if self.hurt(t, src, damage) && ticks > 0 {
            self.add_effect(victim, "minecraft:freezing", 0, ticks);
        }
    }

    // ------------------------------------------------------------ brittle ice

    fn is_brittle(&self, s: BlockState) -> bool {
        self.maps.blocks.block_of(s).name == "minecraft:brittle_ice"
    }

    /// The block a player stands on (`Entity.getOnPos`).
    fn standing_on(&self, i: usize) -> Option<BlockPos> {
        let p = &self.players[i];
        (p.on_ground && !p.living.dead && p.game_mode != 3 && !p.flying).then(|| {
            BlockPos::new(
                p.pos[0].floor() as i32,
                (p.pos[1] - 0.2).floor() as i32,
                p.pos[2].floor() as i32,
            )
        })
    }

    /// Brittle ice under a player starts to crack: one block looked up per player.
    pub(super) fn tick_brittle_ice(&mut self) {
        if !self.profile.scheduled_ticks {
            return;
        }
        for i in 0..self.players.len() {
            if let Some(pos) = self.standing_on(i)
                && self.is_brittle(self.block_at(pos))
            {
                self.schedule(pos, Scheduled::Crack, self.frost.crack_ticks);
            }
        }
    }

    /// The next crack, or the break after the last one.
    pub(super) fn crack_brittle_ice(&mut self, pos: BlockPos) {
        let s = self.block_at(pos);
        if !self.is_brittle(s) {
            return;
        }
        if !self.frost.keep_cracking && !(0..self.players.len()).any(|i| self.standing_on(i) == Some(pos)) {
            return;
        }
        let center = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
        let mut st = self.st(s);
        let age: u8 = st.get("age").and_then(|a| a.parse().ok()).unwrap_or(0);
        if age < 3 {
            st.set("age", age + 1);
            if let Some(next) = self.resolve(&st) {
                self.set_block(pos, next);
            }
            let pitch = 0.9 + f32::from(age) * 0.1;
            self.play_sound(center, "minecraft:block.brittle_ice.crack", 4, 0.8, pitch);
            if self.frost.keep_cracking {
                self.schedule(pos, Scheduled::Crack, self.frost.crack_ticks);
            }
            return;
        }
        self.shatter(pos, s);
    }

    /// Breaks a block with its particles and sound but without drops.
    pub(super) fn shatter(&mut self, pos: BlockPos, s: BlockState) {
        for o in &self.players {
            let d2: f64 = (0..3)
                .map(|k| (o.pos[k] - f64::from([pos.x, pos.y, pos.z][k])).powi(2))
                .sum();
            if d2 < 64.0 * 64.0 {
                o.send(&LevelEvent {
                    event: 2001,
                    pos,
                    data: self.proto_state(s, o.carry.version),
                    global: false,
                });
            }
        }
        self.set_block(pos, BlockState::AIR);
    }
}

#[cfg(test)]
mod tests {
    use super::super::containers::test_support::{attach_as, instance};
    use super::super::projectiles::Kind;
    use super::*;
    use crate::item::ItemStack;
    use mc_proto::ids::PacketKind as K;
    use mc_proto::{Direction, ProtocolVersion, State};
    use meteus_net::OutMsg;
    use meteus_runtime::Runnable;
    use tokio::sync::mpsc::UnboundedReceiver;

    fn state(inst: &Instance, name: &str) -> BlockState {
        inst.maps.blocks.state(&format!("minecraft:{name}"), &[]).unwrap()
    }

    /// `ticksFrozen` values a client was told.
    fn frost_seen(rx: &mut UnboundedReceiver<OutMsg>, v: ProtocolVersion) -> Vec<i32> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            let OutMsg::Body(body) = m else { continue };
            let Ok((K::PlayClientboundSetEntityData, mut r)) =
                mc_proto::packets::split(&body, v, State::Play, Direction::Clientbound)
            else {
                continue;
            };
            // Entity, then only the entry (7, int, value).
            let _ = r.varint();
            if (r.u8(), r.varint()) == (Ok(7), Ok(1)) {
                out.push(r.varint().unwrap());
            }
        }
        out
    }

    #[test]
    fn freezing_slows_in_steps_thaws_and_hurts_only_when_fully_frozen() {
        for v in [
            ProtocolVersion::V765,
            ProtocolVersion::V774,
            ProtocolVersion::V779,
        ] {
            let mut inst = instance();
            let (u, mut rx) = attach_as(&mut inst, "Cold", [0.5, 70.0, 0.5], 0, v);
            inst.players[0].may_fly = true;
            let full = inst.players[0]
                .living
                .attrs
                .value(inst.globals.attrs.movement_speed);
            inst.add_effect(u, "minecraft:freezing", 0, 60);
            for _ in 0..58 {
                inst.tick();
            }
            let slowed = inst.players[0]
                .living
                .attrs
                .value(inst.globals.attrs.movement_speed);
            assert!(
                (slowed / full - 0.8).abs() < 1e-3,
                "{v:?}: two of five steps: {slowed}"
            );
            assert_eq!(inst.players[0].living.health, 20.0, "{v:?}");
            assert!(
                (inst.unfrosted_speed(0, slowed).unwrap() - full).abs() < 1e-9,
                "{v:?}: the guard knows the full speed"
            );
            for _ in 0..60 {
                inst.tick();
            }
            assert_eq!(inst.frozen_ticks(u), 0, "{v:?}: thawed");
            let after = inst.players[0]
                .living
                .attrs
                .value(inst.globals.attrs.movement_speed);
            assert_eq!(after, full, "{v:?}");
            assert_eq!(
                frost_seen(&mut rx, v),
                [28, 56, 28, 0],
                "{v:?}: told in steps, back to none"
            );
        }
        let mut inst = instance();
        let (u, _rx) = attach_as(&mut inst, "Ice", [0.5, 70.0, 0.5], 0, ProtocolVersion::V779);
        inst.players[0].may_fly = true;
        inst.add_effect(u, "minecraft:freezing", 0, 400);
        for _ in 0..139 {
            inst.tick();
        }
        assert_eq!(inst.players[0].living.health, 20.0);
        for _ in 0..80 {
            inst.tick();
        }
        assert_eq!(inst.players[0].living.health, 18.0, "1 damage every 40 ticks");
    }

    #[test]
    fn leather_keeps_the_frost_off_but_not_the_effect() {
        let mut inst = instance();
        let (u, _rx) = attach_as(&mut inst, "Warm", [0.5, 70.0, 0.5], 0, ProtocolVersion::V779);
        let boots = inst.globals.items.get("leather_boots").unwrap();
        inst.players[0].inventory.items[36] = ItemStack::new(boots, 1);
        inst.add_effect(u, "minecraft:freezing", 0, 100);
        for _ in 0..60 {
            inst.tick();
        }
        assert!(inst.has_effect(u, "minecraft:freezing"));
        assert_eq!(inst.frozen_ticks(u), 0);
    }

    #[test]
    fn ice_balls_hurt_by_speed_and_leave_the_configured_frost() {
        let mut inst = instance();
        inst.set_frost_rules(FrostRules {
            ice_ball_freeze: 60,
            ..FrostRules::default()
        });
        let (_a, _ra) = attach_as(&mut inst, "Thrower", [0.5, 70.0, 0.5], 0, ProtocolVersion::V779);
        let (b, _rb) = attach_as(&mut inst, "Victim", [0.5, 70.0, 6.5], 0, ProtocolVersion::V765);
        inst.players[0].may_fly = true;
        inst.players[1].may_fly = true;
        inst.spawn_projectile(0, Kind::IceBall, [0.5, 71.0, 1.5], [0.0, 0.0, 1.5]);
        for _ in 0..8 {
            inst.tick();
        }
        let l = &inst.players[1].living;
        assert!(l.health < 18.6 && l.health > 17.9, "about 2 damage: {}", l.health);
        assert!(inst.has_effect(b, "minecraft:freezing"));
        assert!(inst.projectiles.is_empty());
        // Throwing the item: one is used up, an entity flies.
        let ball = inst.globals.items.get("ice_ball").unwrap();
        let slot = inst.players[0].inventory.selected;
        inst.players[0].inventory.items[slot] = ItemStack::new(ball, 3);
        assert!(inst.throw_item(0, 0));
        assert_eq!(inst.players[0].inventory.items[slot].count, 2);
        assert!(matches!(inst.projectiles[0].kind, Kind::IceBall));
    }

    #[test]
    fn brittle_ice_cracks_under_feet_and_breaks_without_a_drop() {
        for keep in [false, true] {
            let mut inst = instance();
            let ctx_profile = std::sync::Arc::make_mut(&mut inst.profile);
            ctx_profile.scheduled_ticks = true;
            inst.set_frost_rules(FrostRules {
                keep_cracking: keep,
                ..FrostRules::default()
            });
            let ice = state(&inst, "brittle_ice");
            let pos = BlockPos::new(0, 69, 0);
            inst.set_block(pos, ice);
            let (_u, _rx) = attach_as(&mut inst, "Step", [0.5, 70.0, 0.5], 0, ProtocolVersion::V765);
            for _ in 0..12 {
                inst.players[0].on_ground = true;
                inst.tick();
            }
            let st = inst.st(inst.block_at(pos));
            assert_eq!(st.get("age"), Some("1"), "the first crack after 10 ticks");
            // The player steps off.
            inst.players[0].pos = [8.5, 70.0, 8.5];
            inst.players[0].on_ground = false;
            for _ in 0..60 {
                inst.tick();
            }
            let left = inst.block_at(pos);
            if keep {
                assert_eq!(left, BlockState::AIR, "goes on cracking once stepped on");
            } else {
                assert_eq!(inst.st(left).get("age"), Some("1"), "stops without a load");
            }
            assert!(inst.items.is_empty(), "no drop");
        }
    }
}
