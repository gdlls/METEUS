//! Configuration loader for `content/lobby/lobby.json`.

use platform_ui::hologram::HologramSpec;
use platform_ui::npc::NpcSpec;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnSpec {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaunchpadSpec {
    pub power: f64,
    #[serde(rename = "powerY")]
    pub power_y: f64,
    pub top: String,
    pub bottom: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoubleJumpSpec {
    pub power: f64,
    #[serde(rename = "powerY")]
    pub power_y: f64,
    #[serde(rename = "cooldownSeconds")]
    pub cooldown_seconds: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LobbyConfig {
    pub world: String,
    pub spawn: SpawnSpec,
    #[serde(rename = "voidY")]
    pub void_y: f64,
    pub launchpad: LaunchpadSpec,
    #[serde(rename = "doubleJump")]
    pub double_jump: DoubleJumpSpec,
    #[serde(rename = "hiderCooldownSeconds")]
    pub hider_cooldown_seconds: i64,
    #[serde(rename = "firstJoinFirework")]
    pub first_join_firework: bool,
    #[serde(default)]
    pub npcs: Vec<NpcSpec>,
    #[serde(default)]
    pub holograms: Vec<HologramSpec>,
}

impl LobbyConfig {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        serde_json::from_str(&src).map_err(|e| format!("parsing {}: {e}", path.display()))
    }
}
