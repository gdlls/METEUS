//! Riptide release and the 20-tick auto-spin attack (`TridentItem`,
//! `LivingEntity.checkAutoSpinAttack`).

use super::Instance;
use crate::hooks as hk;
use crate::item::ItemStack;
use crate::physics;
use uuid::Uuid;

/// One living entity the auto-spin sweep can hit (`LivingEntity.checkAutoSpinAttack`).
#[derive(Clone, Copy)]
enum SpinVictim {
    Player(Uuid),
    Mob { uuid: Uuid, id: i32 },
}

impl Instance {
    /// `TridentItem.releaseUsing` with `trident_spin_attack_strength`: retain the item,
    /// damage it, fire the Paper event, then push and start the auto-spin state.
    pub(super) fn release_riptide(&mut self, i: usize, hand: i32, trident: ItemStack, level: i32) {
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            self.players[i].inventory.selected
        };
        let creative = self.players[i].game_mode == 1;
        let player = self.players[i].uuid();
        let mut spent = trident.clone();
        self.hurt_without_breaking(&mut spent, creative);
        if self.players[i].inventory.items[slot].same_item_same_components(&trident) {
            self.players[i].inventory.items[slot] = spent.clone();
        }

        let strength = 1.5 + 0.75 * (level - 1) as f32;
        let direction = mc_types::mth::view_vector(self.players[i].yaw, self.players[i].pitch);
        let length =
            (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]).sqrt();
        let velocity = [
            direction[0] / length * strength as f64,
            direction[1] / length * strength as f64,
            direction[2] / length * strength as f64,
        ];
        let mut event = hk::Riptide {
            player,
            item: spent.clone(),
            velocity,
            cancelled: false,
        };
        self.fire(&mut event);
        let Some(i) = self.index(player) else { return };
        if event.cancelled || !event.velocity.iter().all(|value| value.is_finite()) {
            return;
        }
        let current = self.players[i].living.velocity;
        self.set_velocity(
            player,
            [
                current[0] + event.velocity[0],
                current[1] + event.velocity[1],
                current[2] + event.velocity[2],
            ],
        );
        let Some(i) = self.index(player) else { return };
        let p = &mut self.players[i];
        p.spin_ticks = 20;
        p.spin_item = Some(spent);
        p.data_dirty = true;
        if p.on_ground {
            let movement = physics::collide(
                &self.world,
                &self.maps.blocks,
                physics::entity_box(p.pos, 0.6, p.height()),
                [0.0, 1.1999999, 0.0],
            );
            p.pos[1] += movement[1];
            p.tracker.needs_sync = true;
        }
        // The next tick's `beforeTravelBox` is the box after the launch lift.
        let p = &mut self.players[i];
        p.spin_previous_pos = p.pos;
        let pos = self.players[i].pos;
        let sound = format!("minecraft:item.trident.riptide_{}", level.clamp(1, 3));
        self.play_sound(pos, &sound, 7, 1.0, 1.0);
    }

    /// After the player's travel step, check the union of the previous and current boxes.
    /// The first accepted living hit stops the spin and reverses 20% of the velocity.
    pub(super) fn tick_riptide(&mut self, attacker: usize) {
        if self.players[attacker].spin_ticks <= 0 {
            return;
        }
        if self.players[attacker].living.dead {
            self.players[attacker].spin_ticks = 0;
            self.players[attacker].spin_item = None;
            self.players[attacker].data_dirty = true;
            return;
        }
        self.players[attacker].spin_ticks -= 1;
        let previous = self.players[attacker].spin_previous_pos;
        let current = self.players[attacker].pos;
        let height = self.players[attacker].height();
        let before = physics::entity_box(previous, 0.6, height);
        let after = physics::entity_box(current, 0.6, height);
        let area = [
            before[0].min(after[0]),
            before[1].min(after[1]),
            before[2].min(after[2]),
            before[3].max(after[3]),
            before[4].max(after[4]),
            before[5].max(after[5]),
        ];
        let uuid = self.players[attacker].uuid();
        let mut candidates: Vec<SpinVictim> = self
            .players
            .iter()
            .enumerate()
            .filter(|(index, player)| {
                *index != attacker
                    && !player.living.dead
                    && player.game_mode != 3
                    && !player.hidden_from.contains(&uuid)
                    && physics::intersects(&area, &physics::entity_box(player.pos, 0.6, player.height()))
            })
            .map(|(_, player)| SpinVictim::Player(player.uuid()))
            .collect();
        // `checkAutoSpinAttack` sweeps every `LivingEntity` inside the box, mobs included.
        candidates.extend(self.mobs.iter().filter_map(|mob| {
            (!mob.dead && !mob.removed && physics::intersects(&area, &mob.bounding_box())).then_some(
                SpinVictim::Mob {
                    uuid: mob.uuid,
                    id: mob.id,
                },
            )
        }));
        let candidate_count = candidates.len();
        let mut skipped = 0;
        for victim in candidates {
            let victim_uuid = match victim {
                SpinVictim::Player(victim) => victim,
                SpinVictim::Mob { uuid, .. } => uuid,
            };
            if matches!(victim, SpinVictim::Player(_)) && self.index(victim_uuid).is_none() {
                skipped += 1;
                continue;
            }
            let mut event = hk::SpinAttack {
                attacker: uuid,
                victim: victim_uuid,
                cancelled: false,
            };
            self.fire(&mut event);
            if event.cancelled {
                skipped += 1;
                continue;
            }
            let Some(attacker) = self.index(uuid) else { return };
            match victim {
                SpinVictim::Player(victim) => {
                    let Some(target) = self.index(victim) else {
                        continue;
                    };
                    self.attack(attacker, target);
                }
                SpinVictim::Mob { id, .. } => self.attack_entity(attacker, id),
            }
            if let Some(attacker) = self.index(uuid) {
                self.players[attacker].spin_ticks = 0;
                let velocity = self.players[attacker].living.velocity.map(|value| value * -0.2);
                self.set_velocity(uuid, velocity);
            }
            break;
        }
        let Some(attacker) = self.index(uuid) else { return };
        if skipped == candidate_count && self.players[attacker].living.horizontal_collision {
            self.players[attacker].spin_ticks = 0;
        }
        if self.players[attacker].spin_ticks <= 0 {
            self.players[attacker].spin_item = None;
            self.players[attacker].data_dirty = true;
        } else {
            self.players[attacker].spin_previous_pos = self.players[attacker].pos;
        }
    }
}
