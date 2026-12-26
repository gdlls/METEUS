//! UHC Open-World FFA (`pvp_uhc`): 500×500 border centered at `(0, -116)`, `Y=202` ceiling,
//! 10-minute reset via `Instance::reset_sections_to_template()`, 15s combat tag, golden head
//! consumption, and User Decision 9 blocked vanilla features (boats/minecarts, redstone circuits
//! while keeping TNT + adjacent `redstone_block` ignition, utility stations, bone-meal growth).

use crate::duel::{MatchSpawns, SpawnLoc};
use crate::kits::{KitRegistry, is_golden_head};
use mc_types::BlockPos;
use meteus_sim::hooks::{self as hk, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::profile::SimProfile;
use std::collections::HashMap;
use uuid::Uuid;

pub const WORLD_NAME: &str = "uhc_world";
pub const MAP_SIZE: i32 = 500;
pub const HALF_SIZE: i32 = MAP_SIZE / 2; // 250
pub const CENTER_X: i32 = 0;
pub const CENTER_Z: i32 = -116;
pub const MIN_Z: i32 = CENTER_Z - HALF_SIZE; // -366
pub const MAX_Z: i32 = CENTER_Z + HALF_SIZE; // 134
pub const MAX_Y: i32 = 202;
pub const RESET_INTERVAL_SECONDS: u64 = 600;
pub const RESET_INTERVAL_TICKS: u64 = RESET_INTERVAL_SECONDS * 20;
pub const COMBAT_TAG_TICKS: u64 = 15 * 20; // content/pvp/pvp.json combatTagSeconds
pub const GOLDEN_HEAD_COOLDOWN_TICKS: i32 = 10 * 20;

/// Checks if `[x, y, z]` is within the 500×500 `(0, -116)` border and `Y <= 202`.
pub fn is_within_bounds(x: f64, y: f64, z: f64) -> bool {
    let bx = x.floor() as i32;
    let by = y.floor() as i32;
    let bz = z.floor() as i32;
    (-HALF_SIZE..=HALF_SIZE).contains(&bx) && (MIN_Z..=MAX_Z).contains(&bz) && by <= MAX_Y
}

/// Decision 9: returns `true` if a block or item is blocked in UHC (boats/minecarts/redstone circuits/utility stations).
pub fn is_blocked_vehicle_item(item_name: &str) -> bool {
    let bare = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    bare.ends_with("_boat") || bare.ends_with("_raft") || bare.ends_with("minecart")
}

/// Decision 9: redstone circuit blocks blocked in UHC.
/// Note: `minecraft:redstone_block` is intentionally NOT in this list because TNT adjacent
/// to a `redstone_block` is used by PvP kits and explicitly kept by Decision 9.
pub fn is_blocked_redstone_circuit(name: &str) -> bool {
    let bare = name.strip_prefix("minecraft:").unwrap_or(name);
    matches!(
        bare,
        "piston"
            | "sticky_piston"
            | "dispenser"
            | "dropper"
            | "observer"
            | "hopper"
            | "redstone"
            | "redstone_wire"
            | "repeater"
            | "comparator"
            | "lever"
            | "tripwire_hook"
            | "daylight_detector"
            | "target"
            | "note_block"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "crafter"
            | "copper_bulb"
    ) || bare.ends_with("_button")
        || bare.ends_with("_pressure_plate")
}

/// Decision 9: utility stations that have no function / are blocked when interacted with in UHC.
pub fn is_blocked_utility_station(block_name: &str) -> bool {
    let bare = block_name.strip_prefix("minecraft:").unwrap_or(block_name);
    matches!(
        bare,
        "smithing_table"
            | "grindstone"
            | "stonecutter"
            | "loom"
            | "cartography_table"
            | "brewing_stand"
            | "composter"
    )
}

/// Decision 9: sapling/crop blocks where bone meal growth is disabled in UHC.
pub fn is_bone_meal_target_blocked(block_name: &str) -> bool {
    let bare = block_name.strip_prefix("minecraft:").unwrap_or(block_name);
    bare.ends_with("_sapling")
        || matches!(
            bare,
            "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "melon_stem"
                | "pumpkin_stem"
                | "sweet_berry_bush"
                | "cocoa"
                | "azalea"
                | "flowering_azalea"
                | "mangrove_propagule"
                | "cherry_sapling"
                | "bamboo"
                | "kelp"
        )
}

#[derive(Default)]
pub struct CombatTagMap {
    /// Player -> (last tick of the tag, who fought them last).
    entries: HashMap<Uuid, (u64, Option<Uuid>)>,
}

impl CombatTagMap {
    pub fn tag(&mut self, victim: Uuid, attacker: Uuid, now_tick: u64, duration_ticks: u64) {
        if victim == attacker {
            return;
        }
        let exp = now_tick + duration_ticks;
        self.entries.insert(victim, (exp, Some(attacker)));
        self.entries.insert(attacker, (exp, Some(victim)));
    }

    /// Whom a kill would be credited to.
    pub fn opponent(&self, player: Uuid, now_tick: u64) -> Option<Uuid> {
        let &(exp, opponent) = self.entries.get(&player)?;
        opponent.filter(|_| now_tick < exp)
    }

    pub fn remaining(&self, p: Uuid, now: u64) -> u64 {
        self.entries
            .get(&p)
            .map_or(0, |(expire, _)| expire.saturating_sub(now))
    }

    /// The dead are free at once. Their killer stays in combat, but nobody gets credit for
    /// them on account of the one they killed.
    pub fn finish(&mut self, victim: Uuid, killer: Option<Uuid>) {
        self.clear(victim);
        if let Some((_, opponent)) = killer.and_then(|k| self.entries.get_mut(&k))
            && *opponent == Some(victim)
        {
            *opponent = None;
        }
    }

    pub fn expire(&mut self, player: Uuid, now_tick: u64) {
        if self.remaining(player, now_tick) == 0 {
            self.clear(player);
        }
    }

    pub fn clear(&mut self, player: Uuid) {
        self.entries.remove(&player);
    }
}

/// Topmost block of a column that is safe to stand on, with room for a player above it.
fn safe_surface(inst: &Instance, x: i32, z: i32) -> Option<[f64; 3]> {
    (-50..=195)
        .rev()
        .find(|&y| is_safe_spot(inst, BlockPos::new(x, y + 1, z)))
        .map(|y| [f64::from(x) + 0.5, f64::from(y + 1), f64::from(z) + 0.5])
}

fn is_safe_spot(inst: &Instance, feet: BlockPos) -> bool {
    let blocks = inst.block_table();
    let at = |dy: i32| inst.block(BlockPos::new(feet.x, feet.y + dy, feet.z));
    let hazardous = matches!(
        blocks.block_of(at(-1)).name.as_str(),
        "minecraft:barrier" | "minecraft:magma_block" | "minecraft:cactus"
    );
    let dry = |state| !blocks.info(state).blocks_motion && !blocks.block_of(state).name.ends_with("lava");
    blocks.info(at(-1)).blocks_motion && !hazardous && dry(at(0)) && dry(at(1))
}

fn reset_ticks() -> u64 {
    crate::content::get().uhc_reset_seconds * 20
}

pub struct UhcState {
    pub kits: KitRegistry,
    pub spawn: [f64; 3],
    pub ticks_until_reset: u64,
    pub reset_count: u64,
    pub combat_tag: CombatTagMap,
    /// When a player was last told about the border.
    bounds_notice: HashMap<Uuid, u64>,
    pub kills: HashMap<Uuid, i32>,
    pub deaths: HashMap<Uuid, i32>,
    pub blocked_actions: u64,
}

impl Default for UhcState {
    fn default() -> Self {
        Self::new([0.5, 66.0, CENTER_Z as f64 + 0.5])
    }
}

impl UhcState {
    pub fn new(spawn: [f64; 3]) -> Self {
        Self {
            kits: KitRegistry::new(),
            spawn,
            ticks_until_reset: reset_ticks(),
            reset_count: 0,
            combat_tag: CombatTagMap::default(),
            bounds_notice: HashMap::new(),
            kills: HashMap::new(),
            deaths: HashMap::new(),
            blocked_actions: 0,
        }
    }

    /// Around the middle of the map, a step further for everybody who is there already; or
    /// somewhere on the surface, well inside the border, when that place is built over.
    pub fn arrival(&self, inst: &Instance) -> [f64; 3] {
        let [x, y, z] = self.spawn;
        let center = SpawnLoc { x, y, z, yaw: 0.0 };
        let near = MatchSpawns::ffa_cluster(center, inst.players().len());
        let feet = |p: [f64; 3]| {
            let [x, y, z] = p.map(|v| v.floor() as i32);
            BlockPos::new(x, y, z)
        };
        for spot in [near.pos(), center.pos()] {
            if is_safe_spot(inst, feet(spot)) {
                return spot;
            }
        }
        let inner = (MAP_SIZE - 100) as u128;
        (0..25)
            .find_map(|_| {
                let dice = Uuid::new_v4().as_u128();
                let x = -HALF_SIZE + 50 + (dice % inner) as i32;
                let z = MIN_Z + 50 + ((dice >> 64) % inner) as i32;
                safe_surface(inst, x, z)
            })
            .unwrap_or(center.pos())
    }

    /// Resets the UHC world in O(edited_chunks) by re-sharing `Arc<Chunk>` sections from `Template`.
    pub fn trigger_reset(&mut self, inst: &mut Instance) -> usize {
        self.ticks_until_reset = reset_ticks();
        self.reset_count += 1;
        let reset_chunks = inst.reset_sections_to_template();
        inst.clear_all_entities();
        // Tunnels and dug-in shelters are solid ground again.
        for p in inst.players() {
            crate::arena::unstick(inst, p);
        }
        inst.broadcast_message(&crate::duel::hall::text(inst, "uhc.resetting", &[]));
        reset_chunks
    }
}

pub fn init_uhc(inst: &mut Instance) {
    inst.use_map("uhc_world").expect("validated uhc_world map");
    inst.set_world_border(CENTER_X as f64, CENTER_Z as f64, MAP_SIZE as f64);
    let mut st = UhcState::default();
    if let Some(spot) = safe_surface(inst, CENTER_X, CENTER_Z) {
        st.spawn = spot;
    }
    inst.insert_resource(st);
}

pub fn uhc_profile() -> SimProfile {
    let mut p = crate::arena::profile(SimProfile::uhc());
    p.rules.locator_bar = true;
    p.rules.natural_regeneration = false;
    p
}

impl crate::arena::Arena for UhcState {
    fn tags(&mut self) -> &mut CombatTagMap {
        &mut self.combat_tag
    }
    fn spawn(&mut self, inst: &Instance) -> ([f64; 3], f32) {
        (self.arrival(inst), 0.0)
    }
    fn equip(&self, inst: &mut Instance, p: Uuid) {
        if let Some(k) = self.kits.get("UHC") {
            k.apply(inst, p, None);
            // Hearts come back only from apples and heads in the open world.
            let rules = crate::duel::DuelSettings {
                natural_regen: false,
                ..crate::duel::DuelSettings::from_kit(k, 1)
            };
            k.apply_rules(inst, p, &rules);
        }
    }
    fn record(&mut self, p: Uuid, killer: Option<Uuid>) {
        *self.deaths.entry(p).or_default() += 1;
        if let Some(k) = killer {
            *self.kills.entry(k).or_default() += 1;
        }
    }
    fn depart(&mut self, p: Uuid) {
        self.bounds_notice.remove(&p);
    }
}

pub fn install_uhc_hooks(r: &mut Registry) {
    crate::arena::install::<UhcState>(r);
    r.hooks.player_move.add(Priority::High, false, |inst, ev| {
        let inside = |[x, y, z]: [f64; 3]| is_within_bounds(x, y, z);
        if inside(ev.to) {
            return;
        }
        let p = ev.player;
        if inside(ev.from) {
            ev.cancelled = true;
        } else if let Some(st) = inst.resource::<UhcState>() {
            // Already outside: back to the surface instead of holding them there.
            ev.to = st.arrival(inst);
        }
        let now = inst.ticks();
        let told = inst.resource_mut::<UhcState>().is_some_and(|st| {
            let last = st.bounds_notice.get(&p).copied();
            let recent = last.is_some_and(|at| now.saturating_sub(at) < 20);
            if !recent {
                st.bounds_notice.insert(p, now);
            }
            recent
        });
        if !told {
            let line = crate::duel::hall::text(inst, "uhc.bounds", &[]);
            if let Some(mut hud) = inst.hud(p) {
                hud.action_bar(&line);
            }
        }
    });

    r.hooks.block_place.add(Priority::High, false, |inst, ev| {
        let pos = ev.pos;
        if !is_within_bounds(pos.x as f64, pos.y as f64, pos.z as f64) {
            ev.cancelled = true;
            return;
        }
        let name = inst.block_table().block_of(ev.state).name.clone();
        if is_blocked_redstone_circuit(&name) {
            ev.cancelled = true;
            inst.resource_scope(|_, st: &mut UhcState| {
                st.blocked_actions += 1;
            });
            return;
        }
        // Keep Decision 9 TNT + adjacent redstone_block auto-ignition active.
        let (redstone_blk, tnt_blk, air_blk) = {
            let blocks = inst.block_table();
            (
                blocks.state("minecraft:redstone_block", &[]),
                blocks.state("minecraft:tnt", &[]),
                blocks.state("minecraft:air", &[]),
            )
        };
        if let (Some(rb), Some(tb), Some(air)) = (redstone_blk, tnt_blk, air_blk) {
            let dirs = [
                (1, 0, 0),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ];
            if name == "minecraft:tnt" {
                let adj_rb = dirs
                    .iter()
                    .any(|(dx, dy, dz)| inst.block(BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz)) == rb);
                if adj_rb {
                    ev.cancelled = true;
                    if inst.game_mode(ev.player) != Some(1)
                        && let Some(inv) = inst.inventory_mut(ev.player)
                    {
                        let idx = if ev.hand == 1 {
                            meteus_sim::menu::OFFHAND
                        } else {
                            inv.selected
                        };
                        if !inv.items[idx].is_empty() {
                            inv.items[idx].count -= 1;
                            if inv.items[idx].count <= 0 {
                                inv.items[idx] = meteus_sim::item::ItemStack::EMPTY;
                            }
                        }
                    }
                    inst.spawn_tnt(
                        [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5],
                        Some(ev.player),
                        Some(80),
                    );
                }
            } else if name == "minecraft:redstone_block" {
                for (dx, dy, dz) in dirs {
                    let nb = BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz);
                    if inst.block(nb) == tb {
                        inst.place(nb, air);
                        inst.spawn_tnt(
                            [nb.x as f64 + 0.5, nb.y as f64, nb.z as f64 + 0.5],
                            Some(ev.player),
                            Some(80),
                        );
                    }
                }
            }
        }
    });

    r.hooks.interact.add(Priority::High, false, |inst, ev| {
        let player = ev.player;
        let items = inst.item_table();

        // Check utility stations & bone meal targets on block click.
        if let Some(pos) = ev.pos
            && ev.action == hk::InteractAction::RightClickBlock
        {
            let bstate = inst.block(pos);
            let bname = inst.block_table().block_of(bstate).name.clone();
            if is_blocked_utility_station(&bname) || is_blocked_redstone_circuit(&bname) {
                ev.cancelled = true;
                inst.resource_scope(|_, st: &mut UhcState| {
                    st.blocked_actions += 1;
                });
                return;
            }
            let held_name = inst
                .inventory(player)
                .map(|inv| {
                    let s = if ev.hand == 1 {
                        &inv.items[meteus_sim::menu::OFFHAND]
                    } else {
                        &inv.items[inv.selected]
                    };
                    if s.is_empty() {
                        String::new()
                    } else {
                        items.info(s.item).name.clone()
                    }
                })
                .unwrap_or_default();
            if held_name == "minecraft:bone_meal" && is_bone_meal_target_blocked(&bname) {
                ev.cancelled = true;
                inst.resource_scope(|_, st: &mut UhcState| {
                    st.blocked_actions += 1;
                });
                return;
            }
        }

        // Check blocked boat/minecart item use & golden head right-click consumption.
        let (slot_idx, stack_opt) = match inst.inventory(player) {
            Some(inv) => {
                let idx = if ev.hand == 1 {
                    meteus_sim::menu::OFFHAND
                } else {
                    inv.selected
                };
                (idx, Some(inv.items[idx].clone()))
            }
            None => (0, None),
        };
        let Some(stack) = stack_opt else { return };
        if stack.is_empty() {
            return;
        }
        let iname = items.info(stack.item).name.clone();
        if is_blocked_vehicle_item(&iname) {
            ev.cancelled = true;
            inst.resource_scope(|_, st: &mut UhcState| {
                st.blocked_actions += 1;
            });
            return;
        }
        if matches!(
            ev.action,
            hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
        ) && is_golden_head(&stack)
        {
            ev.cancelled = true;
            crate::kits::eat_golden_head(inst, player, slot_idx);
        }
    });

    r.hooks.tick.on(|inst, _| {
        inst.resource_scope(|inst, st: &mut UhcState| {
            if st.ticks_until_reset <= 1 {
                let _ = st.trigger_reset(inst);
            } else {
                st.ticks_until_reset -= 1;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meteus_runtime::Runnable;

    #[test]
    fn reset_lifts_players_out_of_restored_ground() {
        let mut inst = crate::test_support::spawn_instance(
            "pvp_uhc",
            crate::setup_uhc(),
            ([0.5, 66.0, CENTER_Z as f64 + 0.5], 0.0),
        );
        let p = crate::test_support::attach(&mut inst, "UhcMiner");
        let [x, y, z] = inst.position(p).unwrap().map(|v| v.floor() as i32);
        // The first solid three blocks below the surface make a buried shelter.
        let solid = |inst: &Instance, y: i32| {
            let s = inst.block(BlockPos::new(x, y, z));
            inst.block_table().info(s).blocks_motion
        };
        let floor = (-50..y - 3)
            .rev()
            .find(|&y| solid(&inst, y) && solid(&inst, y + 1))
            .unwrap();
        for dy in 0..2 {
            inst.place(BlockPos::new(x, floor + dy, z), mc_data::blocks::BlockState::AIR);
        }
        inst.teleport(
            p,
            [f64::from(x) + 0.5, f64::from(floor), f64::from(z) + 0.5],
            None,
        );
        inst.resource_scope(|inst, st: &mut UhcState| st.trigger_reset(inst));
        let feet = inst.position(p).unwrap()[1].floor() as i32;
        assert!(solid(&inst, floor), "the map is back");
        assert!(
            !solid(&inst, feet) && !solid(&inst, feet + 1),
            "standing at {feet}"
        );
    }

    fn world() -> Instance {
        crate::test_support::spawn_instance(
            "pvp_uhc",
            crate::setup_uhc(),
            ([0.5, 66.0, CENTER_Z as f64 + 0.5], 0.0),
        )
    }

    fn hurt(inst: &mut Instance, attacker: Uuid, victim: Uuid) -> bool {
        let mut hit = meteus_sim::hooks::EntityDamage {
            victim,
            attacker: Some(attacker),
            damage_type: "minecraft:player_attack".into(),
            damage: 1.0,
            final_damage: 1.0,
            cancelled: false,
        };
        inst.fire(&mut hit);
        !hit.cancelled
    }

    #[test]
    fn arrivals_stand_safely_around_the_middle_or_elsewhere_on_the_surface() {
        let mut inst = world();
        let center = inst.resource::<UhcState>().unwrap().spawn;
        let feet = |p: [f64; 3]| {
            let [x, y, z] = p.map(|v| v.floor() as i32);
            BlockPos::new(x, y, z)
        };
        let mut seen = std::collections::HashSet::new();
        for i in 0..6 {
            let p = crate::test_support::attach(&mut inst, &format!("Arrive{i}"));
            let pos = inst.position(p).unwrap();
            seen.insert(pos.map(|v| (v * 10.0).round() as i64));
            assert!(is_within_bounds(pos[0], pos[1], pos[2]));
        }
        assert!(seen.len() > 1, "not all on one block");
        // The middle is built over: somebody new comes down 50 blocks or more inside the border.
        let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
        let c = feet(center);
        for dx in -4..=4 {
            for dz in -4..=4 {
                for y in c.y - 4..c.y + 6 {
                    inst.place(BlockPos::new(c.x + dx, y, c.z + dz), stone);
                }
            }
        }
        for _ in 0..10 {
            let spot = inst.resource::<UhcState>().unwrap().arrival(&inst);
            assert!(is_safe_spot(&inst, feet(spot)), "{spot:?}");
            assert!((spot[0] - center[0]).hypot(spot[2] - center[2]) > 3.0);
            assert!(spot[0].abs() <= 200.0 && (spot[2] - f64::from(CENTER_Z)).abs() <= 200.0);
        }
    }

    #[test]
    fn a_kill_keeps_the_own_tag_but_ends_the_credit_and_logging_off_counts() {
        let mut inst = world();
        let [a, b, c] = ["TagA", "TagB", "TagC"].map(|n| crate::test_support::attach(&mut inst, n));
        let stats = |inst: &Instance, p: Uuid| {
            let st = inst.resource::<UhcState>().unwrap();
            (
                st.kills.get(&p).copied().unwrap_or(0),
                st.deaths.get(&p).copied().unwrap_or(0),
            )
        };
        assert!(hurt(&mut inst, a, b));
        inst.resource_scope(|inst, st: &mut UhcState| {
            crate::arena::Arena::defeat(st, inst, b, None);
        });
        assert_eq!((stats(&inst, a), stats(&inst, b)), ((1, 0), (0, 1)));
        assert!(crate::arena::tag_time(&inst, a) > 0);
        assert_eq!(crate::arena::tag_time(&inst, b), 0);
        // Leaving now is a death, but not one for the player who was killed.
        inst.push_input(meteus_sim::InMsg::Disconnected { player: a });
        inst.drain();
        assert_eq!(stats(&inst, a).1, 1);
        assert_eq!(stats(&inst, b).0, 0);
        assert!(hurt(&mut inst, b, c));
        inst.push_input(meteus_sim::InMsg::Disconnected { player: c });
        inst.drain();
        assert_eq!((stats(&inst, b).0, stats(&inst, c).1), (1, 1));
    }

    #[test]
    fn members_of_a_party_do_not_hurt_each_other() {
        let mut inst = world();
        let [a, b, c] = ["PalA", "PalB", "PalC"].map(|n| crate::test_support::attach(&mut inst, n));
        {
            let ctx = crate::network::context(&inst);
            let mut hub = ctx.hub.lock();
            let rank = hub.rank(a);
            hub.parties.invite(a, rank, b, true, false, true, 0).unwrap();
            hub.parties.accept(b, a, 1).unwrap();
        }
        assert!(!hurt(&mut inst, a, b));
        assert_eq!(crate::arena::tag_time(&inst, a), 0, "and it is no combat");
        assert!(hurt(&mut inst, a, c));
    }

    #[test]
    fn hearts_do_not_come_back_by_themselves() {
        let mut inst = world();
        let p = crate::test_support::attach(&mut inst, "Hungry");
        inst.set_health(p, 10.0);
        inst.set_food(p, 20, 20.0);
        for _ in 0..200 {
            inst.tick();
        }
        assert!(inst.health(p).unwrap() <= 10.0);
    }

    #[test]
    fn the_combat_tag_lasts_fifteen_seconds() {
        assert_eq!(COMBAT_TAG_TICKS, 15 * 20);
        let mut inst = crate::test_support::spawn_instance(
            "pvp_uhc",
            crate::setup_uhc(),
            ([0.5, 66.0, CENTER_Z as f64 + 0.5], 0.0),
        );
        let attacker = crate::test_support::attach(&mut inst, "UhcTagA");
        let victim = crate::test_support::attach(&mut inst, "UhcTagB");
        let mut hit = meteus_sim::hooks::EntityDamage {
            victim,
            attacker: Some(attacker),
            damage_type: "minecraft:player_attack".into(),
            damage: 1.0,
            final_damage: 1.0,
            cancelled: false,
        };
        inst.fire(&mut hit);
        assert_eq!(crate::arena::tag_time(&inst, victim), COMBAT_TAG_TICKS);
        for _ in 0..COMBAT_TAG_TICKS - 1 {
            inst.tick();
        }
        assert!(crate::arena::tag_time(&inst, victim) > 0);
        inst.tick();
        assert_eq!(crate::arena::tag_time(&inst, victim), 0);
    }
}
