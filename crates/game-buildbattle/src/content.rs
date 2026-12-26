//! Serde content definitions for `content/buildbattle/`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BbLoc {
    #[serde(default)]
    pub world: Option<String>,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeDef {
    pub ko: String,
    pub en: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GtbThemes {
    pub easy: Vec<ThemeDef>,
    pub medium: Vec<ThemeDef>,
    pub hard: Vec<ThemeDef>,
}

impl GtbThemes {
    pub fn of(&self, difficulty: i32) -> &[ThemeDef] {
        match difficulty {
            1 => &self.easy,
            2 => &self.medium,
            _ => &self.hard,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BbThemes {
    pub classic: Vec<ThemeDef>,
    pub teams: Vec<ThemeDef>,
    pub gtb: GtbThemes,
    #[serde(default)]
    pub holidays: HashMap<String, Vec<ThemeDef>>,
    #[serde(default)]
    pub blacklist: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorNpcDef {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BbArena {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub world: String,
    #[serde(rename = "minPlayers")]
    pub min_players: usize,
    #[serde(rename = "maxPlayers")]
    pub max_players: usize,
    pub waiting: BbLoc,
    pub plots: Vec<[[i32; 3]; 2]>,
    #[serde(default, rename = "floorNpcs")]
    pub floor_npcs: Vec<FloorNpcDef>,
}

impl BbArena {
    pub fn is_gtb(&self) -> bool {
        self.kind == "gtb"
    }

    pub fn team_size(&self) -> usize {
        if self.kind == "team" { 2 } else { 1 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassicTimers {
    pub lobby: i32,
    #[serde(rename = "themeVote")]
    pub theme_vote: i32,
    pub build: i32,
    #[serde(rename = "plotVote")]
    pub plot_vote: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GtbTimers {
    pub lobby: i32,
    #[serde(rename = "themeSelect")]
    pub theme_select: i32,
    pub build: i32,
    pub delay: i32,
    pub shortener: i32,
    #[serde(rename = "allGuessed")]
    pub all_guessed: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BbTimers {
    pub classic: ClassicTimers,
    pub team: ClassicTimers,
    pub gtb: GtbTimers,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BbSettings {
    #[serde(rename = "lobbyWorld")]
    pub lobby_world: String,
    #[serde(rename = "lobbySpawn")]
    pub lobby_spawn: BbLoc,
    pub timers: BbTimers,
    #[serde(rename = "endTime")]
    pub end_time: i32,
    #[serde(rename = "gtbEndTime")]
    pub gtb_end_time: i32,
    pub fireworks: bool,
    #[serde(rename = "defaultFloor")]
    pub default_floor: String,
    #[serde(rename = "particleAmount")]
    pub particle_amount: usize,
    #[serde(rename = "maxParticles")]
    pub max_particles: usize,
    #[serde(rename = "particleRefreshTicks")]
    pub particle_refresh_ticks: i32,
    #[serde(rename = "mobsPerPlot")]
    pub mobs_per_plot: usize,
    #[serde(default = "cushions_per_plot", rename = "cushionsPerPlot")]
    pub cushions_per_plot: usize,
    #[serde(default, rename = "buildTimeNotices")]
    pub build_time_notices: Vec<i32>,
    #[serde(default, rename = "guessingPoints")]
    pub guessing_points: Vec<i32>,
    #[serde(default, rename = "blacklistedItems")]
    pub blacklisted_items: Vec<String>,
    #[serde(default, rename = "blacklistedFloors")]
    pub blacklisted_floors: Vec<String>,
    #[serde(default, rename = "commandsAllowedInGame")]
    pub commands_allowed_in_game: Vec<String>,
}

fn cushions_per_plot() -> usize {
    40
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BiomeOption {
    pub biome: String,
    pub name: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticleOption {
    pub particle: String,
    pub name: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadDef {
    pub name: String,
    pub texture: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadMenu {
    pub id: String,
    pub name: String,
    pub heads: Vec<HeadDef>,
}

/// A page of blocks and items to pick up: old clients have no button for them in their
/// creative inventory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PalettePage {
    pub name: String,
    pub icon: String,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteItemDef {
    pub points: i32,
    pub icon: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BbOptions {
    pub biomes: Vec<BiomeOption>,
    pub particles: Vec<ParticleOption>,
    #[serde(default)]
    pub palette: Vec<PalettePage>,
    pub heads: Vec<HeadMenu>,
    pub votes: Vec<VoteItemDef>,
}

#[derive(Clone, Debug)]
pub struct BbContent {
    pub settings: BbSettings,
    pub themes: BbThemes,
    pub options: BbOptions,
    pub arenas: BTreeMap<String, BbArena>,
}

impl BbContent {
    pub fn load_dir(dir: &Path) -> Result<Self, String> {
        let settings: BbSettings = read_json(&dir.join("buildbattle.json"))?;
        let themes: BbThemes = read_json(&dir.join("themes.json"))?;
        let options: BbOptions = read_json(&dir.join("options.json"))?;

        let mut arenas = BTreeMap::new();
        let adir = dir.join("arenas");
        let entries = std::fs::read_dir(&adir).map_err(|e| format!("reading {}: {e}", adir.display()))?;
        let mut paths = Vec::new();
        for entry in entries {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                paths.push(p);
            }
        }
        paths.sort();
        for p in paths {
            let a: BbArena = read_json(&p)?;
            arenas.insert(a.id.clone(), a);
        }
        Ok(Self {
            settings,
            themes,
            options,
            arenas,
        })
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", path.display()))
}

/// Which holiday's themes solo and team games draw from on a `YYYY.MM.DD` day: Valentine's
/// 10-18 Feb, April Fools 28 Mar-5 Apr, Halloween 27 Oct-4 Nov, Christmas 21-29 Dec.
pub fn holiday(date: &str) -> Option<&'static str> {
    let mut parts = date.split('.').skip(1).map(|p| p.parse::<u32>().ok());
    let (month, day) = (parts.next()??, parts.next()??);
    match (month, day) {
        (2, 10..=18) => Some("Valentines-Day"),
        (3, 28..) | (4, ..=5) => Some("April-Fools"),
        (10, 27..) | (11, ..=4) => Some("Halloween"),
        (12, 21..=29) => Some("Christmas"),
        _ => None,
    }
}
