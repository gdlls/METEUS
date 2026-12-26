//! BedWars content loader (`content/bedwars/lobby.json` and `content/bedwars/data/*.yml`).

use crate::yaml::parse_yaml;
use anyhow::{Context, Result};
use mc_types::BlockPos;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ArenaGroup {
    OneVsOne,
    Solo,
    Doubles,
    ThreeVThree,
    FourVFour,
}

impl ArenaGroup {
    pub const ALL: [Self; 5] = [
        Self::OneVsOne,
        Self::Solo,
        Self::Doubles,
        Self::ThreeVThree,
        Self::FourVFour,
    ];

    pub fn from_name(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "1v1" => Self::OneVsOne,
            "solo" => Self::Solo,
            "doubles" | "duo" => Self::Doubles,
            "3v3v3v3" | "trio" => Self::ThreeVThree,
            _ => Self::FourVFour,
        }
    }

    /// A group typed by a player (`/bw join <group>`).
    pub fn by_name(s: &str) -> Option<Self> {
        let s = s.trim().to_ascii_lowercase();
        let known = [
            "1v1", "solo", "doubles", "duo", "3v3v3v3", "trio", "4v4v4v4", "squad",
        ];
        known.contains(&s.as_str()).then(|| Self::from_name(&s))
    }

    pub fn korean(self) -> &'static str {
        match self {
            Self::OneVsOne => "1대1",
            Self::Solo => "솔로",
            Self::Doubles => "듀오",
            Self::ThreeVThree => "트리오",
            Self::FourVFour => "스쿼드",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OneVsOne => "1v1",
            Self::Solo => "Solo",
            Self::Doubles => "Doubles",
            Self::ThreeVThree => "3v3v3v3",
            Self::FourVFour => "4v4v4v4",
        }
    }

    /// 3v3v3v3 and 4v4v4v4 share 4-team Hypixel generator/upgrade scales.
    pub fn is_four_team(self) -> bool {
        matches!(self, Self::ThreeVThree | Self::FourVFour)
    }

    /// Fixed rating-mode key: separates `bedwars:1v1` from `bedwars:solo` (Plan Section 9).
    pub fn rating_mode(self, max_in_team: usize) -> &'static str {
        match self {
            Self::OneVsOne => "bedwars:1v1",
            _ => match max_in_team {
                1 => "bedwars:solo",
                2 => "bedwars:duo",
                3 => "bedwars:trio",
                _ => "bedwars:squad",
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TeamColor {
    Red,
    Blue,
    Green,
    Yellow,
    Aqua,
    White,
    Pink,
    Gray,
}

impl TeamColor {
    pub fn from_name(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "RED" => Self::Red,
            "BLUE" => Self::Blue,
            "GREEN" => Self::Green,
            "YELLOW" => Self::Yellow,
            "AQUA" | "CYAN" => Self::Aqua,
            "WHITE" => Self::White,
            "PINK" | "MAGENTA" => Self::Pink,
            _ => Self::Gray,
        }
    }

    pub fn block_prefix(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Green => "lime",
            Self::Yellow => "yellow",
            Self::Aqua => "light_blue",
            Self::White => "white",
            Self::Pink => "pink",
            Self::Gray => "gray",
        }
    }

    pub fn korean(self) -> &'static str {
        match self {
            Self::Red => "빨강",
            Self::Blue => "파랑",
            Self::Green => "초록",
            Self::Yellow => "노랑",
            Self::Aqua => "하늘",
            Self::White => "하양",
            Self::Pink => "분홍",
            Self::Gray => "회색",
        }
    }

    /// Legacy color code for `{TeamColor}` in the language file.
    pub fn code(self) -> &'static str {
        match self {
            Self::Red => "&c",
            Self::Blue => "&9",
            Self::Green => "&a",
            Self::Yellow => "&e",
            Self::Aqua => "&b",
            Self::White => "&f",
            Self::Pink => "&d",
            Self::Gray => "&8",
        }
    }

    pub fn name(self) -> mc_text::Component {
        crate::lang::legacy(&format!("{}{}", self.code(), self.korean()))
    }

    pub fn wool_block(self) -> &'static str {
        match self {
            Self::Red => "minecraft:red_wool",
            Self::Blue => "minecraft:blue_wool",
            Self::Green => "minecraft:lime_wool",
            Self::Yellow => "minecraft:yellow_wool",
            Self::Aqua => "minecraft:light_blue_wool",
            Self::White => "minecraft:white_wool",
            Self::Pink => "minecraft:pink_wool",
            Self::Gray => "minecraft:gray_wool",
        }
    }

    pub fn terracotta_block(self) -> &'static str {
        match self {
            Self::Red => "minecraft:red_terracotta",
            Self::Blue => "minecraft:blue_terracotta",
            Self::Green => "minecraft:lime_terracotta",
            Self::Yellow => "minecraft:yellow_terracotta",
            Self::Aqua => "minecraft:light_blue_terracotta",
            Self::White => "minecraft:white_terracotta",
            Self::Pink => "minecraft:pink_terracotta",
            Self::Gray => "minecraft:gray_terracotta",
        }
    }

    pub fn glass_block(self) -> &'static str {
        match self {
            Self::Red => "minecraft:red_stained_glass",
            Self::Blue => "minecraft:blue_stained_glass",
            Self::Green => "minecraft:lime_stained_glass",
            Self::Yellow => "minecraft:yellow_stained_glass",
            Self::Aqua => "minecraft:light_blue_stained_glass",
            Self::White => "minecraft:white_stained_glass",
            Self::Pink => "minecraft:pink_stained_glass",
            Self::Gray => "minecraft:gray_stained_glass",
        }
    }

    pub fn rgb(self) -> i32 {
        match self {
            Self::Red => 0xFF5555,
            Self::Blue => 0x5555FF,
            Self::Green => 0x55FF55,
            Self::Yellow => 0xFFFF55,
            Self::Aqua => 0x55FFFF,
            Self::White => 0xFFFFFF,
            Self::Pink => 0xFF55FF,
            Self::Gray => 0xAAAAAA,
        }
    }

    pub fn mini_tag(self) -> &'static str {
        match self {
            Self::Red => "<red>",
            Self::Blue => "<blue>",
            Self::Green => "<green>",
            Self::Yellow => "<yellow>",
            Self::Aqua => "<aqua>",
            Self::White => "<white>",
            Self::Pink => "<light_purple>",
            Self::Gray => "<gray>",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocationDef {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

impl LocationDef {
    pub fn pos(&self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn block_pos(&self) -> BlockPos {
        BlockPos::new(
            self.x.floor() as i32,
            self.y.floor() as i32,
            self.z.floor() as i32,
        )
    }

    pub fn parse(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.split(',').map(str::trim).collect();
        if parts.len() < 3 {
            anyhow::bail!("invalid location '{s}'");
        }
        let x: f64 = parts[0].parse()?;
        let y: f64 = parts[1].parse()?;
        let z: f64 = parts[2].parse()?;
        let yaw: f32 = parts.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let pitch: f32 = parts.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        Ok(Self { x, y, z, yaw, pitch })
    }
}

#[derive(Clone, Debug)]
pub struct TeamDef {
    pub name: String,
    pub color: TeamColor,
    pub spawn: LocationDef,
    pub bed: BlockPos,
    pub shop: LocationDef,
    pub upgrade: LocationDef,
    pub iron: Vec<LocationDef>,
    pub gold: Vec<LocationDef>,
    pub emerald: Vec<LocationDef>,
}

#[derive(Clone, Debug)]
pub struct ArenaDef {
    pub id: String,
    pub display_name: String,
    pub group: ArenaGroup,
    pub min_players: usize,
    pub max_in_team: usize,
    pub allow_spectate: bool,
    pub spawn_protection: i32,
    pub shop_protection: i32,
    pub upgrades_protection: i32,
    pub generator_protection: i32,
    pub island_radius: f64,
    pub world_border: f64,
    pub y_kill_height: f64,
    pub max_build_y: i32,
    pub allow_map_break: bool,
    pub waiting: LocationDef,
    /// Corners of the waiting room, which disappears when the match starts.
    pub waiting_room: Option<(BlockPos, BlockPos)>,
    pub teams: Vec<TeamDef>,
    pub diamond_gens: Vec<LocationDef>,
    pub emerald_gens: Vec<LocationDef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LobbyAction {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub group: String,
}

#[derive(Clone, Debug)]
pub struct LobbyNpcDef {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub title: String,
    pub action: LobbyAction,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LobbyBoardDef {
    pub board: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct LobbyContent {
    pub world: String,
    pub npcs: Vec<LobbyNpcDef>,
    pub boards: Vec<LobbyBoardDef>,
}

#[derive(Clone, Debug)]
pub struct BedWarsConfig {
    pub rejoin_time_secs: u64,
    pub respawn_invuln_ticks: u64,
    pub countdown_regular: u64,
    pub countdown_half: u64,
    pub countdown_shortened: u64,
    pub countdown_restart: u64,
    pub player_respawn_secs: u64,
    pub shout_cooldown_secs: u64,
    pub heal_pool_team_only: bool,
    pub tnt_barycenter_y: f64,
    pub tnt_strength_reduction: f64,
    pub tnt_y_reduction: f64,
    pub tnt_damage_self: f32,
    pub tnt_damage_teammate: f32,
    pub tnt_damage_other: f32,
    pub fireball_explosion_size: f32,
    pub fireball_speed_mult: f64,
    pub fireball_make_fire: bool,
    pub fireball_kb_h: f64,
    pub fireball_kb_v: f64,
    pub fireball_cooldown_ticks: u64,
    pub fireball_damage_self: f32,
    pub fireball_damage_enemy: f32,
    pub fireball_damage_teammate: f32,
    pub enable_gen_split: bool,
    pub lobby_spawn: LocationDef,
    pub lobby_void_tp: bool,
    pub lobby_void_height: f64,
    pub blast_endstone: f32,
    pub blast_glass: f32,
    pub ray_blocked_by_glass: bool,
    pub tnt_auto_ignite: bool,
    pub tnt_fuse_ticks: i32,
}

impl Default for BedWarsConfig {
    fn default() -> Self {
        Self {
            rejoin_time_secs: 300,
            respawn_invuln_ticks: 20,
            countdown_regular: 40,
            countdown_half: 25,
            countdown_shortened: 5,
            countdown_restart: 15,
            player_respawn_secs: 5,
            shout_cooldown_secs: 30,
            heal_pool_team_only: true,
            tnt_barycenter_y: 0.5,
            tnt_strength_reduction: 5.0,
            tnt_y_reduction: 2.0,
            tnt_damage_self: 1.0,
            tnt_damage_teammate: 5.0,
            tnt_damage_other: 10.0,
            fireball_explosion_size: 3.0,
            fireball_speed_mult: 10.0,
            fireball_make_fire: false,
            fireball_kb_h: 1.0,
            fireball_kb_v: 0.65,
            fireball_cooldown_ticks: 10,
            fireball_damage_self: 2.0,
            fireball_damage_enemy: 2.0,
            fireball_damage_teammate: 0.0,
            enable_gen_split: true,
            lobby_spawn: LocationDef {
                x: 223.5,
                y: 115.0,
                z: 248.5,
                yaw: 90.0,
                pitch: 0.0,
            },
            lobby_void_tp: true,
            lobby_void_height: 0.0,
            blast_endstone: 69.0,
            blast_glass: 300.0,
            ray_blocked_by_glass: true,
            tnt_auto_ignite: true,
            tnt_fuse_ticks: 45,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Currency {
    Iron,
    Gold,
    Diamond,
    Emerald,
}

impl Currency {
    pub fn from_name(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "gold" => Self::Gold,
            "diamond" => Self::Diamond,
            "emerald" => Self::Emerald,
            _ => Self::Iron,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Iron => "minecraft:iron_ingot",
            Self::Gold => "minecraft:gold_ingot",
            Self::Diamond => "minecraft:diamond",
            Self::Emerald => "minecraft:emerald",
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuyItemDef {
    pub material: String,
    pub count: i32,
    pub auto_equip: bool,
    pub enchants: Vec<(String, i32)>,
    pub potion_effects: Vec<(String, i32, i32)>,
    pub name: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ShopTierDef {
    pub key: String,
    pub icon: String,
    pub icon_count: i32,
    pub cost: i32,
    pub currency: Currency,
    pub buy_items: Vec<BuyItemDef>,
}

#[derive(Clone, Debug)]
pub struct ShopContentDef {
    pub id: String,
    pub path: String,
    pub slot: usize,
    pub weight: i32,
    pub is_permanent: bool,
    pub is_downgradable: bool,
    pub is_unbreakable: bool,
    pub tiers: Vec<ShopTierDef>,
}

#[derive(Clone, Debug)]
pub struct ShopCategoryDef {
    pub id: String,
    pub slot: usize,
    pub icon: String,
    pub items: Vec<ShopContentDef>,
}

#[derive(Clone, Debug)]
pub struct QuickBuyDefault {
    pub slot: usize,
    pub path: String,
}

#[derive(Clone, Debug)]
pub struct ShopConfig {
    pub categories: Vec<ShopCategoryDef>,
    pub quick_buy_defaults: Vec<QuickBuyDefault>,
    pub silverfish_health: f32,
    pub silverfish_damage: f32,
    pub silverfish_speed: f64,
    pub silverfish_despawn_secs: u64,
    pub iron_golem_health: f32,
    pub iron_golem_speed: f64,
    pub iron_golem_despawn_secs: u64,
    /// Ice balls and brittle ice.
    pub frost: meteus_sim::instance::frost::FrostRules,
    pub ice_ball_cooldown_ticks: i32,
}

#[derive(Clone, Debug)]
pub struct UpgradeTierDef {
    pub cost: i32,
    pub currency: Currency,
    pub receive: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct UpgradesConfig {
    pub trap_start_price: i32,
    pub trap_increment_price: i32,
    pub trap_queue_limit: usize,
    pub upgrades: BTreeMap<String, Vec<UpgradeTierDef>>,
    pub traps: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct XpRewards {
    pub per_minute: i64,
    pub per_teammate: i64,
    pub game_win: i64,
    pub bed_destroyed: i64,
    pub regular_kill: i64,
    pub final_kill: i64,
}

#[derive(Clone, Debug)]
pub struct MoneyRewards {
    pub per_minute: i64,
    pub per_teammate: i64,
    pub game_win: i64,
    pub bed_destroyed: i64,
    pub final_kill: i64,
    pub regular_kill: i64,
}

#[derive(Clone, Debug)]
pub struct BedWarsContent {
    pub lobby: LobbyContent,
    pub config: BedWarsConfig,
    pub arenas: Vec<ArenaDef>,
    pub shop: ShopConfig,
    pub upgrades: UpgradesConfig,
    pub xp_rewards: XpRewards,
    pub money_rewards: MoneyRewards,
    pub sounds: crate::sounds::Sounds,
}

impl BedWarsContent {
    pub fn content_root() -> PathBuf {
        if let Ok(p) = std::env::var("METEUS_CONTENT") {
            let pb = PathBuf::from(p).join("bedwars");
            if pb.is_dir() {
                return pb;
            }
        }
        let direct = PathBuf::from("content/bedwars");
        if direct.is_dir() {
            return direct;
        }
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("content")
            .join("bedwars")
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::content_root())
    }

    pub fn load_from(root: &Path) -> Result<Self> {
        let lobby = load_lobby(&root.join("lobby.json"))?;
        let data = root.join("data");
        let config = load_config(&data.join("config.yml"))?;
        let arenas = load_arenas(&data.join("Arenas"))?;
        let shop = load_shop(&data.join("shop.yml"))?;
        let upgrades = load_upgrades(&data.join("upgrades2.yml"))?;
        let xp_rewards = load_levels(&data.join("levels.yml"))?;
        let money_rewards = load_rewards(&data.join("rewards.yml"))?;
        let sounds = crate::sounds::load(&data.join("sounds.yml"))?;
        Ok(Self {
            lobby,
            config,
            arenas,
            shop,
            upgrades,
            xp_rewards,
            money_rewards,
            sounds,
        })
    }
}

fn load_lobby(path: &Path) -> Result<LobbyContent> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let v: Value = serde_json::from_str(&raw)?;
    let world = v
        .get("world")
        .and_then(Value::as_str)
        .unwrap_or("bwlobby")
        .to_owned();
    let mut npcs = Vec::new();
    if let Some(arr) = v.get("npcs").and_then(Value::as_array) {
        for n in arr {
            let action: LobbyAction =
                serde_json::from_value(n.get("action").cloned().unwrap_or(Value::Object(Map::new())))?;
            npcs.push(LobbyNpcDef {
                id: n.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
                x: n.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                y: n.get("y").and_then(Value::as_f64).unwrap_or(64.0),
                z: n.get("z").and_then(Value::as_f64).unwrap_or(0.0),
                yaw: n.get("yaw").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                title: n.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
                action,
            });
        }
    }
    let boards = match v.get("boards") {
        Some(b) => serde_json::from_value(b.clone())?,
        None => Vec::new(),
    };
    Ok(LobbyContent { world, npcs, boards })
}

fn load_config(path: &Path) -> Result<BedWarsConfig> {
    let raw = std::fs::read_to_string(path)?;
    let v = parse_yaml(&raw)?;
    let mut cfg = BedWarsConfig::default();
    if let Some(n) = v.get("rejoin-time").and_then(Value::as_u64) {
        cfg.rejoin_time_secs = n;
    }
    if let Some(ms) = v.get("re-spawn-invulnerability").and_then(Value::as_u64) {
        cfg.respawn_invuln_ticks = (ms / 50).max(1);
    }
    if let Some(c) = v.get("countdowns") {
        cfg.countdown_regular = c.get("game-start-regular").and_then(Value::as_u64).unwrap_or(40);
        cfg.countdown_half = c
            .get("game-start-half-arena")
            .and_then(Value::as_u64)
            .unwrap_or(25);
        cfg.countdown_shortened = c.get("game-start-shortened").and_then(Value::as_u64).unwrap_or(5);
        cfg.countdown_restart = c.get("game-restart").and_then(Value::as_u64).unwrap_or(15);
        cfg.player_respawn_secs = c.get("player-re-spawn").and_then(Value::as_u64).unwrap_or(5);
    }
    cfg.shout_cooldown_secs = v.get("shout-cmd-cooldown").and_then(Value::as_u64).unwrap_or(30);
    if let Some(hp) = v.pointer("/performance-settings/heal-pool") {
        cfg.heal_pool_team_only = hp
            .get("seen-by-team-only")
            .and_then(Value::as_bool)
            .or_else(|| hp.pointer("/enable/seen-by-team-only").and_then(Value::as_bool))
            .unwrap_or(true);
    }
    if let Some(tj) = v.get("tnt-jump-settings") {
        cfg.tnt_barycenter_y = tj
            .get("barycenter-alteration-in-y")
            .and_then(Value::as_f64)
            .unwrap_or(0.5);
        cfg.tnt_strength_reduction = tj
            .get("strength-reduction-constant")
            .and_then(Value::as_f64)
            .unwrap_or(5.0);
        cfg.tnt_y_reduction = tj
            .get("y-axis-reduction-constant")
            .and_then(Value::as_f64)
            .unwrap_or(2.0);
        cfg.tnt_damage_self = tj.get("damage-self").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        cfg.tnt_damage_teammate = tj.get("damage-teammates").and_then(Value::as_f64).unwrap_or(5.0) as f32;
        cfg.tnt_damage_other = tj.get("damage-others").and_then(Value::as_f64).unwrap_or(10.0) as f32;
    }
    if let Some(fb) = v.get("fireball") {
        cfg.fireball_explosion_size = fb.get("explosion-size").and_then(Value::as_f64).unwrap_or(3.0) as f32;
        cfg.fireball_speed_mult = fb.get("speed-multiplier").and_then(Value::as_f64).unwrap_or(10.0);
        cfg.fireball_make_fire = fb.get("make-fire").and_then(Value::as_bool).unwrap_or(false);
        cfg.fireball_kb_h = fb
            .pointer("/knockback/horizontal")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        cfg.fireball_kb_v = fb
            .pointer("/knockback/vertical")
            .and_then(Value::as_f64)
            .unwrap_or(0.65);
        let cd_secs = fb.get("cooldown").and_then(Value::as_f64).unwrap_or(0.5);
        cfg.fireball_cooldown_ticks = (cd_secs * 20.0).round().max(0.0) as u64;
        cfg.fireball_damage_self = fb.pointer("/damage/self").and_then(Value::as_f64).unwrap_or(2.0) as f32;
        cfg.fireball_damage_enemy = fb.pointer("/damage/enemy").and_then(Value::as_f64).unwrap_or(2.0) as f32;
        cfg.fireball_damage_teammate = fb
            .pointer("/damage/teammates")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
    }
    cfg.enable_gen_split = v.get("enable-gen-split").and_then(Value::as_bool).unwrap_or(true);
    if let Some(s) = v.get("lobbyLoc").and_then(Value::as_str) {
        cfg.lobby_spawn = LocationDef::parse(s)?;
    }
    cfg.lobby_void_tp = v
        .pointer("/lobby-settings/void-tp")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    cfg.lobby_void_height = v
        .pointer("/lobby-settings/void-height")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if let Some(bp) = v.get("blast-protection") {
        cfg.blast_endstone = bp.get("end-stone").and_then(Value::as_f64).unwrap_or(69.0) as f32;
        cfg.blast_glass = bp.get("glass").and_then(Value::as_f64).unwrap_or(300.0) as f32;
        cfg.ray_blocked_by_glass = bp
            .get("ray-blocked-by-glass")
            .and_then(Value::as_bool)
            .unwrap_or(true);
    }
    if let Some(tp) = v.get("tnt-prime-settings") {
        cfg.tnt_auto_ignite = tp.get("auto-ignite").and_then(Value::as_bool).unwrap_or(true);
        cfg.tnt_fuse_ticks = tp.get("fuse-ticks").and_then(Value::as_i64).unwrap_or(45) as i32;
    }
    Ok(cfg)
}

fn load_arenas(dir: &Path) -> Result<Vec<ArenaDef>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "yml"))
        .collect();
    paths.sort();
    let mut arenas = Vec::with_capacity(paths.len());
    for p in paths {
        let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_owned();
        let raw = std::fs::read_to_string(&p)?;
        let v = parse_yaml(&raw).with_context(|| format!("parsing arena {}", p.display()))?;
        arenas.push(parse_arena(&id, &v)?);
    }
    Ok(arenas)
}

fn loc_list(v: Option<&Value>) -> Result<Vec<LocationDef>> {
    let mut out = Vec::new();
    if let Some(arr) = v.and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                out.push(LocationDef::parse(s)?);
            }
        }
    }
    Ok(out)
}

fn parse_arena(id: &str, v: &Value) -> Result<ArenaDef> {
    let group = ArenaGroup::from_name(v.get("group").and_then(Value::as_str).unwrap_or("Solo"));
    let display_name = v
        .get("display-name")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_owned();
    let waiting = LocationDef::parse(
        v.pointer("/waiting/Loc")
            .and_then(Value::as_str)
            .unwrap_or("0,100,0,0,0"),
    )?;
    let corner = |key: &str| -> Result<Option<BlockPos>> {
        v.pointer(key)
            .and_then(Value::as_str)
            .map(|s| Ok(LocationDef::parse(s)?.block_pos()))
            .transpose()
    };
    let waiting_room = corner("/waiting/Pos1")?.zip(corner("/waiting/Pos2")?);
    let mut teams = Vec::new();
    if let Some(tm) = v.get("Team").and_then(Value::as_object) {
        for (name, tv) in tm {
            let color = TeamColor::from_name(tv.get("Color").and_then(Value::as_str).unwrap_or(name));
            let spawn = LocationDef::parse(tv.get("Spawn").and_then(Value::as_str).unwrap_or("0,64,0,0,0"))?;
            let bed =
                LocationDef::parse(tv.get("Bed").and_then(Value::as_str).unwrap_or("0,64,0"))?.block_pos();
            let shop = LocationDef::parse(tv.get("Shop").and_then(Value::as_str).unwrap_or("0,64,0,0,0"))?;
            let upgrade =
                LocationDef::parse(tv.get("Upgrade").and_then(Value::as_str).unwrap_or("0,64,0,0,0"))?;
            teams.push(TeamDef {
                name: name.clone(),
                color,
                spawn,
                bed,
                shop,
                upgrade,
                iron: loc_list(tv.get("Iron"))?,
                gold: loc_list(tv.get("Gold"))?,
                emerald: loc_list(tv.get("Emerald"))?,
            });
        }
    }
    Ok(ArenaDef {
        id: id.to_owned(),
        display_name,
        group,
        min_players: v.get("minPlayers").and_then(Value::as_u64).unwrap_or(2) as usize,
        max_in_team: v.get("maxInTeam").and_then(Value::as_u64).unwrap_or(1) as usize,
        allow_spectate: v.get("allowSpectate").and_then(Value::as_bool).unwrap_or(true),
        spawn_protection: v.get("spawn-protection").and_then(Value::as_i64).unwrap_or(3) as i32,
        shop_protection: v.get("shop-protection").and_then(Value::as_i64).unwrap_or(1) as i32,
        upgrades_protection: v.get("upgrades-protection").and_then(Value::as_i64).unwrap_or(1) as i32,
        generator_protection: v.get("generator-protection").and_then(Value::as_i64).unwrap_or(1) as i32,
        island_radius: v.get("island-radius").and_then(Value::as_f64).unwrap_or(17.0),
        world_border: v.get("worldBorder").and_then(Value::as_f64).unwrap_or(300.0),
        y_kill_height: v.get("y-kill-height").and_then(Value::as_f64).unwrap_or(-1.0),
        max_build_y: v.get("max-build-y").and_then(Value::as_i64).unwrap_or(100) as i32,
        allow_map_break: v.get("allow-map-break").and_then(Value::as_bool).unwrap_or(false),
        waiting,
        waiting_room,
        teams,
        diamond_gens: loc_list(v.pointer("/generator/Diamond"))?,
        emerald_gens: loc_list(v.pointer("/generator/Emerald"))?,
    })
}

fn parse_enchants(s: &str) -> Vec<(String, i32)> {
    s.split(',')
        .filter_map(|part| {
            let mut it = part.split_whitespace();
            let raw = it.next()?;
            let lvl: i32 = it.next().and_then(|n| n.parse().ok()).unwrap_or(1);
            let mapped = match raw.to_ascii_uppercase().as_str() {
                "SHARPNESS" | "DAMAGE_ALL" => "minecraft:sharpness",
                "PROTECTION" | "PROTECTION_ENVIRONMENTAL" => "minecraft:protection",
                "EFFICIENCY" | "DIG_SPEED" => "minecraft:efficiency",
                "KNOCKBACK" => "minecraft:knockback",
                "POWER" | "ARROW_DAMAGE" => "minecraft:power",
                "PUNCH" | "ARROW_KNOCKBACK" => "minecraft:punch",
                "PIERCING" => "minecraft:piercing",
                "QUICK_CHARGE" => "minecraft:quick_charge",
                "MULTISHOT" => "minecraft:multishot",
                other => return Some((format!("minecraft:{}", other.to_ascii_lowercase()), lvl)),
            };
            Some((mapped.to_owned(), lvl))
        })
        .collect()
}

fn parse_potions(s: &str) -> Vec<(String, i32, i32)> {
    s.split(',')
        .filter_map(|part| {
            let mut it = part.split_whitespace();
            let raw = it.next()?;
            let secs: i32 = it.next().and_then(|n| n.parse().ok()).unwrap_or(30);
            let amp: i32 = it.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            let mapped = match raw.to_ascii_uppercase().as_str() {
                "JUMP_BOOST" | "JUMP" => "minecraft:jump_boost",
                "SPEED" => "minecraft:speed",
                "INVISIBILITY" => "minecraft:invisibility",
                "RESISTANCE" | "DAMAGE_RESISTANCE" => "minecraft:resistance",
                "SLOWNESS" | "SLOW" => "minecraft:slowness",
                "SLOW_FALLING" => "minecraft:slow_falling",
                other => {
                    return Some((
                        format!("minecraft:{}", other.to_ascii_lowercase()),
                        secs * 20,
                        amp,
                    ));
                }
            };
            Some((mapped.to_owned(), secs * 20, amp))
        })
        .collect()
}

fn map_material(s: &str) -> String {
    match s.trim().to_ascii_uppercase().as_str() {
        "WOOD_SWORD" | "WOODEN_SWORD" => "minecraft:wooden_sword".into(),
        "WOOD_PICKAXE" | "WOODEN_PICKAXE" => "minecraft:wooden_pickaxe".into(),
        "WOOD_AXE" | "WOODEN_AXE" => "minecraft:wooden_axe".into(),
        "GOLD_PICKAXE" | "GOLDEN_PICKAXE" => "minecraft:golden_pickaxe".into(),
        "GOLD_AXE" | "GOLDEN_AXE" => "minecraft:golden_axe".into(),
        other => format!("minecraft:{}", other.to_ascii_lowercase()),
    }
}

fn load_shop(path: &Path) -> Result<ShopConfig> {
    let raw = std::fs::read_to_string(path)?;
    let v = parse_yaml(&raw)?;
    let mut categories = Vec::new();
    let cat_keys = [
        "blocks-category",
        "melee-category",
        "armor-category",
        "tools-category",
        "ranged-category",
        "potions-category",
        "utility-category",
    ];
    for key in cat_keys {
        let Some(cat_v) = v.get(key) else { continue };
        let slot = cat_v.get("category-slot").and_then(Value::as_u64).unwrap_or(1) as usize;
        let icon = cat_v
            .pointer("/category-item/material")
            .and_then(Value::as_str)
            .map(map_material)
            .unwrap_or_else(|| "minecraft:stone".into());
        let mut items = Vec::new();
        if let Some(contents) = cat_v.get("category-content").and_then(Value::as_object) {
            for (cid, cv) in contents {
                let settings = cv.get("content-settings");
                let cslot = settings
                    .and_then(|s| s.get("content-slot"))
                    .and_then(Value::as_u64)
                    .unwrap_or(19) as usize;
                let weight = settings
                    .and_then(|s| s.get("weight"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                let is_permanent = settings
                    .and_then(|s| s.get("is-permanent"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let is_downgradable = settings
                    .and_then(|s| s.get("is-downgradable"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let is_unbreakable = settings
                    .and_then(|s| s.get("is-unbreakable"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut tiers = Vec::new();
                if let Some(tmap) = cv.get("content-tiers").and_then(Value::as_object) {
                    for (tkey, tv) in tmap {
                        let icon_m = tv
                            .pointer("/tier-item/material")
                            .and_then(Value::as_str)
                            .map(map_material)
                            .unwrap_or_else(|| "minecraft:stone".into());
                        let icon_count = tv
                            .pointer("/tier-item/amount")
                            .and_then(Value::as_i64)
                            .unwrap_or(1) as i32;
                        let cost = tv
                            .pointer("/tier-settings/cost")
                            .and_then(Value::as_i64)
                            .unwrap_or(10) as i32;
                        let currency = Currency::from_name(
                            tv.pointer("/tier-settings/currency")
                                .and_then(Value::as_str)
                                .unwrap_or("iron"),
                        );
                        let mut buy_items = Vec::new();
                        if let Some(bmap) = tv.get("buy-items").and_then(Value::as_object) {
                            for bv in bmap.values() {
                                let mat = bv
                                    .get("material")
                                    .and_then(Value::as_str)
                                    .map(map_material)
                                    .unwrap_or_else(|| icon_m.clone());
                                let count = bv.get("amount").and_then(Value::as_i64).unwrap_or(1) as i32;
                                let auto_equip =
                                    bv.get("auto-equip").and_then(Value::as_bool).unwrap_or(false);
                                let enchants = bv
                                    .get("enchants")
                                    .and_then(Value::as_str)
                                    .map(parse_enchants)
                                    .unwrap_or_default();
                                let potion_effects = bv
                                    .get("potion")
                                    .and_then(Value::as_str)
                                    .map(parse_potions)
                                    .unwrap_or_default();
                                let name = bv.get("name").and_then(Value::as_str).map(str::to_owned);
                                buy_items.push(BuyItemDef {
                                    material: mat,
                                    count,
                                    auto_equip,
                                    enchants,
                                    potion_effects,
                                    name,
                                });
                            }
                        }
                        tiers.push(ShopTierDef {
                            key: tkey.clone(),
                            icon: icon_m,
                            icon_count,
                            cost,
                            currency,
                            buy_items,
                        });
                    }
                }
                items.push(ShopContentDef {
                    id: cid.clone(),
                    path: format!("{key}.category-content.{cid}"),
                    slot: cslot,
                    weight,
                    is_permanent,
                    is_downgradable,
                    is_unbreakable,
                    tiers,
                });
            }
        }
        items.sort_by_key(|x| x.slot);
        categories.push(ShopCategoryDef {
            id: key.to_owned(),
            slot,
            icon,
            items,
        });
    }
    categories.sort_by_key(|c| c.slot);

    let mut quick_buy_defaults = Vec::new();
    if let Some(qmap) = v.get("quick-buy-defaults").and_then(Value::as_object) {
        for qv in qmap.values() {
            let slot = qv.get("slot").and_then(Value::as_u64).unwrap_or(19) as usize;
            let path = qv.get("path").and_then(Value::as_str).unwrap_or("").to_owned();
            if !path.is_empty() {
                quick_buy_defaults.push(QuickBuyDefault { slot, path });
            }
        }
    }
    quick_buy_defaults.sort_by_key(|q| q.slot);

    let sp = v.get("shop-specials");
    let special = |path: &str, default: f64| {
        sp.and_then(|s| s.pointer(path))
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(default)
    };
    Ok(ShopConfig {
        frost: meteus_sim::instance::frost::FrostRules {
            ice_ball_damage: special("/ice-ball/damage", 1.0) as f32,
            ice_ball_freeze: (special("/ice-ball/freeze", 3.0) * 20.0) as i32,
            crack_ticks: special("/brittle-ice/crack-ticks", 8.0) as u64,
            keep_cracking: true,
            leather_protects: false,
        },
        ice_ball_cooldown_ticks: special("/ice-ball/cooldown", 10.0) as i32,
        categories,
        quick_buy_defaults,
        silverfish_health: sp
            .and_then(|s| s.pointer("/silverfish/health"))
            .and_then(Value::as_f64)
            .unwrap_or(8.0) as f32,
        silverfish_damage: sp
            .and_then(|s| s.pointer("/silverfish/damage"))
            .and_then(Value::as_f64)
            .unwrap_or(4.0) as f32,
        silverfish_speed: sp
            .and_then(|s| s.pointer("/silverfish/speed"))
            .and_then(Value::as_f64)
            .unwrap_or(0.25),
        silverfish_despawn_secs: sp
            .and_then(|s| s.pointer("/silverfish/despawn"))
            .and_then(Value::as_u64)
            .unwrap_or(15),
        iron_golem_health: sp
            .and_then(|s| s.pointer("/iron-golem/health"))
            .and_then(Value::as_f64)
            .unwrap_or(100.0) as f32,
        iron_golem_speed: sp
            .and_then(|s| s.pointer("/iron-golem/speed"))
            .and_then(Value::as_f64)
            .unwrap_or(0.25),
        iron_golem_despawn_secs: sp
            .and_then(|s| s.pointer("/iron-golem/despawn"))
            .and_then(Value::as_u64)
            .unwrap_or(240),
    })
}

fn load_upgrades(path: &Path) -> Result<UpgradesConfig> {
    let raw = std::fs::read_to_string(path)?;
    let v = parse_yaml(&raw)?;
    let ds = v.get("default-upgrades-settings");
    let trap_start_price = ds
        .and_then(|d| d.get("trap-start-price"))
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let trap_increment_price = ds
        .and_then(|d| d.get("trap-increment-price"))
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let trap_queue_limit = ds
        .and_then(|d| d.get("trap-queue-limit"))
        .and_then(Value::as_u64)
        .unwrap_or(3) as usize;

    let mut upgrades = BTreeMap::new();
    let mut traps = BTreeMap::new();
    if let Some(obj) = v.as_object() {
        for (k, uv) in obj {
            if k.starts_with("upgrade-") {
                let mut tiers = Vec::new();
                if let Some(uobj) = uv.as_object() {
                    let mut keys: Vec<&String> = uobj.keys().filter(|tk| tk.starts_with("tier-")).collect();
                    keys.sort();
                    for tk in keys {
                        let tv = &uobj[tk];
                        let cost = tv.get("cost").and_then(Value::as_i64).unwrap_or(2) as i32;
                        let currency = Currency::from_name(
                            tv.get("currency").and_then(Value::as_str).unwrap_or("diamond"),
                        );
                        let receive = tv
                            .get("receive")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                            .unwrap_or_default();
                        tiers.push(UpgradeTierDef {
                            cost,
                            currency,
                            receive,
                        });
                    }
                }
                upgrades.insert(k.clone(), tiers);
            } else if k.starts_with("base-trap-") {
                let receive = uv
                    .get("receive")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default();
                traps.insert(k.clone(), receive);
            }
        }
    }
    Ok(UpgradesConfig {
        trap_start_price,
        trap_increment_price,
        trap_queue_limit,
        upgrades,
        traps,
    })
}

fn load_levels(path: &Path) -> Result<XpRewards> {
    // Only parse the header lines before the 9,000-line prestige table if huge, or parse whole file.
    let raw = std::fs::read_to_string(path)?;
    let v = parse_yaml(&raw)?;
    let xr = v.get("xp-rewards");
    Ok(XpRewards {
        per_minute: xr
            .and_then(|x| x.get("per-minute"))
            .and_then(Value::as_i64)
            .unwrap_or(20),
        per_teammate: xr
            .and_then(|x| x.get("per-teammate"))
            .and_then(Value::as_i64)
            .unwrap_or(150),
        game_win: xr
            .and_then(|x| x.get("game-win"))
            .and_then(Value::as_i64)
            .unwrap_or(250),
        bed_destroyed: xr
            .and_then(|x| x.get("bed-destroyed"))
            .and_then(Value::as_i64)
            .unwrap_or(15),
        regular_kill: xr
            .and_then(|x| x.get("regular-kill"))
            .and_then(Value::as_i64)
            .unwrap_or(10),
        final_kill: xr
            .and_then(|x| x.get("final-kill"))
            .and_then(Value::as_i64)
            .unwrap_or(15),
    })
}

fn load_rewards(path: &Path) -> Result<MoneyRewards> {
    let raw = std::fs::read_to_string(path)?;
    let v = parse_yaml(&raw)?;
    let mr = v.get("money-rewards");
    Ok(MoneyRewards {
        per_minute: mr
            .and_then(|x| x.get("per-minute"))
            .and_then(Value::as_i64)
            .unwrap_or(5),
        per_teammate: mr
            .and_then(|x| x.get("per-teammate"))
            .and_then(Value::as_i64)
            .unwrap_or(30),
        game_win: mr
            .and_then(|x| x.get("game-win"))
            .and_then(Value::as_i64)
            .unwrap_or(90),
        bed_destroyed: mr
            .and_then(|x| x.get("bed-destroyed"))
            .and_then(Value::as_i64)
            .unwrap_or(60),
        final_kill: mr
            .and_then(|x| x.get("final-kill"))
            .and_then(Value::as_i64)
            .unwrap_or(40),
        regular_kill: mr
            .and_then(|x| x.get("regular-kill"))
            .and_then(Value::as_i64)
            .unwrap_or(10),
    })
}

/// Computes `(level, remainder_xp, next_cost)` and prestige star display from total BedWars XP.
pub fn level_from_xp(total_xp: i64) -> (u32, i64, i64) {
    let mut rem = total_xp.max(0);
    let mut lvl = 1u32;
    loop {
        let cost = if lvl >= 1000 { 1500 } else { 1000 };
        if rem < cost {
            return (lvl, rem, cost);
        }
        rem -= cost;
        lvl += 1;
    }
}

pub fn format_level_star(level: u32) -> String {
    let tag = match level {
        0..=99 => "<gray>",
        100..=199 => "<white>",
        200..=299 => "<gold>",
        300..=399 => "<aqua>",
        400..=499 => "<dark_green>",
        500..=599 => "<dark_aqua>",
        600..=699 => "<dark_red>",
        700..=799 => "<light_purple>",
        800..=899 => "<blue>",
        900..=999 => "<dark_purple>",
        _ => "<rainbow>",
    };
    format!(
        "{tag}[{level}✫]</{}>",
        tag.trim_start_matches('<').trim_end_matches('>')
    )
}
