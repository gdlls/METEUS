//! UHC Open-World FFA (`pvp_uhc`): 500×500 border centered at `(0, -116)`, `Y=202` ceiling,
//! 10-minute reset via `Instance::reset_sections_to_template()`, 5s combat tag, golden head
//! consumption, and User Decision 9 blocked vanilla features (boats/minecarts, redstone circuits
//! while keeping TNT + adjacent `redstone_block` ignition, utility stations, bone-meal growth).

use crate::kits::{KitRegistry, is_golden_head};
use mc_text::Component;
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
pub const COMBAT_TAG_TICKS: u64 = 5 * 20; // 5s (`docs/SCOPE.md` "5초 전투 태그", content/pvp/pvp.json combatTagSeconds)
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
    /// Player -> `(expire_tick, last_opponent)`.
    entries: HashMap<Uuid, (u64, Uuid)>,
}

impl CombatTagMap {
    pub fn tag(&mut self, victim: Uuid, attacker: Uuid, now_tick: u64, duration_ticks: u64) {
        if victim == attacker {
            return;
        }
        let exp = now_tick + duration_ticks;
        self.entries.insert(victim, (exp, attacker));
        self.entries.insert(attacker, (exp, victim));
    }

    pub fn in_combat(&mut self, player: Uuid, now_tick: u64) -> Option<Uuid> {
        let &(exp, opp) = self.entries.get(&player)?;
        if now_tick >= exp {
            self.entries.remove(&player);
            return None;
        }
        Some(opp)
    }

    pub fn remaining(&self, p: Uuid, now: u64) -> u64 {
        self.entries
            .get(&p)
            .map_or(0, |(expire, _)| expire.saturating_sub(now))
    }

    pub fn finish(&mut self, victim: Uuid, killer: Option<Uuid>) {
        self.clear(victim);
        if let Some(k) = killer
            && self.entries.get(&k).is_some_and(|(_, p)| *p == victim)
        {
            self.clear(k);
        }
    }

    pub fn clear(&mut self, player: Uuid) {
        self.entries.remove(&player);
    }
}

pub struct UhcState {
    pub kits: KitRegistry,
    pub spawn: [f64; 3],
    pub ticks_until_reset: u64,
    pub reset_count: u64,
    pub combat_tag: CombatTagMap,
    pub last_golden_head: HashMap<Uuid, u64>,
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
            ticks_until_reset: RESET_INTERVAL_TICKS,
            reset_count: 0,
            combat_tag: CombatTagMap::default(),
            last_golden_head: HashMap::new(),
            kills: HashMap::new(),
            deaths: HashMap::new(),
            blocked_actions: 0,
        }
    }

    /// Resets the UHC world in O(edited_chunks) by re-sharing `Arc<Chunk>` sections from `Template`.
    pub fn trigger_reset(&mut self, inst: &mut Instance) -> usize {
        self.ticks_until_reset = RESET_INTERVAL_TICKS;
        self.reset_count += 1;
        let reset_chunks = inst.reset_sections_to_template();
        inst.clear_all_entities();
        // Tunnels and dug-in shelters are solid ground again.
        for p in inst.players() {
            crate::arena::unstick(inst, p);
        }
        inst.broadcast_message(&mc_text::minimessage::parse(
            "<gold><bold>[난투장]</bold></gold> <green>맵이 초기화되었습니다. 모든 지형과 구조물이 복원되었습니다.</green>",
        ));
        reset_chunks
    }
}

pub fn init_uhc(inst: &mut Instance) {
    inst.use_map("uhc_world").expect("validated uhc_world map");
    inst.set_world_border(CENTER_X as f64, CENTER_Z as f64, MAP_SIZE as f64);
    let mut st = UhcState::default();
    // The baked seed determines the surface. Never put the player inside a copied block.
    for y in (-60..MAX_Y - 1).rev() {
        let state = inst.block(BlockPos::new(CENTER_X, y, CENTER_Z));
        let name = &inst.block_table().block_of(state).name;
        if !matches!(
            name.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        ) {
            st.spawn[1] = f64::from(y + 1);
            break;
        }
    }
    inst.insert_resource(st);
}

pub fn uhc_profile() -> SimProfile {
    let mut p = crate::arena::profile(SimProfile::uhc());
    p.rules.locator_bar = true;
    p
}

