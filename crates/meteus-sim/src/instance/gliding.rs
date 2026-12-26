//! Fall-flying eligibility, Paper toggle hooks, upkeep and player abilities.
use super::{Instance, Player};
use crate::hooks as hk;
use mc_data::items::EquipSlot;
use mc_proto::packets::play::PlayerAbilities;
use mc_types::BlockPos;
use uuid::Uuid;

impl Instance {
    pub fn is_gliding(&self, player: Uuid) -> bool {
        self.index(player).is_some_and(|i| self.players[i].gliding())
    }

    pub fn velocity(&self, player: Uuid) -> Option<[f64; 3]> {
        self.index(player).map(|i| self.players[i].living.velocity)
    }

    pub(super) fn send_abilities(player: &Player) {
        let creative = player.game_mode == 1;
        let spectator = player.game_mode == 3;
        let may_fly = player.may_fly || creative || spectator;
        player.send(&PlayerAbilities {
            flags: u8::from(creative || spectator)
                | (u8::from(player.flying && may_fly) << 1)
                | (u8::from(may_fly) << 2)
                | (u8::from(creative) << 3),
            flying_speed: 0.05,
            walking_speed: 0.1,
        });
    }

    fn gliding_slots(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let items = &self.globals.items;
        [
            (36, EquipSlot::Feet),
            (37, EquipSlot::Legs),
            (38, EquipSlot::Chest),
            (39, EquipSlot::Head),
            (crate::menu::OFFHAND, EquipSlot::Offhand),
        ]
        .into_iter()
        .filter_map(move |(slot, equip)| {
            let stack = &self.players[i].inventory.items[slot];
            let info = items.info(stack.item);
            if stack.is_empty() || !info.glider || info.equip != Some(equip) {
                return None;
            }
            (!stack.next_damage_will_break(items)).then_some(slot)
        })
    }

    fn can_glide(&self, i: usize) -> bool {
        let p = &self.players[i];
        !p.on_ground
            && !p.flying
            && !p.living.dead
            && self.effect_amp(i, "minecraft:levitation").is_none()
            && self.gliding_slots(i).next().is_some()
    }

    pub(super) fn on_climbable(&self, i: usize) -> bool {
        let pos = self.players[i].pos;
        let state = self.block_at(BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ));
        self.in_tag(state, "minecraft:climbable")
    }

    pub(super) fn start_gliding(&mut self, i: usize) {
        let p = &self.players[i];
        if !p.gliding() && self.can_glide(i) && !self.in_water_at(p.pos) {
            self.toggle_gliding(i, true);
        } else {
            // A rejected start must undo the client's locally predicted flag too.
            self.toggle_gliding(i, false);
        }
    }

    fn toggle_gliding(&mut self, i: usize, gliding: bool) {
        let player = self.players[i].uuid();
        let mut event = hk::ToggleGlide {
            player,
            gliding,
            cancelled: false,
        };
        self.fire(&mut event);
        let Some(i) = self.index(player) else {
            return;
        };
        let p = &mut self.players[i];
        if event.cancelled {
            // Still resend the current state to undo the client's predicted toggle, but a
            // cancelled event must not change the flag or overwrite the current pose.
            p.data_dirty = true;
            if let Some(data) = Self::player_data(p, p.carry.version) {
                p.send(&data);
            }
            return;
        }
        p.flags = (p.flags & !0x80) | if gliding { 0x80 } else { 0 };
        if !gliding {
            p.fall_fly_ticks = 0;
        }
        p.pose = if p.gliding() {
            1
        } else if p.sneaking {
            5
        } else {
            0
        };
        p.data_dirty = true;
        if let Some(data) = Self::player_data(p, p.carry.version) {
            p.send(&data);
        }
    }

    pub(super) fn tick_gliding(&mut self) {
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|p| p.gliding())
            .map(|p| p.uuid())
            .collect();
        for player in players {
            let Some(i) = self.index(player) else {
                continue;
            };
            if !self.can_glide(i) || self.on_climbable(i) {
                self.toggle_gliding(i, false);
            }
            let Some(i) = self.index(player) else {
                continue;
            };
            let p = &mut self.players[i];
            if !p.gliding() {
                continue;
            }
            if p.living.velocity[1] > -0.5 && p.living.fall_distance > 1.0 {
                p.living.fall_distance = 1.0;
            }
            p.fall_fly_ticks = p.fall_fly_ticks.saturating_add(1);
            if p.fall_fly_ticks.is_multiple_of(20) && p.game_mode != 1 {
                let slots: Vec<_> = self.gliding_slots(i).collect();
                if !slots.is_empty() {
                    let slot = slots[self.rng.next_int(slots.len() as i32) as usize];
                    self.damage_slot(i, slot, 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Comp, ItemStack};

    #[test]
    fn elytra_last_durability_and_unbreakable_follow_item_components() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = mc_data::items::ItemTable::load(&data).unwrap();
        let elytra = ItemStack::new(items.get("elytra").unwrap(), 1);
        assert!(items.info(elytra.item).glider);
        assert_eq!(items.info(elytra.item).equip, Some(EquipSlot::Chest));
        assert_eq!(elytra.max_damage(&items), 432);
        assert!(
            !elytra
                .clone()
                .with(Comp::Damage(430))
                .next_damage_will_break(&items)
        );
        assert!(
            elytra
                .clone()
                .with(Comp::Damage(431))
                .next_damage_will_break(&items)
        );
        assert!(
            !elytra
                .clone()
                .with(Comp::Damage(431))
                .with(Comp::Unbreakable)
                .next_damage_will_break(&items)
        );
        assert!(
            elytra
                .clone()
                .with(Comp::MaxDamage(10))
                .with(Comp::Damage(9))
                .next_damage_will_break(&items)
        );
        assert!(
            !elytra
                .with(Comp::MaxDamage(0))
                .with(Comp::Damage(100))
                .next_damage_will_break(&items)
        );
    }

    fn glide_ready_driver() -> super::super::combat::test_support::Driver {
        use super::super::combat::test_support;
        let mut d = test_support::Driver::new();
        let elytra = d.instance.globals.items.get("elytra").unwrap();
        let p = &mut d.instance.players[0];
        p.inventory.items[38] = ItemStack::new(elytra, 1);
        p.on_ground = false;
        p.flying = false;
        p.flags = 0;
        p.pose = 3;
        d
    }

    #[test]
    fn cancelled_glide_toggle_keeps_flags_and_pose() {
        let mut d = glide_ready_driver();
        d.rules().cancel_glide = true;
        d.instance.start_gliding(0);
        let p = &d.instance.players[0];
        assert!(!p.gliding(), "a cancelled toggle must not set the gliding flag");
        assert_eq!(p.flags, 0);
        assert_eq!(
            p.pose, 3,
            "a cancelled toggle must not overwrite the current pose"
        );
    }

    #[test]
    fn accepted_glide_toggle_sets_flag_and_fall_flying_pose() {
        let mut d = glide_ready_driver();
        d.instance.start_gliding(0);
        let p = &d.instance.players[0];
        assert!(p.gliding(), "an accepted start sets the gliding flag");
        assert_eq!(p.pose, 1, "fall flying pose");
    }
}
