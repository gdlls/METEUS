//! Shared 50 × 50 × 50 water arena, separate from isolated UNDERWATER matches.
use crate::arena::{self, Arena};
use crate::kits::{KitRegistry, apply_underwater_effects};
use crate::uhc::CombatTagMap;
use mc_types::BlockPos;
use meteus_sim::hooks::{Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const WORLD_NAME: &str = "underwater";
pub const MIN_XZ: i32 = -25;
pub const MAX_XZ: i32 = 26;
pub const MIN_Y: i32 = 9;
pub const MAX_Y: i32 = 60;

pub fn outside([x, y, z]: [f64; 3]) -> bool {
    let bounds = MIN_XZ as f64..(MAX_XZ + 1) as f64;
    !bounds.contains(&x) || !bounds.contains(&z) || !(MIN_Y as f64..(MAX_Y + 1) as f64).contains(&y)
}

pub fn shell(x: i32, y: i32, z: i32) -> bool {
    matches!(x, MIN_XZ | MAX_XZ) || matches!(z, MIN_XZ | MAX_XZ) || matches!(y, MIN_Y | MAX_Y)
}

#[derive(Default)]
pub struct UnderwaterState {
    pub kits: KitRegistry,
    pub combat_tag: CombatTagMap,
    pub kills: HashMap<Uuid, i32>,
    pub deaths: HashMap<Uuid, i32>,
    refresh: HashSet<Uuid>,
}

impl Arena for UnderwaterState {
    fn spawn(&mut self, _inst: &Instance) -> ([f64; 3], f32) {
        let angle =
            std::f64::consts::TAU * (Uuid::new_v4().as_u128() as u32 as f64 / (u32::MAX as f64 + 1.0));
        (
            [0.5 + angle.cos() * 16.0, 35.0, 0.5 + angle.sin() * 16.0],
            angle.to_degrees() as f32 + 90.0,
        )
    }
    fn tags(&mut self) -> &mut CombatTagMap {
        &mut self.combat_tag
    }
    fn equip(&self, inst: &mut Instance, p: Uuid) {
        if let Some(k) = self.kits.get("UNDERWATER") {
            k.apply(inst, p, None);
        }
    }
    fn record(&mut self, p: Uuid, killer: Option<Uuid>) {
        *self.deaths.entry(p).or_default() += 1;
        if let Some(k) = killer {
            *self.kills.entry(k).or_default() += 1;
        }
    }
    fn depart(&mut self, p: Uuid) {
        self.refresh.remove(&p);
    }
}

pub fn init(inst: &mut Instance) {
    let water = inst.block_table().state("minecraft:water", &[]).expect("water");
    let barrier = inst
        .block_table()
        .state("minecraft:barrier", &[])
        .expect("barrier");
    inst.generate_map(WORLD_NAME, |set| {
        for x in MIN_XZ..=MAX_XZ {
            for z in MIN_XZ..=MAX_XZ {
                for y in MIN_Y..=MAX_Y {
                    set(
                        BlockPos::new(x, y, z),
                        if shell(x, y, z) { barrier } else { water },
                    );
                }
            }
        }
    });
    inst.insert_resource(UnderwaterState::default());
}

pub fn install(r: &mut Registry) {
    arena::install::<UnderwaterState>(r);
    arena::protect(r);
    r.hooks.player_move.add(Priority::High, true, |inst, ev| {
        if outside(ev.to)
            && let Some((spot, _)) = inst.resource_scope(|inst, st: &mut UnderwaterState| st.spawn(inst))
        {
            ev.to = spot;
        }
    });
    r.hooks.resurrect.add(Priority::Monitor, true, |inst, ev| {
        if let Some(st) = inst.resource_mut::<UnderwaterState>() {
            st.refresh.insert(ev.player);
        }
    });
    r.hooks.tick.on(|inst, _| {
        let cleanup = inst.ticks() >= 20 && inst.ticks().is_multiple_of(10);
        let bottle = if cleanup {
            inst.item_table().get("minecraft:glass_bottle")
        } else {
            None
        };
        inst.resource_scope(|inst, st: &mut UnderwaterState| {
            for p in std::mem::take(&mut st.refresh) {
                if inst.is_alive(p) {
                    apply_underwater_effects(inst, p);
                }
            }
            for p in inst.players() {
                if inst.is_alive(p) && inst.position(p).is_some_and(outside) {
                    let (pos, yaw) = st.spawn(inst);
                    inst.teleport(p, pos, Some((yaw, 0.0)));
                }
                if let Some(id) = bottle
                    && let Some(inv) = inst.inventory_mut(p)
                {
                    for item in &mut inv.items {
                        if item.item == id {
                            *item = ItemStack::EMPTY;
                        }
                    }
                }
            }
            if let Some(id) = bottle {
                inst.discard_dropped_items(id);
            }
        });
    });
}