impl crate::arena::Arena for UhcState {
    fn tags(&mut self) -> &mut CombatTagMap {
        &mut self.combat_tag
    }
    fn spawn(&mut self) -> ([f64; 3], f32) {
        (self.spawn, 0.0)
    }
    fn equip(&self, inst: &mut Instance, p: Uuid) {
        if let Some(k) = self.kits.get("UHC") {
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
        self.last_golden_head.remove(&p);
    }
}

pub fn install_uhc_hooks(r: &mut Registry) {
    crate::arena::install::<UhcState>(r);
    r.hooks.item_drop.on(|inst, ev| {
        if !matches!(
            inst.item_table().info(ev.stack.item).name.as_str(),
            "minecraft:glass_bottle" | "minecraft:bowl"
        ) {
            ev.cancelled = true;
        }
    });
    r.hooks.item_pickup.on(|_, ev| {
        ev.cancelled = true;
    });
    r.hooks.player_move.add(Priority::High, false, |inst, ev| {
        if !is_within_bounds(ev.to[0], ev.to[1], ev.to[2]) {
            ev.cancelled = true;
            // Fires for every refused movement packet: the action bar, not a chat line each.
            if let Some(mut hud) = inst.hud(ev.player) {
                hud.action_bar(
                    &Component::text("월드 경계(500x500)와 높이 제한(Y=202) 밖으로 나갈 수 없습니다.")
                        .color(mc_text::Named::Red),
                );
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
            if inst.has_cooldown(player, stack.item) {
                let rem = inst.cooldown_remaining(player, stack.item);
                if let Some(mut hud) = inst.hud(player) {
                    hud.action_bar(&mc_text::minimessage::parse(&format!(
                        "<red>골든 헤드 재사용 대기 중: {:.1}초</red>",
                        rem as f64 / 20.0
                    )));
                }
                inst.sound_to(player, "minecraft:block.note_block.bass", 0.8, 1.0);
                return;
            }
            let now = inst.ticks();
            let ready = inst
                .resource_scope(|_, st: &mut UhcState| {
                    if let Some(&last) = st.last_golden_head.get(&player)
                        && now.saturating_sub(last) < GOLDEN_HEAD_COOLDOWN_TICKS as u64
                    {
                        return false;
                    }
                    st.last_golden_head.insert(player, now);
                    true
                })
                .unwrap_or(false);
            if !ready {
                return;
            }
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[slot_idx].count -= 1;
                if inv.items[slot_idx].count <= 0 {
                    inv.items[slot_idx] = meteus_sim::item::ItemStack::EMPTY;
                }
            }
            inst.add_effect(player, "minecraft:regeneration", 1, 100);
            inst.add_effect(player, "minecraft:absorption", 0, 2400);
            inst.set_cooldown(player, stack.item, GOLDEN_HEAD_COOLDOWN_TICKS);
            inst.sound_to(player, "minecraft:entity.player.burp", 1.0, 1.2);
            inst.sound_to(player, "minecraft:item.totem.use", 0.35, 1.8);
            if let Some(mut hud) = inst.hud(player) {
                hud.action_bar(&mc_text::minimessage::parse(
                    "<gold><bold>골든 헤드</bold>를 섭취했습니다! <gray>(재생 II 5초, 흡수 I 2분)</gray></gold>",
                ));
            }
        }
    });

    r.hooks.tick.on(|inst, _| {
        inst.resource_scope(|inst, st: &mut UhcState| {
            if st.ticks_until_reset <= 1 {
                let _ = st.trigger_reset(inst);
            } else {
                st.ticks_until_reset -= 1;
                match st.ticks_until_reset {
                    1200 => inst.broadcast_message(&mc_text::minimessage::parse(
                        "<yellow>[난투장] <white>1분</white> 후 맵이 초기화됩니다.</yellow>",
                    )),
                    600 => inst.broadcast_message(&mc_text::minimessage::parse(
                        "<yellow>[난투장] <white>30초</white> 후 맵이 초기화됩니다.</yellow>",
                    )),
                    200 | 100 | 60 | 40 | 20 => {
                        inst.broadcast_message(&mc_text::minimessage::parse(&format!(
                            "<yellow>[난투장] <white>{}초</white> 후 맵이 초기화됩니다.</yellow>",
                            st.ticks_until_reset / 20
                        )))
                    }
                    _ => {}
                }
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

    #[test]
    fn uhc_combat_tag_matches_contract_five_seconds() {
        assert_eq!(COMBAT_TAG_TICKS, 5 * 20);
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
