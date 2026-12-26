//! Crossbow arrow loading and firing (vanilla 1.21.11 CrossbowItem).
use super::{Instance, projectiles::Kind};
use crate::hooks as hk;
use crate::item::{Comp, CompKind, ItemStack};
use crate::living::enchantments;
use crate::menu::OFFHAND;
use vanilla_combat::enchant::Component as Ench;

impl Instance {
    /// A crossbow accepts fireworks in either hand; inventory search still accepts arrows only.
    pub(super) fn find_crossbow_ammo(&self, i: usize) -> Option<usize> {
        let inventory = &self.players[i].inventory;
        for slot in [OFFHAND, inventory.selected] {
            let stack = &inventory.items[slot];
            if !stack.is_empty()
                && matches!(
                    self.globals.items.info(stack.item).name.as_str(),
                    "minecraft:arrow"
                        | "minecraft:tipped_arrow"
                        | "minecraft:spectral_arrow"
                        | "minecraft:firework_rocket"
                )
            {
                return Some(slot);
            }
        }
        self.find_arrow(i)
    }

    pub(super) fn is_crossbow(&self, stack: &ItemStack) -> bool {
        !stack.is_empty() && self.globals.items.info(stack.item).name == "minecraft:crossbow"
    }

    fn crossbow_effect(&self, stack: &ItemStack, kind: Ench, value: f32) -> f32 {
        self.globals.combat.modify(
            kind,
            enchantments(stack),
            value,
            "minecraft:player",
            None,
            None,
            None,
            &mut || 0.5,
        )
    }

    pub(super) fn crossbow_charge_ticks(&self, stack: &ItemStack) -> i32 {
        (self
            .crossbow_effect(stack, Ench::CrossbowChargeTime, 1.25)
            .max(0.0)
            * 20.0)
            .floor() as i32
    }

    /// Called while the item is held, not on release: reaching full charge consumes the
    /// ammunition and writes the charged component; releasing early does neither.
    pub(super) fn tick_crossbows(&mut self) {
        let globals = self.globals.clone();
        let users: Vec<_> = self
            .players
            .iter()
            .filter(|player| player.using.is_some())
            .map(|player| player.uuid())
            .collect();
        for player in users {
            let Some(i) = self.index(player) else { continue };
            let Some(using) = self.players[i].using.clone() else {
                continue;
            };
            if !self.is_crossbow(&using.item) {
                continue;
            }
            let slot = if using.hand == 1 {
                OFFHAND
            } else {
                self.players[i].inventory.selected
            };
            let stack = self.players[i].inventory.items[slot].clone();
            if matches!(stack.get(CompKind::ChargedProjectiles), Some(Comp::ChargedProjectiles(items)) if !items.is_empty())
            {
                continue;
            }
            let duration = self.crossbow_charge_ticks(&stack);
            let elapsed = using.duration - using.remaining;
            let sounds = globals.combat.crossbow_charging_sounds(enchantments(&stack));
            let fraction = elapsed as f32 / duration as f32;
            let mut played = using.crossbow_sounds;
            let [start, middle] = charging_sound_events(fraction, &mut played);
            if let Some(using) = &mut self.players[i].using {
                using.crossbow_sounds = played;
            }
            let pos = self.players[i].pos;
            if start && let Some(sound) = &sounds.start {
                self.play_sound(pos, sound, 7, 0.5, 1.0);
            }
            if middle && let Some(sound) = &sounds.mid {
                self.play_sound(pos, sound, 7, 0.5, 1.0);
            }
            if elapsed < duration {
                continue;
            }
            let mut event = hk::CrossbowLoad {
                player,
                hand: using.hand,
                weapon: stack,
                consume_item: true,
                cancelled: false,
            };
            self.fire(&mut event);
            if event.cancelled {
                // The load was refused for this use; stop charging so the hook does not
                // fire again on every following tick.
                if let Some(i) = self.index(player) {
                    self.stop_using(i);
                }
                continue;
            }
            let Some(i) = self.index(player) else { continue };
            let current_slot = if using.hand == 1 {
                OFFHAND
            } else {
                self.players[i].inventory.selected
            };
            let stack = self.players[i].inventory.items[slot].clone();
            if current_slot != slot || !self.is_crossbow(&stack) {
                continue;
            }
            let ammo = self.find_crossbow_ammo(i);
            let creative = self.players[i].game_mode == 1;
            let projectile = match ammo {
                Some(slot) => self.players[i].inventory.items[slot].copy_with_count(1),
                None if creative => ItemStack::new(self.globals.items.get("arrow").unwrap(), 1),
                None => continue,
            };
            let count = self.crossbow_effect(&stack, Ench::ProjectileCount, 1.0).max(1.0) as usize;
            if !creative
                && event.consume_item
                && let Some(ammo) = ammo
            {
                self.players[i].inventory.items[ammo].shrink(1);
            }
            let projectiles = (0..count.min(1024))
                .map(|n| {
                    if creative || n > 0 || !event.consume_item {
                        projectile.clone().with(Comp::IntangibleProjectile)
                    } else {
                        projectile.clone()
                    }
                })
                .collect();
            self.players[i].inventory.items[slot].set(Comp::ChargedProjectiles(projectiles));
            if !event.consume_item {
                continue;
            }
            if let Some(sound) = &sounds.end {
                let pitch = 1.0 / (self.rng.next_f32() * 0.5 + 1.0) + 0.2;
                self.play_sound(self.players[i].pos, sound, 7, 1.0, pitch);
            }
        }
    }

