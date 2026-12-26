//! `content/pvp/pvp.json`: spawns, void line, combat tag and the rules gate switch. Every field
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PvpContent {
    pub hub_world: String,
    pub hub_spawn: Spot,
    pub ffa_world: String,
    pub ffa_spawn: Spot,
    pub void_y: f64,
    pub combat_tag_seconds: u64,
    pub rules: RulesConfig,
}

impl Default for PvpContent {
    fn default() -> Self {
        let [x, y, z] = crate::lobby::HUB_SPAWN;
        Self {
            hub_world: "pvp_lobby".into(),
            hub_spawn: Spot {
                x,
                y,
                z,
                yaw: crate::lobby::HUB_YAW,
            },
            ffa_world: "pvp_kit_arena".into(),
            ffa_spawn: Spot {
                x: 311.5,
                y: 65.0,
                z: 497.5,
                yaw: 0.0,
            },
            void_y: crate::pot::VOID_Y,
            combat_tag_seconds: crate::uhc::COMBAT_TAG_TICKS / 20,
            rules: RulesConfig::default(),
        }
    }
}

impl PvpContent {
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let finite = |s: &Spot| [s.x, s.y, s.z].iter().all(|v| v.is_finite()) && s.yaw.is_finite();
        if !finite(&c.hub_spawn) || !finite(&c.ffa_spawn) || !c.void_y.is_finite() {
            return Err("spawn and void coordinates must be finite".into());
        }
        if c.hub_world.is_empty() || c.ffa_world.is_empty() {
            return Err("world names must not be empty".into());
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
            r#"{"hubSpawn":{"x":1,"y":2,"z":3,"yaw":45},"combatTagSeconds":8,"voidY":-20,"rules":{"enabled":false}}"#,
        )
        .unwrap();
        assert_eq!((c.hub_spawn.x, c.hub_spawn.yaw), (1.0, 45.0));
        assert_eq!((c.combat_tag_seconds, c.void_y), (8, -20.0));
        assert!(!c.rules.enabled);
        assert_eq!(c.ffa_spawn, PvpContent::default().ffa_spawn);
        assert!(PvpContent::parse(r#"{"hubWorld":""}"#).is_err());
        assert!(PvpContent::parse(r#"{"voidY":"low"}"#).is_err());
    }
}
