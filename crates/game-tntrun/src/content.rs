//! Serde content definitions for `content/tntrun/{tntrun.json, arenas/*.json}`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TntLoc {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TntSound {
    pub sound: String,
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TntArena {
    pub id: String,
    pub name: String,
    pub world: String,
    #[serde(rename = "maxPlayers")]
    pub max_players: usize,
    pub start: TntLoc,
    pub waiting: TntLoc,
    #[serde(rename = "box")]
    pub bounds: [[i32; 3]; 2],
}

impl TntArena {
    pub fn min_x(&self) -> i32 {
        self.bounds[0][0].min(self.bounds[1][0])
    }
    pub fn max_x(&self) -> i32 {
        self.bounds[0][0].max(self.bounds[1][0])
    }
    pub fn min_y(&self) -> i32 {
        self.bounds[0][1].min(self.bounds[1][1])
    }
    pub fn max_y(&self) -> i32 {
        self.bounds[0][1].max(self.bounds[1][1])
    }
    pub fn min_z(&self) -> i32 {
        self.bounds[0][2].min(self.bounds[1][2])
    }
    pub fn max_z(&self) -> i32 {
        self.bounds[0][2].max(self.bounds[1][2])
    }

    /// Strict interior bounds matching ajTNTRun (`x > minX && x < maxX ...`).
    pub fn inside(&self, pos: [f64; 3]) -> bool {
        let bx = pos[0].floor() as i32;
        let by = pos[1].floor() as i32;
        let bz = pos[2].floor() as i32;
        bx > self.min_x()
            && bx < self.max_x()
            && by > self.min_y()
            && by < self.max_y()
            && bz > self.min_z()
            && bz < self.max_z()
    }
}

/// The flower that gives a runner one more double jump. Leave it out for runs without.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TntPickup {
    pub item: String,
    pub first_after_seconds: i32,
    pub every_seconds: i32,
    pub wither_seconds: i32,
    /// Runners who hold this many double jumps leave it to others.
    pub max_jumps: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TntSettings {
    #[serde(rename = "lobbyWorld")]
    pub lobby_world: String,
    #[serde(rename = "lobbySpawn")]
    pub lobby_spawn: TntLoc,
    #[serde(rename = "minPlayers")]
    pub min_players: usize,
    #[serde(rename = "lobbyCountdown")]
    pub lobby_countdown: i32,
    #[serde(rename = "plateCountdown")]
    pub plate_countdown: i32,
    #[serde(rename = "endDuration")]
    pub end_duration: i32,
    #[serde(rename = "blockFallDelay")]
    pub block_fall_delay: u64,
    #[serde(rename = "airEliminateTime")]
    pub air_eliminate_time: i32,
    #[serde(rename = "blockPvp")]
    pub block_pvp: bool,
    #[serde(rename = "countdownSound")]
    pub countdown_sound: TntSound,
    #[serde(rename = "startSound")]
    pub start_sound: TntSound,
    #[serde(default, rename = "commandsAllowedInGame")]
    pub commands_allowed_in_game: Vec<String>,
    #[serde(default)]
    pub pickup: Option<TntPickup>,
}

#[derive(Clone, Debug)]
pub struct TntContent {
    pub settings: TntSettings,
    pub arenas: BTreeMap<String, TntArena>,
}

impl TntContent {
    pub fn load_dir(tnt_dir: &Path) -> Result<Self, String> {
        let s_src = std::fs::read_to_string(tnt_dir.join("tntrun.json"))
            .map_err(|e| format!("reading tntrun.json: {e}"))?;
        let settings: TntSettings =
            serde_json::from_str(&s_src).map_err(|e| format!("parsing tntrun.json: {e}"))?;

        let mut arenas = BTreeMap::new();
        let arena_dir = tnt_dir.join("arenas");
        let entries =
            std::fs::read_dir(&arena_dir).map_err(|e| format!("reading {}: {e}", arena_dir.display()))?;
        let mut paths = Vec::new();
        for e in entries {
            let p = e.map_err(|err| err.to_string())?.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                paths.push(p);
            }
        }
        paths.sort();
        for p in paths {
            let raw = std::fs::read_to_string(&p).map_err(|e| format!("reading {}: {e}", p.display()))?;
            let a: TntArena =
                serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", p.display()))?;
            arenas.insert(a.id.clone(), a);
        }
        Ok(Self { settings, arenas })
    }
}
