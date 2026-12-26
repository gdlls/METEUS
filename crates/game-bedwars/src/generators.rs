//! Hypixel-standard BedWars generator timings & 50-minute progression timeline (Decision 6).

use crate::content::{ArenaGroup, LocationDef};
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use std::collections::HashSet;

/// Exact island generator ticks & caps for a given mode & forge level (`0..=4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IslandGenSpec {
    pub iron_ticks: u64,
    pub iron_cap: i32,
    pub gold_ticks: u64,
    pub gold_cap: i32,
    pub emerald_ticks: Option<u64>,
    pub emerald_cap: i32,
}

pub fn island_spec(group: ArenaGroup, forge_level: u8) -> IslandGenSpec {
    let base_iron = if group == ArenaGroup::OneVsOne { 7 } else { 14 }; // 0.7s (1v1 = 2x)
    let base_gold = 150; // 7.5s
    match forge_level {
        0 => IslandGenSpec {
            iron_ticks: base_iron,
            iron_cap: 48,
            gold_ticks: base_gold,
            gold_cap: 16,
            emerald_ticks: None,
            emerald_cap: 0,
        },
        1 => IslandGenSpec {
            iron_ticks: ((base_iron as f64 / 1.5).round() as u64).max(1),
            iron_cap: 48,
            gold_ticks: ((base_gold as f64 / 1.5).round() as u64).max(1),
            gold_cap: 16,
            emerald_ticks: None,
            emerald_cap: 0,
        },
        2 => IslandGenSpec {
            iron_ticks: (base_iron / 2).max(1),
            iron_cap: 48,
            gold_ticks: (base_gold / 2).max(1),
            gold_cap: 16,
            emerald_ticks: None,
            emerald_cap: 0,
        },
        3 => IslandGenSpec {
            iron_ticks: (base_iron / 2).max(1),
            iron_cap: 48,
            gold_ticks: (base_gold / 2).max(1),
            gold_cap: 16,
            emerald_ticks: Some(600), // 30s
            emerald_cap: 2,
        },
        _ => IslandGenSpec {
            iron_ticks: ((base_iron as f64 / 3.0).round() as u64).max(1),
            iron_cap: 64,
            gold_ticks: (base_gold / 3).max(1),
            gold_cap: 24,
            emerald_ticks: Some(300), // 15s
            emerald_cap: 4,
        },
    }
}

/// Forge upgrade diamond cost (`[I, II, III, IV]`) by team group.
pub fn forge_cost(group: ArenaGroup, next_level: u8) -> i32 {
    let idx = next_level.saturating_sub(1).min(3) as usize;
    if group.is_four_team() {
        [4, 8, 12, 16][idx]
    } else {
        [2, 4, 6, 8][idx]
    }
}

/// Global diamond generator interval & cap (Hypixel: 30 / 23 / 11.2s; cap 4 or 8).
pub fn diamond_spec(group: ArenaGroup, tier: u8) -> (u64, i32) {
    let ticks = match tier {
        0 | 1 => 600,
        2 => 460,
        _ => 224,
    };
    let cap = if group.is_four_team() { 8 } else { 4 };
    (ticks, cap)
}

