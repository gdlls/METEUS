//! `SimProfile`: the immutable per-instance simulation settings (successor of the Java
//! `MeteusRoleProfile`, per instance instead of per server). Systems are switched on and off
//! as whole tick phases, never checked per block.

/// Vanilla game rules METEUS games set.
#[derive(Clone, Debug, PartialEq)]
pub struct GameRules {
    pub natural_regeneration: bool,
    pub fall_damage: bool,
    pub fire_damage: bool,
    pub drowning_damage: bool,
    pub keep_inventory: bool,
    pub immediate_respawn: bool,
    pub show_death_messages: bool,
    pub fire_spread: bool,
    pub mob_griefing: bool,
    pub announce_advancements: bool,
    pub tnt_explodes: bool,
    pub water_source_conversion: bool,
    /// `*_explosion_drop_decay`: exploded blocks drop with chance 1/radius.
    pub block_explosion_drop_decay: bool,
    pub mob_explosion_drop_decay: bool,
    pub tnt_explosion_drop_decay: bool,
    pub do_weather_cycle: bool,
    pub locator_bar: bool,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            natural_regeneration: true,
            fall_damage: true,
            fire_damage: true,
            drowning_damage: true,
            keep_inventory: false,
            immediate_respawn: false,
            show_death_messages: true,
            fire_spread: true,
            mob_griefing: true,
            announce_advancements: false,
            tnt_explodes: true,
            water_source_conversion: true,
            block_explosion_drop_decay: true,
            mob_explosion_drop_decay: true,
            tnt_explosion_drop_decay: false,
            do_weather_cycle: false,
            locator_bar: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SimProfile {
    /// Crop growth, ice, fire spread, leaf decay (UHC only).
    pub random_ticks: bool,
    /// Scheduled block ticks: fluids, redstone parts (UHC, BedWars, SkyWars).
    pub scheduled_ticks: bool,
    /// Furnaces, hoppers, brewing stands (UHC only).
    pub block_entity_ticks: bool,
    /// Day/night cycle (UHC); otherwise the time stays fixed.
    pub day_cycle: bool,
    /// Java world setup: noon for static maps, 1000 for UHC.
    pub initial_day_time: i64,
    pub weather: bool,
    pub view_distance: i32,
    pub simulation_distance: i32,
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub default_game_mode: u8,
    /// PvP: attribute modifiers swap instantly with the held item; shields have no
    /// invulnerability frames after blocking.
    pub pvp_tuning: bool,
    /// Item merge radius (Spigot `merge-radius.item`); 0 disables merging.
    pub item_merge_radius: f64,
    pub hunger: bool,
    /// 0 peaceful, 1 easy, 2 normal, 3 hard (scales damage types with `scaling`).
    pub difficulty: u8,
    /// BedWars blast resistance overrides (end_stone=69.0, glass=300.0).
    pub bedwars_blast_resistance: bool,
    pub rules: GameRules,
}

impl Default for SimProfile {
    fn default() -> Self {
        Self::lobby()
    }
}

impl SimProfile {
    /// Read-only adventure maps: no block or world simulation.
    pub fn lobby() -> Self {
        Self {
            random_ticks: false,
            scheduled_ticks: false,
            block_entity_ticks: false,
            day_cycle: false,
            initial_day_time: 6000,
            weather: false,
            view_distance: 10,
            simulation_distance: 10,
            default_game_mode: 2,
            pvp_tuning: false,
            item_merge_radius: 0.5,
            hunger: false,
            difficulty: 0,
            bedwars_blast_resistance: false,
            // Java worlds: fire spread radius 0 everywhere but UHC.
            rules: GameRules {
                fall_damage: false,
                fire_spread: false,
                ..GameRules::default()
            },
        }
    }

    /// PvP hub, duels and kit arenas.
    pub fn pvp() -> Self {
        Self {
            default_game_mode: 0,
            pvp_tuning: true,
            hunger: true,
            difficulty: 3,
            ..Self::lobby()
        }
    }

    /// The UHC open world: every vanilla world system the decision-9 table keeps.
    pub fn uhc() -> Self {
        Self {
            random_ticks: true,
            scheduled_ticks: true,
            block_entity_ticks: true,
            day_cycle: true,
            initial_day_time: 1000,
            weather: true,
            rules: GameRules {
                do_weather_cycle: true,
                ..GameRules::default()
            },
            ..Self::pvp()
        }
    }

    /// BedWars arenas: fluids flow, custom endstone/glass blast resistance, immediate respawn.
    pub fn bedwars() -> Self {
        Self {
            scheduled_ticks: true,
            default_game_mode: 0,
            hunger: false,
            difficulty: 2,
            bedwars_blast_resistance: true,
            rules: GameRules {
                immediate_respawn: true,
                mob_griefing: true,
                do_weather_cycle: false,
                announce_advancements: false,
                fire_spread: false,
                ..GameRules::default()
            },
            ..Self::lobby()
        }
    }

    /// BedWars and SkyWars arenas: fluids flow, nothing else ticks.
    pub fn arena() -> Self {
        Self {
            scheduled_ticks: true,
            default_game_mode: 0,
            hunger: true,
            difficulty: 1,
            rules: GameRules {
                mob_griefing: false,
                fire_spread: false,
                ..GameRules::default()
            },
            ..Self::lobby()
        }
    }

    /// Bridge, TNT Run, BuildBattle: static maps.
    pub fn arcade() -> Self {
        Self {
            default_game_mode: 2,
            difficulty: 1,
            ..Self::lobby()
        }
    }

    /// The build role: creative editing.
    pub fn build() -> Self {
        Self {
            default_game_mode: 1,
            difficulty: 1,
            ..Self::lobby()
        }
    }
}
