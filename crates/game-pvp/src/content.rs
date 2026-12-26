//! `content/pvp/pvp.json`: spawns, void lines, fight timings and the switches of the PvP games. Every field
//! falls back to the value the original server shipped with, so a missing file changes nothing.

use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RulesConfig {
    /// Players must agree to the rules before they can do anything in the PvP lobby.
    pub enabled: bool,
}

impl Default for RulesConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// A block of settings whose missing fields keep the values of the original plugin.
macro_rules! settings {
    ($(#[$doc:meta])* $name:ident { $($(#[$fdoc:meta])* $field:ident: $ty:ty = $value:expr,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name {
            $($(#[$fdoc])* pub $field: $ty,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $value,)* }
            }
        }
    };
}

settings! {
    /// Slime block pads of the lobby.
    LaunchPad {
        enabled: bool = true,
        forward_speed: f64 = crate::lobby::DEFAULT_FORWARD_SPEED,
        upward_speed: f64 = crate::lobby::DEFAULT_UPWARD_SPEED,
        cooldown_ms: u64 = 500,
    }
}

settings! {
    /// Duels, ranked matches and practice fights.
    Fights {
        countdown_seconds: u64 = 3,
        isolated_countdown_seconds: u64 = 3,
        /// Both stay frozen and safe this long after the countdown (not in practice fights).
        grace_ticks: u64 = 10,
        round_restart_ticks: u64 = 20,
        result_ticks: u64 = 60,
        /// How long a duel request can be accepted.
        challenge_timeout_ticks: u64 = 200,
        /// How long a hit in the hall waits for the answer.
        practice_hit_seconds: u64 = 15,
        combat_log_counts_as_loss: bool = true,
        /// Cells built at startup for each kit that needs one; more are built when they are
        /// needed. The plugin kept 5, because building one took it seconds; here it is one tick.
        cells_per_isolation_kit: usize = 1,
    }
}

settings! {
    /// TNT and spawn eggs of the CREEPER kit.
    Creeper {
        tnt_auto_prime: bool = true,
        tnt_fuse_ticks: i32 = 20,
        tnt_rise: f64 = 0.5,
        creeper_fuse_ticks: i32 = 20,
        creeper_fuse_offset_ticks: i32 = 4,
    }
}

settings! {
    /// Party battles.
    Battles {
        countdown_seconds: u64 = 3,
        result_seconds: u64 = 5,
        arena_radius: i32 = 60,
        max_team_size: usize = 8,
        challenge_expire_seconds: u64 = 60,
        league_gap_seconds: u64 = 7,
        /// The team with more players left wins when the time is up.
        match_timeout_seconds: u64 = 300,
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PvpContent {
    pub hub_world: String,
    pub hub_spawn: Spot,
    /// Falling below this height in the lobby leads back to its spawn.
    pub hub_void_y: f64,
    pub give_hotbar: bool,
    pub allow_flight: bool,
    pub launchpad: LaunchPad,
    /// Where players arrive in the practice hall.
    pub ffa_spawn: Spot,
    /// Falling below this height in the POT arena leads back to a spawn point.
    pub void_y: f64,
    pub combat_tag_seconds: u64,
    pub uhc_reset_seconds: u64,
    pub fights: Fights,
    pub creeper: Creeper,
    pub battles: Battles,
    pub rules: RulesConfig,
}

impl Default for PvpContent {
    fn default() -> Self {
        let [x, y, z] = crate::lobby::HUB_SPAWN;
        let hall = crate::duel::HALL_SPAWN;
        Self {
            hub_world: "pvp_lobby".into(),
            hub_spawn: Spot {
                x,
                y,
                z,
                yaw: crate::lobby::HUB_YAW,
            },
            hub_void_y: crate::lobby::VOID_RECOVERY_Y,
            give_hotbar: false,
            allow_flight: true,
            launchpad: LaunchPad::default(),
            ffa_spawn: Spot {
                x: hall.x,
                y: hall.y,
                z: hall.z,
                yaw: hall.yaw,
            },
            void_y: crate::pot::VOID_Y,
            combat_tag_seconds: crate::uhc::COMBAT_TAG_TICKS / 20,
            uhc_reset_seconds: crate::uhc::RESET_INTERVAL_SECONDS,
            fights: Fights::default(),
            creeper: Creeper::default(),
            battles: Battles::default(),
            rules: RulesConfig::default(),
        }
    }
}

impl PvpContent {
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let finite = |s: &Spot| [s.x, s.y, s.z].iter().all(|v| v.is_finite()) && s.yaw.is_finite();
        if !finite(&c.hub_spawn)
            || !finite(&c.ffa_spawn)
            || !c.void_y.is_finite()
            || !c.hub_void_y.is_finite()
        {
            return Err("spawn and void coordinates must be finite".into());
        }
        if c.hub_world.is_empty() {
            return Err("world names must not be empty".into());
        }
        if !(6..=200).contains(&c.battles.arena_radius) || !(1..=8).contains(&c.battles.max_team_size) {
            return Err("party battle arena radius or team size out of range".into());
        }
        if c.uhc_reset_seconds == 0 {
            return Err("uhcResetSeconds must be positive".into());
        }
        Ok(c)
    }
}

/// The content directory: `METEUS_CONTENT`, the working directory, then the source tree.
pub(crate) fn dir() -> PathBuf {
    std::env::var("METEUS_CONTENT")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.join("lang").is_dir())
        .or_else(|| {
            let direct = PathBuf::from("content");
            direct.join("lang").is_dir().then_some(direct)
        })
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content"))
}

/// The process-wide settings, read once. A broken file is reported and the defaults are used.
pub fn get() -> &'static PvpContent {
    static CONTENT: OnceLock<PvpContent> = OnceLock::new();
    CONTENT.get_or_init(|| {
        let path = dir().join("pvp/pvp.json");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!("{}: {e}; using built-in PvP settings", path.display());
                return PvpContent::default();
            }
        };
        PvpContent::parse(&text).unwrap_or_else(|e| {
            tracing::error!("{}: {e}; using built-in PvP settings", path.display());
            PvpContent::default()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_matches_the_built_in_values() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/pvp/pvp.json");
        let parsed = PvpContent::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(parsed, PvpContent::default());
    }

    #[test]
    fn values_come_from_the_file_and_bad_ones_are_refused() {
        let c = PvpContent::parse(
            r#"{"hubSpawn":{"x":1,"y":2,"z":3,"yaw":45},"combatTagSeconds":8,"voidY":-20,"rules":{"enabled":false},
                "launchpad":{"forwardSpeed":3.5},"battles":{"matchTimeoutSeconds":60}}"#,
        )
        .unwrap();
        assert_eq!((c.hub_spawn.x, c.hub_spawn.yaw), (1.0, 45.0));
        assert_eq!((c.combat_tag_seconds, c.void_y), (8, -20.0));
        assert!(!c.rules.enabled);
        assert_eq!((c.launchpad.forward_speed, c.launchpad.upward_speed), (3.5, 1.02));
        assert_eq!(
            (c.battles.match_timeout_seconds, c.battles.arena_radius),
            (60, 60)
        );
        assert_eq!(c.ffa_spawn, PvpContent::default().ffa_spawn);
        assert!(PvpContent::parse(r#"{"hubWorld":""}"#).is_err());
        assert!(PvpContent::parse(r#"{"voidY":"low"}"#).is_err());
        assert!(PvpContent::parse(r#"{"battles":{"arenaRadius":0}}"#).is_err());
    }
}
