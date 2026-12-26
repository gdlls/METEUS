//! Serde content definitions for `content/skywars/`.

use mc_data::items::ItemTable;
use mc_text::{Component, Named};
use meteus_sim::item::{Comp, ItemStack};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwSettings {
    #[serde(rename = "lobbyWorld")]
    pub lobby_world: String,
    #[serde(rename = "lobbySpawn")]
    pub lobby_spawn: Vec<f64>,
    #[serde(rename = "waitTimer")]
    pub wait_timer: i32,
    #[serde(rename = "pvpTimer")]
    pub pvp_timer: i32,
    #[serde(rename = "quickDeathY")]
    pub quick_death_y: i32,
    #[serde(rename = "snowballDamage")]
    pub snowball_damage: f32,
    #[serde(rename = "eggDamage")]
    pub egg_damage: f32,
    #[serde(default)]
    pub frost: SwFrost,
    /// "한파": one snowfall per match at most, with ice balls for everyone alive.
    #[serde(default, rename = "frostEvent")]
    pub frost_event: Option<SwFrostEvent>,
    #[serde(rename = "timeAfterMatch")]
    pub time_after_match: i32,
    #[serde(rename = "showHealth")]
    pub show_health: bool,
    #[serde(rename = "coinsForWin")]
    pub coins_for_win: i64,
    #[serde(rename = "coinsForKill")]
    pub coins_for_kill: i64,
    #[serde(rename = "xpForWin")]
    pub xp_for_win: i64,
    #[serde(rename = "xpForKill")]
    pub xp_for_kill: i64,
    #[serde(default)]
    pub modifiers: HashMap<String, i32>,
    #[serde(rename = "tauntCooldown")]
    pub taunt_cooldown: i32,
    #[serde(rename = "maxChestItems")]
    pub max_chest_items: usize,
    #[serde(rename = "maxDoubleChestItems")]
    pub max_double_chest_items: usize,
    pub fireworks: bool,
    #[serde(rename = "kitVoting")]
    pub kit_voting: bool,
    pub spectate: bool,
    #[serde(default, rename = "teamCageMaterial")]
    pub team_cage_material: String,
    #[serde(default, rename = "commandsAllowedInGame")]
    pub commands_allowed_in_game: Vec<String>,
}

/// The ice of 26.4 in this game.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SwFrost {
    pub ice_ball_damage: f32,
    pub ice_ball_freeze_seconds: i32,
    pub brittle_ice_crack_ticks: u64,
}

impl Default for SwFrost {
    fn default() -> Self {
        Self {
            ice_ball_damage: 2.0,
            ice_ball_freeze_seconds: 3,
            brittle_ice_crack_ticks: 10,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwFrostEvent {
    pub chance: i32,
    pub min_start: i32,
    pub max_start: i32,
    pub snow_seconds: i32,
    pub items: Vec<SwItemDef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwEventDef {
    #[serde(rename = "minStart")]
    pub min_start: i32,
    #[serde(rename = "maxStart")]
    pub max_start: i32,
    pub length: i32,
    pub chance: i32,
    pub repeatable: bool,
    #[serde(default, rename = "startingBorderSize")]
    pub starting_border_size: Option<f64>,
    #[serde(default, rename = "shrinkRepeatDelay")]
    pub shrink_repeat_delay: Option<i32>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwMapDef {
    pub id: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub creator: String,
    #[serde(rename = "teamSize")]
    pub team_size: usize,
    #[serde(rename = "minPlayers")]
    pub min_players: usize,
    pub teams: Vec<Vec<[i32; 3]>>,
    pub spectate: [i32; 3],
    #[serde(default)]
    pub chests: Vec<[i32; 3]>,
    #[serde(default, rename = "centerChests")]
    pub center_chests: Vec<[i32; 3]>,
    #[serde(default)]
    pub defaults: HashMap<String, String>,
    #[serde(default)]
    pub events: HashMap<String, SwEventDef>,
    #[serde(default, rename = "friendlyFire")]
    pub friendly_fire: bool,
}

impl SwMapDef {
    pub fn slots(&self) -> usize {
        self.teams.len() * self.team_size
    }

    pub fn mode(&self) -> &'static str {
        if self.team_size <= 1 { "solo" } else { "team" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwItemDef {
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub amount: Option<i32>,
    #[serde(default)]
    pub enchants: Option<HashMap<String, i32>>,
    #[serde(default)]
    pub potion: Option<String>,
    #[serde(default)]
    pub uses: Option<i32>,
    /// Name and description of items that older clients show as something else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lore: Vec<String>,
}

impl SwItemDef {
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
            let pkey = format!("minecraft:{}", pot.to_ascii_lowercase());
            stack = stack.with(Comp::Potion(pkey));
        }
        if let Some(uses) = self.uses {
            let max_d = items.info(id).max_damage;
            if max_d > 0 && uses > 0 && uses < max_d {
                stack = stack.with(Comp::Damage(max_d - uses));
            }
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
pub struct SwLootRoll {
    pub chance: i32,
    pub items: Vec<SwItemDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwLootTable {
    pub rolls: Vec<SwLootRoll>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwKitDef {
    pub id: String,
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub armor: Vec<Option<SwItemDef>>,
    #[serde(default)]
    pub items: Vec<Option<SwItemDef>>,
}

#[derive(Clone, Debug)]
pub struct SwContent {
    pub settings: SwSettings,
    pub maps: BTreeMap<String, SwMapDef>,
    pub loot: BTreeMap<String, SwLootTable>,
    pub kits: BTreeMap<String, SwKitDef>,
}

impl SwContent {
    pub fn load_dir(dir: &Path) -> Result<Self, String> {
        let s_raw = std::fs::read_to_string(dir.join("skywars.json"))
            .map_err(|e| format!("reading skywars.json: {e}"))?;
        let settings: SwSettings =
            serde_json::from_str(&s_raw).map_err(|e| format!("parsing skywars.json: {e}"))?;

        let maps = load_json_map(&dir.join("maps"))?;
        let loot = load_json_map(&dir.join("loot"))?;
        let kits = load_json_map(&dir.join("kits"))?;
        Ok(Self {
            settings,
            maps,
            loot,
            kits,
        })
    }
}

fn load_json_map<T: serde::de::DeserializeOwned>(dir: &Path) -> Result<BTreeMap<String, T>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            paths.push(p);
        }
    }
    paths.sort();
    let mut out = BTreeMap::new();
    for p in paths {
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("bad filename {}", p.display()))?
            .to_owned();
        let raw = std::fs::read_to_string(&p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let val: T = serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", p.display()))?;
        out.insert(stem, val);
    }
    Ok(out)
}
