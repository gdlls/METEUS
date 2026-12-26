//! Serde content definitions for `content/bridge/`.

use mc_data::items::ItemTable;
use mc_text::{Component, Named};
use mc_types::BlockPos;
use meteus_sim::item::{Comp, ItemStack};
use platform_db::ranks::Rank;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeLoc {
    pub world: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgeBox {
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub max_z: i32,
}

impl BridgeBox {
    pub fn from_corners(c: &[[i32; 3]; 2]) -> Self {
        Self {
            min_x: c[0][0].min(c[1][0]),
            min_y: c[0][1].min(c[1][1]),
            min_z: c[0][2].min(c[1][2]),
            max_x: c[0][0].max(c[1][0]),
            max_y: c[0][1].max(c[1][1]),
            max_z: c[0][2].max(c[1][2]),
        }
    }

    pub fn contains_block(&self, pos: BlockPos) -> bool {
        pos.x >= self.min_x
            && pos.x <= self.max_x
            && pos.y >= self.min_y
            && pos.y <= self.max_y
            && pos.z >= self.min_z
            && pos.z <= self.max_z
    }

    pub fn contains_pos(&self, pos: [f64; 3], margin: f64) -> bool {
        pos[0] >= self.min_x as f64 - margin
            && pos[0] <= self.max_x as f64 + 1.0 + margin
            && pos[1] >= self.min_y as f64 - margin
            && pos[1] <= self.max_y as f64 + 1.0 + margin
            && pos[2] >= self.min_z as f64 - margin
            && pos[2] <= self.max_z as f64 + 1.0 + margin
    }

    pub fn center_block(&self) -> BlockPos {
        BlockPos::new(
            (self.min_x + self.max_x) / 2,
            (self.min_y + self.max_y) / 2,
            (self.min_z + self.max_z) / 2,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeBase {
    pub color: String,
    pub area: [[i32; 3]; 2],
    pub portal: [[i32; 3]; 2],
    #[serde(default)]
    pub cage: Option<[[i32; 3]; 2]>,
    pub spawn: BridgeLoc,
    pub respawn: BridgeLoc,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeArena {
    pub id: String,
    pub name: String,
    pub world: String,
    #[serde(rename = "teamSize")]
    pub team_size: usize,
    #[serde(rename = "minPlayers")]
    pub min_players: usize,
    pub mode: String,
    pub goal: i32,
    #[serde(rename = "resetBlocks")]
    pub reset_blocks: i32,
    #[serde(rename = "resetTime")]
    pub reset_time: i32,
    pub waiting: BridgeLoc,
    pub spectator: BridgeLoc,
    pub middle: BridgeLoc,
    pub border: [[i32; 3]; 2],
    pub bases: Vec<BridgeBase>,
}

impl BridgeArena {
    pub fn slots(&self) -> usize {
        self.team_size * self.bases.len()
    }

    pub fn group(&self) -> String {
        format!("{}v{}", self.team_size, self.team_size)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeSettings {
    #[serde(rename = "lobbyWorld")]
    pub lobby_world: String,
    #[serde(rename = "lobbySpawn")]
    pub lobby_spawn: BridgeLoc,
    #[serde(rename = "startOnFull")]
    pub start_on_full: i32,
    #[serde(rename = "waitingTime")]
    pub waiting_time: i32,
    #[serde(rename = "gameplayTime")]
    pub gameplay_time: i32,
    #[serde(rename = "endingTime")]
    pub ending_time: i32,
    #[serde(rename = "fallDamage")]
    pub fall_damage: bool,
    #[serde(rename = "foodLoss")]
    pub food_loss: bool,
    pub fireworks: bool,
    #[serde(rename = "blockMaterial")]
    pub block_material: String,
    pub bossbar: bool,
    #[serde(rename = "bowCooldown")]
    pub bow_cooldown: i32,
    #[serde(default, rename = "commandsAllowedInGame")]
    pub commands_allowed_in_game: Vec<String>,
    #[serde(default)]
    pub frost: BridgeFrost,
    #[serde(default, rename = "goalEffect")]
    pub goal_effect: Option<GoalEffect>,
}

/// The ice of 26.4 in this game.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BridgeFrost {
    pub ice_ball_damage: f32,
    pub ice_ball_freeze_seconds: i32,
    pub ice_ball_cooldown_ticks: i32,
    pub brittle_ice_crack_ticks: u64,
}

impl Default for BridgeFrost {
    fn default() -> Self {
        Self {
            ice_ball_damage: 1.0,
            ice_ball_freeze_seconds: 2,
            ice_ball_cooldown_ticks: 20,
            brittle_ice_crack_ticks: 10,
        }
    }
}

/// What a portal does when someone scores in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoalEffect {
    pub particle: String,
    pub count: i32,
    pub sound: String,
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeItemDef {
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub amount: Option<i32>,
    #[serde(default)]
    pub slot: Option<usize>,
    #[serde(default)]
    pub enchants: Option<HashMap<String, i32>>,
    #[serde(default)]
    pub potion: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub lore: Vec<String>,
}

impl BridgeItemDef {
    pub fn build_stack(&self, items: &ItemTable) -> ItemStack {
        let key = format!("minecraft:{}", self.item_type.to_ascii_lowercase());
        let Some(id) = items.get(&key) else {
            return ItemStack::EMPTY;
        };
        let mut stack = ItemStack::new(id, self.amount.unwrap_or(1));
        if let Some(ench) = &self.enchants {
            let mut list: Vec<(String, i32)> = ench
                .iter()
                .map(|(k, &v)| {
                    let full = if k.contains(':') {
                        k.to_ascii_lowercase()
                    } else {
                        format!("minecraft:{}", k.to_ascii_lowercase())
                    };
                    (full, v)
                })
                .collect();
            list.sort_by(|a, b| a.0.cmp(&b.0));
            if !list.is_empty() {
                stack = stack.with(Comp::Enchantments(list));
            }
        }
        if let Some(pot) = &self.potion {
            stack = stack.with(Comp::Potion(format!("minecraft:{}", pot.to_ascii_lowercase())));
        }
        if let Some(name) = &self.name {
            stack = stack.with(Comp::ItemName(Component::text(name.as_str())));
        }
        if !self.lore.is_empty() {
            let line = |l: &String| Component::text(l.as_str()).color(Named::Gray).italic(false);
            stack = stack.with(Comp::Lore(self.lore.iter().map(line).collect()));
        }
        stack
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KitUnlock {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub level: Option<i32>,
    #[serde(default)]
    pub rank: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeKit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub unlock: KitUnlock,
    #[serde(default, rename = "maxHealth")]
    pub max_health: Option<i32>,
    #[serde(default)]
    pub armor: Option<String>,
    #[serde(default, rename = "noArmor")]
    pub no_armor: Option<bool>,
    #[serde(default, rename = "bowCooldown")]
    pub bow_cooldown: Option<i32>,
    pub items: Vec<BridgeItemDef>,
}

impl BridgeKit {
    pub fn is_unlocked(&self, rank: Rank, level: i32) -> bool {
        match self.unlock.kind.as_str() {
            "free" => true,
            "level" => level >= self.unlock.level.unwrap_or(0),
            "rank" => self
                .unlock
                .rank
                .as_deref()
                .and_then(Rank::from_id)
                .is_some_and(|req| rank.is_at_least(req)),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct KitsFile {
    kits: Vec<BridgeKit>,
}

#[derive(Clone, Debug)]
pub struct BridgeContent {
    pub settings: BridgeSettings,
    pub arenas: BTreeMap<String, BridgeArena>,
    pub kits: BTreeMap<String, BridgeKit>,
    pub kit_order: Vec<String>,
}

impl BridgeContent {
    pub fn load_dir(dir: &Path) -> Result<Self, String> {
        let s_raw = std::fs::read_to_string(dir.join("bridge.json"))
            .map_err(|e| format!("reading bridge.json: {e}"))?;
        let settings: BridgeSettings =
            serde_json::from_str(&s_raw).map_err(|e| format!("parsing bridge.json: {e}"))?;

        let k_raw = std::fs::read_to_string(dir.join("kits.json"))
            .map_err(|e| format!("reading bridge kits.json: {e}"))?;
        let k_file: KitsFile =
            serde_json::from_str(&k_raw).map_err(|e| format!("parsing bridge kits.json: {e}"))?;
        let mut kits = BTreeMap::new();
        let mut kit_order = Vec::new();
        for k in k_file.kits {
            kit_order.push(k.id.clone());
            kits.insert(k.id.clone(), k);
        }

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
            let raw = std::fs::read_to_string(&p).map_err(|e| format!("reading {}: {e}", p.display()))?;
            let a: BridgeArena =
                serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", p.display()))?;
            arenas.insert(a.id.clone(), a);
        }
        Ok(Self {
            settings,
            arenas,
            kits,
            kit_order,
        })
    }

    pub fn default_kit(&self) -> &BridgeKit {
        let first = &self.kit_order[0];
        &self.kits[first]
    }
}

pub fn team_terracotta_name(color: &str, base_material: &str) -> String {
    let prefix = match color.to_ascii_uppercase().as_str() {
        "RED" => "red",
        "BLUE" => "blue",
        "GREEN" | "LIME" => "green",
        "YELLOW" => "yellow",
        "AQUA" | "CYAN" => "cyan",
        "WHITE" => "white",
        "PINK" => "pink",
        "GRAY" => "gray",
        _ => "red",
    };
    format!("minecraft:{prefix}_{}", base_material.to_ascii_lowercase())
}

/// Korean team name in the team's colour.
pub fn team_label(color: &str) -> Component {
    Component::text(team_korean(color)).color(team_text_color(color))
}

pub fn team_korean(color: &str) -> &'static str {
    match color.to_ascii_uppercase().as_str() {
        "RED" | "DARK_RED" => "빨강",
        "BLUE" | "DARK_BLUE" => "파랑",
        "GREEN" | "LIME" | "DARK_GREEN" => "초록",
        "YELLOW" => "노랑",
        "AQUA" | "CYAN" | "DARK_AQUA" => "하늘",
        "GOLD" => "주황",
        "PINK" | "LIGHT_PURPLE" | "DARK_PURPLE" => "보라",
        "GRAY" | "DARK_GRAY" => "회색",
        _ => "하양",
    }
}

pub fn team_text_color(color: &str) -> Named {
    match color.to_ascii_uppercase().as_str() {
        "LIME" => Named::Green,
        "CYAN" => Named::Aqua,
        "PINK" => Named::LightPurple,
        other => Named::from_name(&other.to_ascii_lowercase()).unwrap_or(Named::White),
    }
}

pub use meteus_hub::minigame::bridge_level as level;

pub fn team_leather_rgb(color: &str) -> i32 {
    match color.to_ascii_uppercase().as_str() {
        "RED" => 0xFF5555,
        "BLUE" => 0x5555FF,
        "GREEN" | "LIME" => 0x55FF55,
        "YELLOW" => 0xFFFF55,
        "AQUA" | "CYAN" => 0x55FFFF,
        "PINK" => 0xFF55FF,
        "WHITE" => 0xFFFFFF,
        _ => 0xAAAAAA,
    }
}