    /// A second use fires a charged crossbow immediately, even after changing slots.
    pub(super) fn fire_crossbow(&mut self, i: usize, hand: i32) -> bool {
        let slot = if hand == 1 {
            OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        let weapon = self.players[i].inventory.items[slot].clone();
        if !self.is_crossbow(&weapon) {
            return false;
        }
        let Some(Comp::ChargedProjectiles(projectiles)) = weapon.get(CompKind::ChargedProjectiles) else {
            return false;
        };
        if projectiles.is_empty() {
            return false;
        }
        self.players[i].inventory.items[slot].set(Comp::ChargedProjectiles(vec![]));
        self.stop_using(i);
        let spread = self.crossbow_effect(&weapon, Ench::ProjectileSpread, 0.0);
        let step = if projectiles.len() == 1 {
            0.0
        } else {
            2.0 * spread / (projectiles.len() - 1) as f32
        };
        let offset = ((projectiles.len() - 1) % 2) as f32 * step / 2.0;
        let power = if projectiles
            .iter()
            .any(|ammo| self.globals.items.info(ammo.item).name == "minecraft:firework_rocket")
        {
            1.6f32
        } else {
            3.15f32
        };
        let player = self.players[i].uuid();
        for (n, ammo) in projectiles.iter().enumerate() {
            let Some(i) = self.index(player) else { break };
            if self.players[i].inventory.items[slot].is_empty() {
                break;
            }
            let (yaw, pitch, pos) = (self.players[i].yaw, self.players[i].pitch, self.players[i].pos);
            let angle = offset + if n % 2 == 0 { 1.0 } else { -1.0 } * n.div_ceil(2) as f32 * step;
            let direction = mc_types::mth::crossbow_direction(yaw, pitch, angle);
            let length = direction.iter().map(|value| value * value).sum::<f64>().sqrt();
            // Crossbow calls shoot directly, so player movement is not added.
            let velocity = direction.map(|value| {
                (value / length + 0.0172275 * (self.rng.next_f64() - self.rng.next_f64())) * power as f64
            });
            let firework = self.globals.items.info(ammo.item).name == "minecraft:firework_rocket";
            let origin = [
                pos[0],
                pos[1] + self.players[i].eye_height() - if firework { 0.15 } else { 0.1 },
                pos[2],
            ];
            let item = if self.players[i].game_mode == 1 {
                ammo.copy_with_count(1).with(Comp::IntangibleProjectile)
            } else {
                ammo.copy_with_count(1)
            };
            let kind = if firework {
                self.firework_kind(&item, true)
            } else {
                Kind::Arrow {
                    base_damage: 2.0,
                    crit: true,
                    weapon: weapon.clone(),
                    ammo: item,
                    spectral: self.globals.items.info(ammo.item).name == "minecraft:spectral_arrow",
                    pickup: self.players[i].game_mode != 1
                        && ammo.get(CompKind::IntangibleProjectile).is_none(),
                    in_ground: false,
                    ground_ticks: 0,
                }
            };
            let k = self.spawn_projectile(i, kind, origin, velocity);
            let sound_pitch = if n == 0 {
                1.0
            } else {
                1.0 / (self.rng.next_f32() * 0.5 + 1.8) + if n % 2 == 1 { 0.63 } else { 0.43 }
            };
            self.play_sound(pos, "minecraft:item.crossbow.shoot", 7, 1.0, sound_pitch);
            if !self.shoot_bow_hook(i, k, hand, 1.0, &weapon) {
                return true;
            }
            let Some(i) = self.index(player) else { return true };
            if self.players[i].game_mode != 1 && self.players[i].inventory.items[slot].same_item(&weapon) {
                self.damage_slot(i, slot, if firework { 3 } else { 1 });
            }
        }
        true
    }
}

fn charging_sound_events(fraction: f32, played: &mut u8) -> [bool; 2] {
    if fraction < 0.2 {
        *played = 0;
    }
    let start = fraction >= 0.2 && *played & 1 == 0;
    let middle = fraction >= 0.5 && *played & 2 == 0;
    if start {
        *played |= 1;
    }
    if middle {
        *played |= 2;
    }
    [start, middle]
}

#[cfg(test)]
mod tests {
    use super::super::combat::test_support;
    use super::super::usage::Using;
    use super::charging_sound_events;
    use crate::item::ItemStack;

