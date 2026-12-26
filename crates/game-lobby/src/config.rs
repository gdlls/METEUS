//! Configuration loader for `content/lobby/lobby.json`.

use platform_ui::hologram::HologramSpec;
use platform_ui::npc::NpcSpec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnSpec {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

/// A point on the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GroundPoint {
    pub x: f64,
    pub z: f64,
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
    /// Where every NPC looks; their yaw follows from it.
    #[serde(default, rename = "npcLookAt")]
    pub npc_look_at: GroundPoint,
    #[serde(default)]
    pub npcs: Vec<NpcSpec>,
    #[serde(default)]
    pub holograms: Vec<HologramSpec>,
    /// Top-10 holograms (game lobbies).
    #[serde(default)]
    pub boards: Vec<BoardSpec>,
    /// Set for the lobby of one game (`content/<game>/lobby.json`).
    #[serde(skip)]
    pub game: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardSpec {
    pub id: String,
    /// Leaderboard id, such as `skywars:wins`.
    pub board: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub title: String,
}

impl LobbyConfig {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        serde_json::from_str(&src)
            .map(Self::with_npcs_turned)
            .map_err(|e| format!("parsing {}: {e}", path.display()))
    }

    fn with_npcs_turned(mut self) -> Self {
        for npc in &mut self.npcs {
            npc.look_at(self.npc_look_at.x, self.npc_look_at.z);
        }
        self
    }

    /// A game's lobby: its map, NPCs and boards from `<game>/lobby.json`, its spawn from
    /// `<game>/<game>.json`, which its NPCs look at. No launch pads, double jumps or welcome there.
    pub fn load_game(content_dir: &Path, game: &str) -> Result<Self, String> {
        let read = |file: String| -> Result<Value, String> {
            let path = content_dir.join(game).join(file);
            let src =
                std::fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            serde_json::from_str(&src).map_err(|e| format!("parsing {}: {e}", path.display()))
        };
        let mut lobby = read("lobby.json".into())?;
        let spawn = &read(format!("{game}.json"))?["lobbySpawn"];
        let at = |key: &str, index: usize| {
            spawn
                .get(key)
                .or_else(|| spawn.get(index))
                .and_then(Value::as_f64)
        };
        let (Some(x), Some(y), Some(z)) = (at("x", 0), at("y", 1), at("z", 2)) else {
            return Err(format!("{game}: no lobbySpawn"));
        };
        for npc in lobby["npcs"].as_array_mut().into_iter().flatten() {
            let action = lobby_action(game, &npc["action"])?;
            npc["action"] = action;
        }
        let parsed = |key: &str| {
            lobby
                .get(key)
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()))
        };
        Ok(Self {
            world: lobby["world"].as_str().unwrap_or_default().to_owned(),
            spawn: SpawnSpec {
                x,
                y,
                z,
                yaw: at("yaw", 3).unwrap_or(0.0) as f32,
                pitch: at("pitch", 4).unwrap_or(0.0) as f32,
            },
            void_y: VOID_Y,
            launchpad: LaunchpadSpec {
                power: 0.0,
                power_y: 0.0,
                top: String::new(),
                bottom: String::new(),
            },
            double_jump: DoubleJumpSpec {
                power: 0.0,
                power_y: 0.0,
                cooldown_seconds: 0,
            },
            hider_cooldown_seconds: 3,
            first_join_firework: false,
            npc_look_at: GroundPoint { x, z },
            npcs: serde_json::from_value(parsed("npcs")).map_err(|e| format!("{game} lobby npcs: {e}"))?,
            holograms: Vec::new(),
            boards: serde_json::from_value(parsed("boards"))
                .map_err(|e| format!("{game} lobby boards: {e}"))?,
            game: Some(game.to_owned()),
        }
        .with_npcs_turned())
    }
}

/// Below every lobby map.
const VOID_Y: f64 = -60.0;

/// The actions of a game lobby's NPCs in the main lobby's terms.
fn lobby_action(game: &str, action: &Value) -> Result<Value, String> {
    Ok(match action["type"].as_str().unwrap_or_default() {
        "mode" => json!({ "type": "game", "game": game, "mode": action["mode"] }),
        "play" => json!({ "type": "game", "game": game, "mode": "play" }),
        "cosmetics" => json!({ "type": "menu", "menu": "cosmetics" }),
        "parkour" => json!({
            "type": "command",
            "command": format!("parkour endless {}", action["area"].as_str().unwrap_or_default()),
        }),
        "lobby" => json!({ "type": "lobby" }),
        other => return Err(format!("{game} lobby: unknown NPC action `{other}`")),
    })
}
