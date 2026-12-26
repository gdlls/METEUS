//! POT Arena (`pvp_pot`): random spawns out of the list of `POTService.java`, falling below
//! `voidY = 20.0` leads back to one, DPOT/NPOT kit application & refill, and the combat tag.

use crate::arena::{self, Arena};
use crate::kits::KitRegistry;
use crate::uhc::CombatTagMap;
use meteus_sim::hooks::Registry;
use meteus_sim::instance::Instance;
use meteus_sim::profile::SimProfile;
use std::collections::HashMap;
use uuid::Uuid;

pub const VOID_Y: f64 = 20.0;

pub const SPAWN_POINTS: [[f64; 3]; 15] = [
    [19.5, 68.0, -6.5],
    [36.5, 68.0, -3.5],
    [46.5, 71.0, 15.5],
    [-7.5, 68.0, -9.5],
    [-35.5, 72.0, 0.0],
    [-26.5, 68.0, 9.5],
    [-21.5, 69.0, -5.5],
    [8.5, 74.0, -14.5],
    [-17.5, 74.0, -2.5],
    [3.5, 74.0, 4.5],
    [20.5, 69.0, 10.5],
    [23.5, 68.0, 18.5],
    [34.5, 68.0, -13.5],
    [9.5, 69.0, 15.5],
    [9.5, 68.0, 5.5],
];

#[derive(Default)]
pub struct PotState {
    pub kits: KitRegistry,
    pub selected_kit: HashMap<Uuid, String>,
    pub combat_tag: CombatTagMap,
    pub kills: HashMap<Uuid, i32>,
    pub deaths: HashMap<Uuid, i32>,
}

fn random_spawn() -> [f64; 3] {
    SPAWN_POINTS[(Uuid::new_v4().as_u128() % SPAWN_POINTS.len() as u128) as usize]
}

impl PotState {
    pub fn give_pot_kit(&self, inst: &mut Instance, player: Uuid) {
        let id = self
            .selected_kit
            .get(&player)
            .map(String::as_str)
            .filter(|k| *k == "NPOT" || *k == "DPOT")
            .unwrap_or("DPOT");
        if let Some(k) = self.kits.get(id) {
            k.apply(inst, player, None);
        }
    }
}

pub fn init_pot(inst: &mut Instance) {
    inst.use_map("POT").expect("validated POT map");
    inst.insert_resource(PotState::default());
}

pub fn pot_profile() -> SimProfile {
    let mut p = arena::profile(SimProfile::pvp());
    p.rules.locator_bar = true;
    p
}

impl Arena for PotState {
    fn tags(&mut self) -> &mut CombatTagMap {
        &mut self.combat_tag
    }
    fn spawn(&mut self, _inst: &Instance) -> ([f64; 3], f32) {
        (random_spawn(), 0.0)
    }
    fn equip(&self, inst: &mut Instance, p: Uuid) {
        self.give_pot_kit(inst, p);
    }
    fn record(&mut self, p: Uuid, killer: Option<Uuid>) {
        *self.deaths.entry(p).or_default() += 1;
        if let Some(k) = killer {
            *self.kills.entry(k).or_default() += 1;
        }
    }
    fn depart(&mut self, p: Uuid) {
        self.selected_kit.remove(&p);
    }
}

pub fn install_pot_hooks(r: &mut Registry) {
    arena::install::<PotState>(r);
    arena::protect(r);
    r.hooks.tick.on(|inst, _| {
        let void_y = crate::content::get().void_y;
        for p in inst.players() {
            if inst.is_alive(p) && inst.position(p).is_some_and(|pos| pos[1] < void_y) {
                inst.clear_hazards(p);
                inst.set_velocity(p, [0.0; 3]);
                inst.teleport(p, random_spawn(), None);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meteus_runtime::Runnable;

    #[test]
    fn falling_off_the_pot_arena_leads_back_without_a_death() {
        let mut inst =
            crate::test_support::spawn_instance("pvp_pot", crate::setup_pot(), (SPAWN_POINTS[0], 0.0));
        let p = crate::test_support::attach(&mut inst, "PotVoid");
        assert!(SPAWN_POINTS.contains(&inst.position(p).unwrap()));
        inst.teleport(p, [0.0, 20.5, 0.0], None);
        inst.tick();
        assert!(inst.position(p).unwrap()[1] > 19.0, "still falling");
        inst.teleport(p, [0.0, VOID_Y - 1.0, 0.0], None);
        inst.tick();
        assert!(SPAWN_POINTS.contains(&inst.position(p).unwrap()));
        assert!(inst.resource::<PotState>().unwrap().deaths.is_empty());
        let seen: std::collections::HashSet<_> = (0..200).map(|_| random_spawn().map(f64::to_bits)).collect();
        assert_eq!(seen.len(), SPAWN_POINTS.len(), "every spawn point is used");
    }
}