/// Global emerald generator interval & cap.
pub fn emerald_spec(group: ArenaGroup, tier: u8) -> (u64, i32) {
    if group.is_four_team() {
        let ticks = match tier {
            0 | 1 => 1100, // 55s
            2 => 800,      // 40s
            _ => 548,      // 27.4s
        };
        (ticks, 6)
    } else {
        let ticks = match tier {
            0 | 1 => 1300, // 65s
            2 => 1000,     // 50s
            _ => 700,      // 35s
        };
        (ticks, 2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineEvent {
    DiamondII,
    EmeraldII,
    DiamondIII,
    EmeraldIII,
    BedDestruction,
    SuddenDeath,
    ExtraDragon,
    GameEnd,
}

impl TimelineEvent {
    pub fn at_second(self) -> u64 {
        match self {
            Self::DiamondII => 6 * 60,
            Self::EmeraldII => 12 * 60,
            Self::DiamondIII => 18 * 60,
            Self::EmeraldIII => 24 * 60,
            Self::BedDestruction => 30 * 60,
            Self::SuddenDeath => 40 * 60,
            Self::ExtraDragon => 45 * 60,
            Self::GameEnd => 50 * 60,
        }
    }

    /// `event.*` key of `content/lang/bedwars.toml`.
    pub fn lang_key(self) -> &'static str {
        match self {
            Self::DiamondII => "event.diamond_generator_tier_ii",
            Self::EmeraldII => "event.emerald_generator_tier_ii",
            Self::DiamondIII => "event.diamond_generator_tier_iii",
            Self::EmeraldIII => "event.emerald_generator_tier_iii",
            Self::BedDestruction => "event.beds_destroy",
            Self::SuddenDeath | Self::ExtraDragon => "event.ender_dragon",
            Self::GameEnd => "event.game_end",
        }
    }

    /// `sounds.yml` path; `game-end` is played by the end of the match itself.
    pub fn sound_key(self) -> Option<&'static str> {
        Some(match self {
            Self::DiamondII => "next-event.diamond-II",
            Self::EmeraldII => "next-event.emerald-II",
            Self::DiamondIII => "next-event.diamond-III",
            Self::EmeraldIII => "next-event.emerald-III",
            Self::BedDestruction => "next-event.beds-destroy",
            Self::SuddenDeath | Self::ExtraDragon => "next-event.dragons-spawn",
            Self::GameEnd => return None,
        })
    }

    pub const ALL: [Self; 8] = [
        Self::DiamondII,
        Self::EmeraldII,
        Self::DiamondIII,
        Self::EmeraldIII,
        Self::BedDestruction,
        Self::SuddenDeath,
        Self::ExtraDragon,
        Self::GameEnd,
    ];
}

#[derive(Clone, Debug)]
pub struct GeneratorRuntime {
    pub diamond_tier: u8,
    pub emerald_tier: u8,
    pub next_event_idx: usize,
    pub ticks_elapsed: u64,
    /// Entity ids of the items the generators spawned (GenSplit shares only those).
    pub items: HashSet<i32>,
}

impl Default for GeneratorRuntime {
    fn default() -> Self {
        Self {
            diamond_tier: 1,
            emerald_tier: 1,
            next_event_idx: 0,
            ticks_elapsed: 0,
            items: HashSet::new(),
        }
    }
}

impl GeneratorRuntime {
    /// Spawns this tick's team generator items within their caps.
    pub fn tick_team_generators(
        &mut self,
        inst: &mut Instance,
        group: ArenaGroup,
        forge_level: u8,
        iron_locs: &[LocationDef],
        gold_locs: &[LocationDef],
        emerald_locs: &[LocationDef],
    ) {
        let spec = island_spec(group, forge_level);
        if self.ticks_elapsed > 0 && self.ticks_elapsed.is_multiple_of(spec.iron_ticks) {
            spawn_capped(
                &mut self.items,
                inst,
                iron_locs,
                "minecraft:iron_ingot",
                spec.iron_cap,
            );
        }
        if self.ticks_elapsed > 0 && self.ticks_elapsed.is_multiple_of(spec.gold_ticks) {
            spawn_capped(
                &mut self.items,
                inst,
                gold_locs,
                "minecraft:gold_ingot",
                spec.gold_cap,
            );
        }
        if let Some(em_ticks) = spec.emerald_ticks
            && self.ticks_elapsed > 0
            && self.ticks_elapsed.is_multiple_of(em_ticks)
        {
            spawn_capped(
                &mut self.items,
                inst,
                emerald_locs,
                "minecraft:emerald",
                spec.emerald_cap,
            );
        }
    }

    pub fn tick_global_generators(
        &mut self,
        inst: &mut Instance,
        group: ArenaGroup,
        diamond_locs: &[LocationDef],
        emerald_locs: &[LocationDef],
    ) {
        let (d_ticks, d_cap) = diamond_spec(group, self.diamond_tier);
        if self.ticks_elapsed > 0 && self.ticks_elapsed.is_multiple_of(d_ticks) {
            spawn_capped(&mut self.items, inst, diamond_locs, "minecraft:diamond", d_cap);
        }
        let (e_ticks, e_cap) = emerald_spec(group, self.emerald_tier);
        if self.ticks_elapsed > 0 && self.ticks_elapsed.is_multiple_of(e_ticks) {
            spawn_capped(&mut self.items, inst, emerald_locs, "minecraft:emerald", e_cap);
        }
    }

    pub fn check_timeline(&mut self, elapsed_secs: u64) -> Option<TimelineEvent> {
        let &ev = TimelineEvent::ALL.get(self.next_event_idx)?;
        if elapsed_secs < ev.at_second() {
            return None;
        }
        self.next_event_idx += 1;
        match ev {
            TimelineEvent::DiamondII => self.diamond_tier = 2,
            TimelineEvent::EmeraldII => self.emerald_tier = 2,
            TimelineEvent::DiamondIII => self.diamond_tier = 3,
            TimelineEvent::EmeraldIII => self.emerald_tier = 3,
            _ => {}
        }
        Some(ev)
    }
}

fn spawn_capped(
    items: &mut HashSet<i32>,
    inst: &mut Instance,
    locs: &[LocationDef],
    item_name: &str,
    cap: i32,
) {
    let Some(id) = inst.item_table().get(item_name) else {
        return;
    };
    for loc in locs {
        let pos = [loc.x, loc.y + 0.5, loc.z];
        if inst.count_nearby_items(pos, 2.0, item_name) < cap {
            items.insert(inst.spawn_non_merging_item(pos, [0.0; 3], ItemStack::new(id, 1), 0));
        }
    }
}
