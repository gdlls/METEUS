//! Shared runtime state for a single BedWars arena instance.

use crate::content::{
    ArenaDef, BedWarsConfig, MoneyRewards, ShopConfig, TeamColor, TeamDef, UpgradesConfig, XpRewards,
};
use crate::generators::GeneratorRuntime;
use crate::npc::NpcSet;
use mc_types::BlockPos;
use meteus_sim::item::ItemStack;
use std::collections::{HashMap, HashSet, VecDeque};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BwMatchState {
    Waiting,
    Starting,
    Playing,
    Ending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    ShopMain,
    ShopCategory(usize),
    /// Which quick buy slot gets `BwPlayerState::adding`.
    QuickBuyAdd,
    UpgradesMain,
    Traps,
    TeamSelector,
    CompassMain,
    CompassComms,
    CompassTracker,
    /// Team or resource for quick message `n`.
    CompassPick(usize),
}

#[derive(Clone, Debug)]
pub struct TeamState {
    pub def: TeamDef,
    pub members: HashSet<Uuid>,
    pub alive: HashSet<Uuid>,
    /// Everyone who started the match in this team, also after leaving; used for its results.
    pub roster: Vec<Uuid>,
    pub bed_destroyed: bool,
    pub eliminated: bool,
    pub sharpness: u8,
    pub protection: u8,
    pub haste: u8,
    pub forge: u8,
    pub heal_pool: bool,
    pub dragon_buff: bool,
    pub traps: VecDeque<String>,
    pub last_trap_secs: Option<u64>,
}