    #[test]
    fn sounds_fire_once_even_when_charge_progress_skips_a_threshold() {
        let mut played = 0;
        assert_eq!(charging_sound_events(0.1, &mut played), [false, false]);
        assert_eq!(charging_sound_events(0.3, &mut played), [true, false]);
        assert_eq!(charging_sound_events(0.4, &mut played), [false, false]);
        assert_eq!(charging_sound_events(0.8, &mut played), [false, true]);
        assert_eq!(charging_sound_events(1.0, &mut played), [false, false]);
        charging_sound_events(0.1, &mut played);
        assert_eq!(charging_sound_events(f32::INFINITY, &mut played), [true, true]);
        assert_eq!(charging_sound_events(f32::NAN, &mut played), [false, false]);
    }

    fn crossbow_ready_driver() -> test_support::Driver {
        let mut d = test_support::Driver::new();
        let crossbow = d.instance.globals.items.get("crossbow").unwrap();
        let arrow = d.instance.globals.items.get("arrow").unwrap();
        let stack = ItemStack::new(crossbow, 1);
        let p = &mut d.instance.players[0];
        p.inventory.items[p.inventory.selected] = stack.clone();
        p.inventory.items[1] = ItemStack::new(arrow, 5);
        p.using = Some(Using {
            hand: 0,
            remaining: 0,
            duration: 25,
            item: stack,
            crossbow_sounds: 0,
        });
        d
    }

    #[test]
    fn cancelled_crossbow_load_stops_using_without_consuming_ammo() {
        let mut d = crossbow_ready_driver();
        d.rules().cancel_crossbow_load = true;
        d.instance.tick_crossbows();
        assert_eq!(d.rules().crossbow_loads, 1);
        assert!(
            d.instance.players[0].using.is_none(),
            "a cancelled load ends the use"
        );
        assert!(
            d.instance.players[0].inventory.items[1].count == 5,
            "a cancelled load does not consume ammunition"
        );
        assert!(
            d.instance.players[0].inventory.items[0]
                .get(crate::item::CompKind::ChargedProjectiles)
                .is_none(),
            "a cancelled load does not charge the crossbow"
        );
        d.instance.tick_crossbows();
        assert_eq!(
            d.rules().crossbow_loads,
            1,
            "the cancelled load must not fire the hook again on later ticks"
        );
    }

    #[test]
    fn completed_crossbow_load_charges_and_consumes_one_arrow() {
        let mut d = crossbow_ready_driver();
        d.instance.tick_crossbows();
        assert_eq!(d.rules().crossbow_loads, 1);
        assert!(d.instance.players[0].using.is_some());
        assert_eq!(d.instance.players[0].inventory.items[1].count, 4);
        assert!(matches!(
            d.instance.players[0].inventory.items[0]
                .get(crate::item::CompKind::ChargedProjectiles),
            Some(crate::item::Comp::ChargedProjectiles(items)) if items.len() == 1
        ));
    }
}