impl TeamState {
    pub fn from_def(def: TeamDef) -> Self {
        Self {
            def,
            members: HashSet::new(),
            alive: HashSet::new(),
            roster: Vec::new(),
            bed_destroyed: false,
            eliminated: false,
            sharpness: 0,
            protection: 0,
            haste: 0,
            forge: 0,
            heal_pool: false,
            dragon_buff: false,
            traps: VecDeque::new(),
            last_trap_secs: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BwPlayerState {
    pub name: String,
    pub kills: u32,
    pub final_kills: u32,
    pub deaths: u32,
    pub final_deaths: u32,
    pub beds_broken: u32,
    /// Permanent armor tier: 0=leather, 1=chainmail, 2=iron, 3=diamond.
    pub armor_tier: u8,
    /// Pickaxe tier: 0=none, 1=wooden, 2=iron, 3=golden, 4=diamond.
    pub pickaxe_tier: u8,
    /// Axe tier: 0=none, 1=wooden, 2=stone, 3=iron, 4=diamond.
    pub axe_tier: u8,
    pub has_shears: bool,
    pub quick_buy: [Option<String>; 21],
    /// Shop entry whose quick buy slot is being chosen.
    pub adding: Option<String>,
    pub respawn_timer_secs: Option<u64>,
    pub spawn_invuln_until_tick: u64,
    pub invis_until_tick: u64,
    pub milk_until_secs: u64,
    pub last_hit: Option<(Uuid, u64)>,
    /// Type of the last damage taken, for the death message.
    pub last_damage: String,
    pub last_fireball_tick: u64,
    pub last_shout_secs: u64,
    pub tracker_team: Option<usize>,
    /// The open game menu and its container id.
    pub active_menu: Option<(MenuKind, i32)>,
    /// Ender chest kept while the player is disconnected.
    pub ender_chest: Vec<ItemStack>,
    pub xp_earned: i64,
    pub coins_earned: i64,
}

impl BwPlayerState {
    pub fn new(name: String, shop: &ShopConfig) -> Self {
        let mut quick_buy: [Option<String>; 21] = std::array::from_fn(|_| None);
        for q in &shop.quick_buy_defaults {
            if let Some(idx) = quick_buy_slot_to_index(q.slot) {
                quick_buy[idx] = Some(q.path.clone());
            }
        }
        Self {
            name,
            kills: 0,
            final_kills: 0,
            deaths: 0,
            final_deaths: 0,
            beds_broken: 0,
            armor_tier: 0,
            pickaxe_tier: 0,
            axe_tier: 0,
            has_shears: false,
            quick_buy,
            adding: None,
            respawn_timer_secs: None,
            spawn_invuln_until_tick: 0,
            invis_until_tick: 0,
            milk_until_secs: 0,
            last_hit: None,
            last_damage: String::new(),
            last_fireball_tick: 0,
            last_shout_secs: 0,
            tracker_team: None,
            active_menu: None,
            ender_chest: Vec::new(),
            xp_earned: 0,
            coins_earned: 0,
        }
    }
}

/// Maps 54-slot chest quick-buy slots (rows 2..=4, cols 1..=7) to 0..=20.
pub fn quick_buy_slot_to_index(slot: usize) -> Option<usize> {
    let row = slot / 9;
    let col = slot % 9;
    if (2..=4).contains(&row) && (1..=7).contains(&col) {
        Some((row - 2) * 7 + (col - 1))
    } else {
        None
    }
}

pub fn quick_buy_index_to_slot(idx: usize) -> usize {
    (2 + idx / 7) * 9 + 1 + (idx % 7)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TowerFacing {
    North,
    South,
    East,
    West,
}

#[derive(Clone, Debug)]
pub struct TowerTask {
    pub origin: BlockPos,
    pub facing: TowerFacing,
    pub color: TeamColor,
    pub step: usize,
}

#[derive(Clone, Debug)]
pub struct EggBridgeTask {
    pub player: Uuid,
    pub projectile_id: i32,
    pub color: TeamColor,
    pub origin: [f64; 3],
}

/// A thrown snowball or ender pearl whose landing spot matters.
#[derive(Clone, Debug)]
pub struct ThrownTask {
    pub player: Uuid,
    pub projectile_id: i32,
    pub pos: [f64; 3],
    pub bed_bug: bool,
}

#[derive(Clone, Debug)]
pub struct SpongeTask {
    pub pos: BlockPos,
    pub radius: i32,
    pub next_tick: u64,
}

#[derive(Clone, Debug)]
pub struct TempMob {
    pub id: i32,
    pub despawn_tick: u64,
}

#[derive(Clone, Debug)]
pub struct BedWarsMatchRecord {
    pub match_id: Uuid,
    pub arena_id: String,
    pub rating_mode: &'static str,
    pub duration_secs: u64,
    pub winner_team: Option<String>,
    pub team_places: Vec<(String, usize, Vec<Uuid>)>,
}

pub struct BedWarsGame {
    /// Identifier for the current match; keys idempotent reward ledger entries and the match record.
    pub match_id: Uuid,
    pub arena: ArenaDef,
    pub config: BedWarsConfig,
    pub shop: ShopConfig,
    pub upgrades: UpgradesConfig,
    pub xp_rewards: XpRewards,
    pub money_rewards: MoneyRewards,
    pub state: BwMatchState,
    pub timer_secs: u64,
    pub elapsed_secs: u64,
    pub tick_accum: u64,
    pub everyone: HashSet<Uuid>,
    pub join_order: Vec<Uuid>,
    pub teams: Vec<TeamState>,
    pub team_of: HashMap<Uuid, usize>,
    pub players: HashMap<Uuid, BwPlayerState>,
    pub team_choices: HashMap<Uuid, usize>,
    pub rejoined_wait: HashMap<Uuid, (usize, u64)>,
    pub placed_blocks: HashSet<BlockPos>,
    pub gen_rt: GeneratorRuntime,
    pub towers: Vec<TowerTask>,
    pub egg_bridges: Vec<EggBridgeTask>,
    pub thrown: Vec<ThrownTask>,
    pub sponges: Vec<SpongeTask>,
    /// Shop and upgrade keepers.
    pub npcs: NpcSet,
    pub npc_menus: HashMap<i32, MenuKind>,
    pub temp_mobs: Vec<TempMob>,
    pub winner_team: Option<usize>,
    pub eliminated_order: Vec<usize>,
    /// How many of `eliminated_order` were announced.
    pub announced_out: usize,
    pub records: Vec<BedWarsMatchRecord>,
    pub forced_start: bool,
    pub pending_heal: HashSet<Uuid>,
}

impl BedWarsGame {
    pub fn new(
        arena: ArenaDef,
        config: BedWarsConfig,
        shop: ShopConfig,
        upgrades: UpgradesConfig,
        xp_rewards: XpRewards,
        money_rewards: MoneyRewards,
    ) -> Self {
        let teams = arena.teams.iter().cloned().map(TeamState::from_def).collect();
        let timer_secs = config.countdown_regular;
        Self {
            match_id: Uuid::new_v4(),
            arena,
            config,
            shop,
            upgrades,
            xp_rewards,
            money_rewards,
            state: BwMatchState::Waiting,
            timer_secs,
            elapsed_secs: 0,
            tick_accum: 0,
            everyone: HashSet::new(),
            join_order: Vec::new(),
            teams,
            team_of: HashMap::new(),
            players: HashMap::new(),
            team_choices: HashMap::new(),
            rejoined_wait: HashMap::new(),
            placed_blocks: HashSet::new(),
            gen_rt: GeneratorRuntime::default(),
            towers: Vec::new(),
            egg_bridges: Vec::new(),
            thrown: Vec::new(),
            sponges: Vec::new(),
            npcs: NpcSet::default(),
            npc_menus: HashMap::new(),
            temp_mobs: Vec::new(),
            winner_team: None,
            eliminated_order: Vec::new(),
            announced_out: 0,
            records: Vec::new(),
            forced_start: false,
            pending_heal: HashSet::new(),
        }
    }

    pub fn rating_mode(&self) -> &'static str {
        self.arena.group.rating_mode(self.arena.max_in_team)
    }

    pub fn is_region_protected(&self, pos: BlockPos) -> bool {
        let within = |loc: &crate::content::LocationDef, r: i32| {
            let b = loc.block_pos();
            (pos.x - b.x).abs() <= r && (pos.y - b.y).abs() <= r + 1 && (pos.z - b.z).abs() <= r
        };
        // Shop keepers also keep the space above them free.
        let keeper = |loc: &crate::content::LocationDef, r: i32| {
            let b = loc.block_pos();
            (pos.x - b.x).abs() <= r && (-1..=r + 4).contains(&(pos.y - b.y)) && (pos.z - b.z).abs() <= r
        };
        let a = &self.arena;
        self.teams.iter().any(|t| {
            within(&t.def.spawn, a.spawn_protection)
                || keeper(&t.def.shop, a.shop_protection)
                || keeper(&t.def.upgrade, a.upgrades_protection)
                || (t.def.iron.iter().chain(&t.def.gold).chain(&t.def.emerald))
                    .any(|g| within(g, a.generator_protection))
        }) || (a.diamond_gens.iter().chain(&a.emerald_gens)).any(|g| within(g, a.generator_protection))
    }

    /// Whether game code or a player may put a block at `pos` now.
    pub fn may_build(&self, pos: BlockPos) -> bool {
        self.state == BwMatchState::Playing
            && pos.y < self.arena.max_build_y
            && !self.is_region_protected(pos)
    }

    /// Takes a team out of the match, with everyone who could still have come back to it.
    pub fn eliminate(&mut self, team: usize) {
        self.rejoined_wait.retain(|_, (ti, _)| *ti != team);
        if !std::mem::replace(&mut self.teams[team].eliminated, true) {
            self.eliminated_order.push(team);
        }
    }

    pub fn stop_countdown(&mut self) {
        self.state = BwMatchState::Waiting;
        self.forced_start = false;
        self.timer_secs = self.config.countdown_regular;
    }

    /// Where the resources of a team's final kills appear (`getKillDropsLocation`).
    pub fn kill_drops(&self, team: usize) -> [f64; 3] {
        let def = &self.teams[team].def;
        def.iron.first().unwrap_or(&def.spawn).pos()
    }

    pub fn bed_owner(&self, pos: BlockPos) -> Option<usize> {
        self.teams.iter().position(|t| {
            let b = t.def.bed;
            (pos.x - b.x).abs() <= 1 && (pos.y - b.y).abs() <= 1 && (pos.z - b.z).abs() <= 1
        })
    }

    pub fn is_bed_block(&self, inst: &meteus_sim::instance::Instance, pos: BlockPos) -> bool {
        let st = inst.block(pos);
        let name = &inst.block_table().block_of(st).name;
        name.ends_with("_bed")
    }

    /// Restores the map and starts over with the same arena.
    pub fn reset_for_next_match(&mut self, inst: &mut meteus_sim::instance::Instance) {
        self.npcs.clear(inst);
        inst.clear_all_entities();
        inst.reset_sections_to_template();
        *self = Self::new(
            self.arena.clone(),
            self.config.clone(),
            self.shop.clone(),
            self.upgrades.clone(),
            self.xp_rewards.clone(),
            self.money_rewards.clone(),
        );
    }
}
