//! SkyWars match logic (`Waiting -> Starting -> Playing -> Ending`):
//! cages, 6 vote categories, chest loot tables, kits, PvP grace timer, and timed events
//! (`DisableRegenEvent`, `ShrinkingBorderEvent`, `BreezeSupplyEvent`).

pub mod content;
pub mod votes;

use content::{SwContent, SwKitDef, SwLootTable, SwMapDef, SwSettings};
use mc_data::blocks::BlockState;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use meteus_sim::profile::SimProfile;
use platform_ui::lang::Messages;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;
use votes::{VoteBox, VoteKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwMatchState {
    Waiting,
    Starting,
    Playing,
    Ending,
}

#[derive(Clone, Debug)]
pub struct SwBorder {
    pub center_x: f64,
    pub center_z: f64,
    pub size: f64,
    pub shrink_delay: i32,
    pub started_s: i32,
}

pub struct SkyWarsGame {
    pub settings: SwSettings,
    pub map: SwMapDef,
    pub loot: HashMap<String, SwLootTable>,
    pub kits: HashMap<String, SwKitDef>,
    pub messages: Arc<Messages>,
    pub state: SwMatchState,
    pub timer: i32,
    pub elapsed_s: i32,
    pub pvp_remaining_s: i32,
    pub damage_off: bool,
    pub regen_off: bool,
    pub snow_biome_applied: bool,
    pub border: Option<SwBorder>,
    pub teams: Vec<Vec<Uuid>>,
    pub cages: HashMap<Uuid, [i32; 3]>,
    pub cage_blocks: HashMap<Uuid, Vec<BlockPos>>,
    pub modified_blocks: HashMap<BlockPos, BlockState>,
    pub everyone: HashSet<Uuid>,
    pub alive: HashSet<Uuid>,
    pub spectators: HashSet<Uuid>,
    pub kills: HashMap<Uuid, i32>,
    pub last_hit: HashMap<Uuid, (Uuid, u64)>,
    pub votes: VoteBox,
    pub vote_result: HashMap<VoteKind, String>,
    pub scheduled_events: HashMap<String, i32>,
    pub fired_events: HashSet<String>,
    pub winning_team: Option<usize>,
    pending_heal: HashSet<Uuid>,
    tick_accum: u64,
    rng_state: u64,
}

impl SkyWarsGame {
    pub fn new(content: SwContent, map_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let map = content
            .maps
            .get(map_id)
            .cloned()
            .ok_or_else(|| format!("unknown skywars map `{map_id}`"))?;
        let teams = vec![Vec::new(); map.teams.len()];
        let mut scheduled_events = HashMap::new();
        for (name, ev) in &map.events {
            let mid = (ev.min_start + ev.max_start) / 2;
            scheduled_events.insert(name.clone(), mid);
        }
        scheduled_events
            .entry("BreezeSupplyEvent".to_owned())
            .or_insert(270);
        Ok(Self {
            timer: content.settings.wait_timer,
            settings: content.settings,
            map,
            loot: content.loot.into_iter().collect(),
            kits: content.kits.into_iter().collect(),
            messages,
            state: SwMatchState::Waiting,
            elapsed_s: 0,
            pvp_remaining_s: 0,
            damage_off: true,
            regen_off: false,
            snow_biome_applied: false,
            border: None,
            teams,
            cages: HashMap::new(),
            cage_blocks: HashMap::new(),
            modified_blocks: HashMap::new(),
            everyone: HashSet::new(),
            alive: HashSet::new(),
            spectators: HashSet::new(),
            kills: HashMap::new(),
            last_hit: HashMap::new(),
            votes: VoteBox::default(),
            vote_result: HashMap::new(),
            scheduled_events,
            fired_events: HashSet::new(),
            winning_team: None,
            pending_heal: HashSet::new(),
            tick_accum: 0,
            rng_state: 0x5EED_CAFE_1234_5678,
        })
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("skywars", key, args)
    }

    fn next_rand(&mut self) -> u64 {
        self.rng_state ^= self.rng_state << 13;
        self.rng_state ^= self.rng_state >> 7;
        self.rng_state ^= self.rng_state << 17;
        self.rng_state
    }

    pub fn team_of(&self, player: Uuid) -> Option<usize> {
        self.teams.iter().position(|t| t.contains(&player))
    }

    pub fn alive_teams(&self) -> Vec<usize> {
        (0..self.teams.len())
            .filter(|&i| self.teams[i].iter().any(|u| self.alive.contains(u)))
            .collect()
    }

    pub fn start_now(&mut self, inst: &mut Instance) {
        start_match(inst, self);
    }

    pub fn trigger_event_now(&mut self, inst: &mut Instance, event_name: &str) {
        self.fired_events.insert(event_name.to_owned());
        fire_event(inst, self, event_name);
    }

    pub fn reset_for_next_match(&mut self, inst: &mut Instance) {
        remove_all_cages(inst, self);
        for (pos, state) in self.modified_blocks.drain() {
            inst.place(pos, state);
        }
        inst.clear_all_entities();
        inst.set_natural_regeneration(true);
        self.state = SwMatchState::Waiting;
        self.timer = self.settings.wait_timer;
        self.elapsed_s = 0;
        self.pvp_remaining_s = 0;
        self.damage_off = true;
        self.regen_off = false;
        self.snow_biome_applied = false;
        if self.border.take().is_some() {
            inst.set_world_border(0.0, 0.0, 59_999_968.0);
        }
        for t in &mut self.teams {
            t.clear();
        }
        self.cages.clear();
        self.everyone.clear();
        self.alive.clear();
        self.spectators.clear();
        self.kills.clear();
        self.last_hit.clear();
        self.votes = VoteBox::default();
        self.vote_result.clear();
        self.fired_events.clear();
        self.winning_team = None;
        self.pending_heal.clear();
        self.tick_accum = 0;
    }
}

pub fn setup() -> Setup {
    let mut profile = SimProfile::arena();
    profile.scheduled_ticks = true;
    Setup {
        profile,
        install,
        init: init_default,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

fn find_content_dir() -> PathBuf {
    if let Ok(p) = std::env::var("METEUS_CONTENT") {
        let pb = PathBuf::from(p);
        if pb.join("skywars/skywars.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("skywars/skywars.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

pub fn init_default(inst: &mut Instance) {
    inst.insert_resource(cosmetics::Policy {
        taunts: |inst, p| {
            inst.resource::<SkyWarsGame>()
                .is_some_and(|g| g.state == SwMatchState::Playing && g.alive.contains(&p))
        },
        ..Default::default()
    });
    let dir = find_content_dir();
    match load_map(&dir, "mushroom") {
        Ok(g) => inst.insert_resource(g),
        Err(e) => tracing::error!("skywars init failed: {e}"),
    }
}

pub fn load_map(content_dir: &Path, map_id: &str) -> Result<SkyWarsGame, String> {
    let c = SwContent::load_dir(&content_dir.join("skywars"))?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    SkyWarsGame::new(c, map_id, msgs)
}

pub fn install(reg: &mut Registry) {
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_move);
    reg.hooks.damage.on(on_damage);
    reg.hooks.death.on(on_death);
    reg.hooks.tick.on(on_tick);

    reg.hooks.block_break.on(|inst, ev| {
        let old = inst.block(ev.pos);
        let allow = inst.resource_mut::<SkyWarsGame>().is_some_and(|g| {
            let ok = g.state == SwMatchState::Playing
                && g.alive.contains(&ev.player)
                && !g.spectators.contains(&ev.player);
            if ok {
                g.modified_blocks.entry(ev.pos).or_insert(old);
            }
            ok
        });
        if !allow {
            ev.cancelled = true;
        }
    });
    reg.hooks.block_place.on(|inst, ev| {
        let old = inst.block(ev.pos);
        let allow = inst.resource_mut::<SkyWarsGame>().is_some_and(|g| {
            let ok = g.state == SwMatchState::Playing
                && g.alive.contains(&ev.player)
                && !g.spectators.contains(&ev.player);
            if ok {
                g.modified_blocks.entry(ev.pos).or_insert(old);
            }
            ok
        });
        if !allow {
            ev.cancelled = true;
        }
    });
    reg.hooks.interact.on(|inst, ev| {
        if inst
            .resource::<SkyWarsGame>()
            .is_some_and(|g| g.state == SwMatchState::Ending || g.spectators.contains(&ev.player))
        {
            ev.cancelled = true;
        }
    });

    let t = &mut reg.commands;
    for cmd in ["sw", "skywars"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| inst.transfer(u, "lobby-1")));
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    enum JoinMode {
        Play([i32; 3]),
        Spectate([f64; 3]),
    }
    let Some(mode) = inst.resource_mut::<SkyWarsGame>().map(|g| {
        if matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting)
            && let Some(team_idx) = (0..g.teams.len()).find(|&i| g.teams[i].len() < g.map.team_size)
        {
            g.teams[team_idx].push(player);
            g.everyone.insert(player);
            g.alive.insert(player);
            let spawns = &g.map.teams[team_idx];
            let pt = spawns
                .iter()
                .find(|cand| !g.cages.values().any(|used| used == *cand))
                .copied()
                .unwrap_or(spawns[0]);
            g.cages.insert(player, pt);
            JoinMode::Play(pt)
        } else {
            g.spectators.insert(player);
            JoinMode::Spectate([
                g.map.spectate[0] as f64 + 0.5,
                g.map.spectate[1] as f64,
                g.map.spectate[2] as f64 + 0.5,
            ])
        }
    }) else {
        return;
    };

    match mode {
        JoinMode::Play(spawn_block) => {
            build_cage(inst, player, spawn_block);
            inst.set_game_mode_of(player, 2);
            inst.teleport(
                player,
                [
                    spawn_block[0] as f64 + 0.5,
                    spawn_block[1] as f64,
                    spawn_block[2] as f64 + 0.5,
                ],
                None,
            );
        }
        JoinMode::Spectate(spec_pos) => {
            inst.set_game_mode_of(player, 3);
            inst.teleport(player, spec_pos, None);
        }
    }
}

fn build_cage(inst: &mut Instance, player: Uuid, base: [i32; 3]) {
    let equipped = cosmetics::cage_block(inst, player);
    let glass = equipped
        .and_then(|name| inst.block_table().state(&name, &[]))
        .or_else(|| inst.block_table().state("minecraft:glass", &[]))
        .unwrap_or(BlockState::AIR);
    let mut blocks = Vec::new();
    for dy in [-1, 3] {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let p = BlockPos::new(base[0] + dx, base[1] + dy, base[2] + dz);
                inst.place(p, glass);
                blocks.push(p);
            }
        }
    }
    for dy in 0..=2 {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let p = BlockPos::new(base[0] + dx, base[1] + dy, base[2] + dz);
            inst.place(p, glass);
            blocks.push(p);
        }
    }
    if let Some(g) = inst.resource_mut::<SkyWarsGame>() {
        g.cage_blocks.insert(player, blocks);
    }
}

fn remove_all_cages(inst: &mut Instance, g: &mut SkyWarsGame) {
    let blocks: Vec<BlockPos> = g.cage_blocks.drain().flat_map(|(_, v)| v.into_iter()).collect();
    for pos in blocks {
        inst.place(pos, BlockState::AIR);
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let mut clear_cage = Vec::new();
    let check_win = inst.resource_mut::<SkyWarsGame>().and_then(|g| {
        g.everyone.remove(&player);
        g.alive.remove(&player);
        g.spectators.remove(&player);
        g.last_hit.remove(&player);
        g.cages.remove(&player);
        g.votes.remove_player(player);
        if matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting)
            && let Some(blocks) = g.cage_blocks.remove(&player)
        {
            clear_cage = blocks;
        }
        for t in &mut g.teams {
            t.retain(|&u| u != player);
        }
        (g.state == SwMatchState::Playing && g.alive_teams().len() <= 1)
            .then(|| g.alive_teams().first().copied())
    });
    for pos in clear_cage {
        inst.place(pos, BlockState::AIR);
    }
    if let Some(winner) = check_win {
        end_match(inst, winner);
    }
}

fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let should_kill = inst.resource::<SkyWarsGame>().is_some_and(|g| {
        g.state == SwMatchState::Playing
            && g.alive.contains(&player)
            && ev.to[1] < g.settings.quick_death_y as f64
    });
    if should_kill {
        eliminate(inst, player);
    }
}

fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    let now = inst.ticks();
    let Some((cancel, regen_off)) = inst.resource::<SkyWarsGame>().map(|g| {
        if g.state != SwMatchState::Playing || g.damage_off {
            return (true, g.regen_off);
        }
        if g.spectators.contains(&ev.victim) || !g.alive.contains(&ev.victim) {
            return (true, g.regen_off);
        }
        if let Some(att) = ev.attacker {
            if g.spectators.contains(&att) {
                return (true, g.regen_off);
            }
            if !g.map.friendly_fire
                && let (Some(at), Some(vt)) = (g.team_of(att), g.team_of(ev.victim))
                && at == vt
            {
                return (true, g.regen_off);
            }
        }
        (false, g.regen_off)
    }) else {
        return;
    };
    let _ = regen_off;
    if cancel {
        ev.cancelled = true;
        return;
    }
    if let Some(att) = ev.attacker
        && att != ev.victim
        && let Some(g) = inst.resource_mut::<SkyWarsGame>()
    {
        g.last_hit.insert(ev.victim, (att, now));
    }
}

fn on_death(inst: &mut Instance, ev: &mut hk::PlayerDeath) {
    ev.cancelled = true;
    let player = ev.player;
    let state = inst.resource::<SkyWarsGame>().map(|g| g.state);
    match state {
        Some(SwMatchState::Playing) => eliminate(inst, player),
        Some(SwMatchState::Waiting | SwMatchState::Starting) => {
            // DECISIONS 76: a death in the waiting cage is not an elimination; the player
            // keeps their items and returns to the same cage with full health.
            let cage = inst.resource::<SkyWarsGame>().and_then(|g| {
                g.alive
                    .contains(&player)
                    .then(|| g.cages.get(&player).copied())
                    .flatten()
            });
            if let Some(c) = cage {
                inst.set_game_mode_of(player, 2);
                inst.teleport(player, [c[0] as f64 + 0.5, c[1] as f64, c[2] as f64 + 0.5], None);
            }
            if let Some(g) = inst.resource_mut::<SkyWarsGame>()
                && g.alive.contains(&player)
            {
                g.pending_heal.insert(player);
            }
        }
        _ => {}
    }
}

fn on_tick(inst: &mut Instance, _ev: &mut hk::Tick) {
    let heals: Vec<Uuid> = inst
        .resource_mut::<SkyWarsGame>()
        .map(|g| g.pending_heal.drain().collect())
        .unwrap_or_default();
    for u in heals {
        inst.set_health(u, 20.0);
    }
    let second_elapsed = {
        let Some(g) = inst.resource_mut::<SkyWarsGame>() else {
            return;
        };
        g.tick_accum += 1;
        if g.tick_accum >= 20 {
            g.tick_accum = 0;
            true
        } else {
            false
        }
    };
    if !second_elapsed {
        return;
    }

    let state = inst.resource::<SkyWarsGame>().map(|g| g.state);
    match state {
        Some(SwMatchState::Waiting) => {
            let start = inst.resource_mut::<SkyWarsGame>().is_some_and(|g| {
                if g.everyone.len() >= g.map.min_players {
                    g.state = SwMatchState::Starting;
                    g.timer = g.settings.wait_timer;
                    true
                } else {
                    false
                }
            });
            let _ = start;
        }
        Some(SwMatchState::Starting) => {
            let ready = {
                let g = inst.resource_mut::<SkyWarsGame>().unwrap();
                if g.everyone.len() < g.map.min_players {
                    g.state = SwMatchState::Waiting;
                    false
                } else {
                    g.timer -= 1;
                    g.timer <= 0
                }
            };
            if ready {
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    start_match(inst, g);
                });
            }
        }
        Some(SwMatchState::Playing) => {
            let (events_due, border_spec) = {
                let g = inst.resource_mut::<SkyWarsGame>().unwrap();
                g.elapsed_s += 1;
                if g.damage_off {
                    g.pvp_remaining_s -= 1;
                    if g.pvp_remaining_s <= 0 {
                        g.damage_off = false;
                    }
                }
                let mut border_spec = None;
                if let Some(b) = &mut g.border {
                    let mut shrunk = false;
                    if g.alive.len() > 1 && b.size > 2.0 {
                        let delay = b.shrink_delay.max(1);
                        if (g.elapsed_s - b.started_s) % delay == 0 {
                            b.size = (b.size - 1.0).max(2.0);
                            shrunk = true;
                        }
                    }
                    border_spec = Some((
                        b.center_x,
                        b.center_z,
                        b.size,
                        b.size * 0.5,
                        g.alive.clone(),
                        shrunk,
                    ));
                }
                let due: Vec<String> = g
                    .scheduled_events
                    .iter()
                    .filter(|(name, at)| !g.fired_events.contains(*name) && g.elapsed_s >= **at)
                    .map(|(n, _)| n.clone())
                    .collect();
                (due, border_spec)
            };
            if let Some((cx, cz, size, half, alive, shrunk)) = border_spec {
                if shrunk {
                    inst.set_world_border(cx, cz, size);
                }
                for u in alive {
                    if let Some(pos) = inst.position(u)
                        && ((pos[0] - cx).abs() > half || (pos[2] - cz).abs() > half)
                    {
                        inst.damage_player(u, None, "minecraft:out_of_world", 1.0);
                    }
                }
            }
            for name in events_due {
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    g.fired_events.insert(name.clone());
                    fire_event(inst, g, &name);
                });
            }
        }
        Some(SwMatchState::Ending) => {
            let finish_now = inst.resource_mut::<SkyWarsGame>().is_some_and(|g| {
                g.timer -= 1;
                g.timer <= 0
            });
            if finish_now {
                for u in inst.players() {
                    inst.transfer(u, "lobby-1");
                }
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    g.reset_for_next_match(inst);
                });
            }
        }
        _ => {}
    }
}

fn start_match(inst: &mut Instance, g: &mut SkyWarsGame) {
    g.state = SwMatchState::Playing;
    g.elapsed_s = 0;
    g.pvp_remaining_s = g.settings.pvp_timer;
    g.damage_off = g.settings.pvp_timer > 0;

    let mut kit_ids: Vec<String> = g.kits.keys().cloned().collect();
    kit_ids.sort();
    let seed = g.next_rand();
    let res = g.votes.resolve(&kit_ids, &g.map.defaults, seed);
    g.vote_result = res.clone();

    let day_time = match res.get(&VoteKind::Time).map(String::as_str) {
        Some("dawn") => 0,
        Some("dusk") => 12_000,
        Some("midnight") => 18_000,
        _ => 6_000,
    };
    inst.set_day_time(day_time);

    let weather = res.get(&VoteKind::Weather).map(String::as_str).unwrap_or("sun");
    inst.set_weather(weather != "sun", weather == "storm");
    g.snow_biome_applied = weather == "snow";

    let chest_tier = res.get(&VoteKind::Chest).map(String::as_str).unwrap_or("normal");
    fill_all_chests(inst, g, chest_tier);
    remove_all_cages(inst, g);

    let hp_val: f32 = res
        .get(&VoteKind::Health)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(10) as f32
        * 2.0;
    let kit_id = res.get(&VoteKind::Kit).cloned();
    let kit_def = kit_id.as_ref().and_then(|id| g.kits.get(id)).cloned();
    let modifier = res.get(&VoteKind::Modifier).map(String::as_str).unwrap_or("none");

    let players: Vec<Uuid> = g.alive.iter().copied().collect();
    for u in players {
        inst.set_game_mode_of(u, 0);
        inst.set_max_health(u, hp_val);
        inst.set_health(u, hp_val);
        inst.set_food(u, 20, 20.0);
        inst.clear_player_effects(u);
        if let Some(inv) = inst.inventory_mut(u) {
            inv.items.fill(ItemStack::EMPTY);
        }
        if let Some(kit) = &kit_def {
            give_kit(inst, u, kit);
        }
        apply_modifier(inst, g, u, modifier);
    }
}

fn fill_all_chests(inst: &mut Instance, g: &mut SkyWarsGame, tier: &str) {
    let basic_table = g.loot.get(tier).cloned();
    let center_key = format!("{tier}_center");
    let center_table = g.loot.get(&center_key).or(basic_table.as_ref()).cloned();
    if let Some(table) = basic_table {
        let positions = g.map.chests.clone();
        for pos in positions {
            let items = roll_chest_items(inst, g, &table, g.settings.max_chest_items);
            inst.set_container_items(BlockPos::new(pos[0], pos[1], pos[2]), items);
        }
    }
    if let Some(table) = center_table {
        let positions = g.map.center_chests.clone();
        for pos in positions {
            let items = roll_chest_items(inst, g, &table, g.settings.max_chest_items);
            inst.set_container_items(BlockPos::new(pos[0], pos[1], pos[2]), items);
        }
    }
}

fn roll_chest_items(inst: &Instance, g: &mut SkyWarsGame, table: &SwLootTable, cap: usize) -> Vec<ItemStack> {
    let mut items = vec![ItemStack::EMPTY; 27];
    let mut count = 0usize;
    for roll in &table.rolls {
        if count >= cap || roll.items.is_empty() {
            continue;
        }
        let r = (g.next_rand() % 100) as i32;
        if r < roll.chance {
            let pick = (g.next_rand() as usize) % roll.items.len();
            let stack = roll.items[pick].build_stack(inst.item_table());
            if !stack.is_empty() {
                let slot = (g.next_rand() as usize) % 27;
                if items[slot].is_empty() {
                    items[slot] = stack;
                    count += 1;
                }
            }
        }
    }
    items
}

fn give_kit(inst: &mut Instance, player: Uuid, kit: &SwKitDef) {
    for (idx, piece) in kit.armor.iter().enumerate() {
        if idx >= 4 {
            break;
        }
        if let Some(def) = piece {
            let stack = def.build_stack(inst.item_table());
            if !stack.is_empty()
                && let Some(inv) = inst.inventory_mut(player)
            {
                inv.items[36 + idx] = stack;
            }
        }
    }
    for (idx, item) in kit.items.iter().enumerate() {
        if let Some(def) = item {
            let stack = def.build_stack(inst.item_table());
            if !stack.is_empty() && idx < 36 {
                if let Some(inv) = inst.inventory_mut(player)
                    && inv.items[idx].is_empty()
                {
                    inv.items[idx] = stack;
                } else {
                    inst.give(player, stack);
                }
            }
        }
    }
}

fn apply_modifier(inst: &mut Instance, g: &SkyWarsGame, player: Uuid, modifier: &str) {
    match modifier {
        "speed" => {
            let amp = g.settings.modifiers.get("speed").copied().unwrap_or(2) - 1;
            inst.add_effect(player, "minecraft:speed", amp.max(0), i32::MAX);
        }
        "jump" => {
            let amp = g.settings.modifiers.get("jump").copied().unwrap_or(2) - 1;
            inst.add_effect(player, "minecraft:jump_boost", amp.max(0), i32::MAX);
        }
        "strength" => {
            let amp = g.settings.modifiers.get("strength").copied().unwrap_or(1) - 1;
            inst.add_effect(player, "minecraft:strength", amp.max(0), i32::MAX);
        }
        "glow" => {
            inst.add_effect(player, "minecraft:glowing", 0, i32::MAX);
        }
        "wind" => {
            if let Some(id) = inst.item_table().get("minecraft:wind_charge") {
                inst.give(player, ItemStack::new(id, 16));
            }
        }
        _ => {}
    }
}

fn fire_event(inst: &mut Instance, g: &mut SkyWarsGame, name: &str) {
    match name {
        "DisableRegenEvent" => {
            g.regen_off = true;
            inst.set_natural_regeneration(false);
        }
        "ShrinkingBorderEvent" => {
            let ev = g.map.events.get(name);
            let start = ev.and_then(|e| e.starting_border_size).unwrap_or(300.0);
            let delay = ev.and_then(|e| e.shrink_repeat_delay).unwrap_or(1);
            let cx = g.map.spectate[0] as f64 + 0.5;
            let cz = g.map.spectate[2] as f64 + 0.5;
            g.border = Some(SwBorder {
                center_x: cx,
                center_z: cz,
                size: start,
                shrink_delay: delay,
                started_s: g.elapsed_s,
            });
            inst.set_world_border(cx, cz, start);
        }
        "BreezeSupplyEvent" => {
            let wc = inst.item_table().get("minecraft:wind_charge");
            let alive: Vec<Uuid> = g.alive.iter().copied().collect();
            for u in alive {
                if let Some(id) = wc {
                    inst.give(u, ItemStack::new(id, 4));
                }
                inst.add_effect(u, "minecraft:slow_falling", 0, 15 * 20);
            }
        }
        _ => {}
    }
}

fn eliminate(inst: &mut Instance, player: Uuid) {
    let now = inst.ticks();
    let Some((spec_pos, killer, winner_team)) = inst.resource_mut::<SkyWarsGame>().and_then(|g| {
        if !g.alive.remove(&player) {
            return None;
        }
        g.spectators.insert(player);
        let killer = g
            .last_hit
            .remove(&player)
            .filter(|&(k, tick)| k != player && now.saturating_sub(tick) <= 200)
            .map(|(k, _)| k);
        if let Some(k) = killer {
            *g.kills.entry(k).or_insert(0) += 1;
        }
        let teams = g.alive_teams();
        let winner = (teams.len() <= 1).then(|| teams.first().copied()).flatten();
        Some((
            [
                g.map.spectate[0] as f64 + 0.5,
                g.map.spectate[1] as f64,
                g.map.spectate[2] as f64 + 0.5,
            ],
            killer,
            winner,
        ))
    }) else {
        return;
    };
    cosmetics::on_kill(inst, killer, player, cosmetics::KillLine::Everyone);
    // DECISIONS 76: original SkyWars drops the victim's items where they died.
    if let Some(pos) = inst.position(player) {
        let stacks: Vec<ItemStack> = inst
            .inventory(player)
            .map(|inv| inv.items.iter().filter(|s| !s.is_empty()).cloned().collect())
            .unwrap_or_default();
        for st in stacks {
            inst.spawn_item(pos, [0.0; 3], st, 40);
        }
    }
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
    inst.clear_player_effects(player);
    inst.set_game_mode_of(player, 3);
    inst.teleport(player, spec_pos, None);
    if inst
        .resource::<SkyWarsGame>()
        .is_some_and(|g| g.alive_teams().len() <= 1)
    {
        end_match(inst, winner_team);
    }
}

fn end_match(inst: &mut Instance, winner: Option<usize>) {
    if let Some(g) = inst.resource_mut::<SkyWarsGame>() {
        if g.state == SwMatchState::Ending {
            return;
        }
        g.state = SwMatchState::Ending;
        g.damage_off = true;
        g.winning_team = winner;
        g.timer = g.settings.time_after_match.max(1);
        let winners = winner.map(|w| g.teams[w].clone()).unwrap_or_default();
        cosmetics::on_win(inst, &winners);
    }
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<SkyWarsGame>().map_or_else(
        || Component::text("SkyWars"),
        |g| {
            Component::text(format!(
                "[스카이워즈] {} ({:?}, 생존 {}/{})",
                g.map.display_name,
                g.state,
                g.alive.len(),
                g.everyone.len()
            ))
        },
    );
    inst.send_message(player, &text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use meteus_net::SessionTx;
    use meteus_runtime::Runnable;
    use meteus_sim::globals::Globals;
    use meteus_sim::maps::MapStore;
    use meteus_sim::{CarryCore, PlayerCarry, SimContext};
    use std::sync::OnceLock;

    fn sim_ctx() -> &'static SimContext {
        static CTX: OnceLock<SimContext> = OnceLock::new();
        CTX.get_or_init(|| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            let sched = meteus_runtime::Scheduler::start(1, |_| {});
            sched.shutdown();
            SimContext {
                sched,
                globals: Arc::new(Globals::load(&root.join("data")).unwrap()),
                maps: Arc::new(MapStore::load(&root.join("data"), &root.join("content")).unwrap()),
                hub: crossbeam_channel::unbounded().0,
            }
        })
    }

    fn attach(inst: &mut Instance, uuid: Uuid, name: &str) {
        let (tx, _rx) = SessionTx::channel(mc_proto::ProtocolVersion::LATEST);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: Vec::new(),
            },
            version: mc_proto::ProtocolVersion::LATEST,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: sim_ctx().globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        inst.push_input(meteus_sim::InMsg::Attach(Box::new(carry)));
        inst.drain();
        inst.tick();
    }

    fn unit_template() -> Arc<mc_world::chunk::Template> {
        Arc::new(mc_world::chunk::Template {
            name: "unit-sw".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-6..=6)
                    .flat_map(|x| {
                        (-6..=6).map(move |z| {
                            let pos = mc_types::ChunkPos::new(x, z);
                            (
                                pos,
                                Arc::new(
                                    sim_ctx()
                                        .maps
                                        .void_chunk(pos, mc_world::chunk::Dimension::OVERWORLD),
                                ),
                            )
                        })
                    })
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        })
    }

    fn test_instance(game: SkyWarsGame) -> Instance {
        let tpl = unit_template();
        let s = Setup {
            profile: SimProfile::arena(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(sim_ctx(), "skywars-unit", tpl, ([0.0, 95.0, 0.0], 0.0), &s);
        inst.insert_resource(game);
        inst
    }

    #[test]
    fn equipped_glass_builds_the_cage_once_its_level_is_reached() {
        use meteus_hub::HubService;
        use platform_db::profiles::PlayerProfile;
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let game = load_map(&content, "mushroom").unwrap();
        let hub = Arc::new(parking_lot::Mutex::new(HubService::new(game.messages.clone())));
        let (p1, p2) = (Uuid::from_u128(20), Uuid::from_u128(21));
        let mut profile = PlayerProfile::new(p1, "Glass");
        profile.game_xp.insert("skywars".into(), 1);
        for (kind, id) in [
            ("glass_color", "sw_glass_color_white"),
            ("kill_message", "kill_message_epic"),
        ] {
            profile.equipped_cosmetics.insert(kind.into(), id.into());
        }
        hub.lock().cache_profile(profile);

        let mut services = meteus_sim::Services::default();
        services.insert(hub.clone());
        services.install(meteus_hub::runtime::install);
        let s = Setup {
            profile: SimProfile::arena(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new_with_services(
            sim_ctx(),
            "skywars",
            unit_template(),
            ([0.0, 95.0, 0.0], 0.0),
            &s,
            Arc::new(services),
        );
        inst.insert_resource(game);
        let floor = |inst: &Instance, p: Uuid| {
            let c = inst.resource::<SkyWarsGame>().unwrap().cages[&p];
            let block = inst.block(BlockPos::new(c[0], c[1] - 1, c[2]));
            inst.block_table().block_of(block).name.clone()
        };

        // Level 0: the level-1 glass is still locked.
        attach(&mut inst, p2, "Plain");
        attach(&mut inst, p1, "Glass");
        assert_eq!(floor(&inst, p1), "minecraft:glass");
        let cage = inst.resource::<SkyWarsGame>().unwrap().cages[&p1];
        let mut leveled = hub.lock().profile(p1).unwrap().clone();
        leveled.game_xp.insert("skywars".into(), 7);
        hub.lock().cache_profile(leveled);
        build_cage(&mut inst, p1, cage);
        assert_eq!(floor(&inst, p1), "minecraft:white_stained_glass");
    }

    #[test]
    fn skywars_center_chests_use_center_loot_table() {
        use crate::content::{SwItemDef, SwLootRoll};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_map(&root.join("content"), "mushroom").unwrap();
        let normal_pos = [4, 90, 4];
        let center_pos = [12, 90, 12];
        game.map.chests = vec![normal_pos];
        game.map.center_chests = vec![center_pos];
        let item = |ty: &str| SwLootRoll {
            chance: 100,
            items: vec![SwItemDef {
                item_type: ty.into(),
                amount: None,
                enchants: None,
                potion: None,
                uses: None,
            }],
        };
        game.loot.clear();
        game.loot.insert(
            "op".into(),
            SwLootTable {
                rolls: vec![item("diamond")],
            },
        );
        game.loot.insert(
            "op_center".into(),
            SwLootTable {
                rolls: vec![item("emerald")],
            },
        );
        let mut inst = test_instance(game);
        let chest = inst.block_table().state("minecraft:chest", &[]).unwrap();
        for p in [normal_pos, center_pos] {
            inst.place(BlockPos::new(p[0], p[1], p[2]), chest);
        }
        inst.resource_scope(|inst, g: &mut SkyWarsGame| fill_all_chests(inst, g, "op"));
        // Break the chests so their contents spill as item entities.
        for p in [normal_pos, center_pos] {
            inst.place(BlockPos::new(p[0], p[1], p[2]), BlockState::AIR);
        }
        let at = |p: [i32; 3]| [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
        assert_eq!(
            inst.count_nearby_items(at(normal_pos), 3.0, "minecraft:diamond"),
            1
        );
        assert_eq!(
            inst.count_nearby_items(at(normal_pos), 3.0, "minecraft:emerald"),
            0
        );
        assert_eq!(
            inst.count_nearby_items(at(center_pos), 3.0, "minecraft:emerald"),
            1
        );
        assert_eq!(
            inst.count_nearby_items(at(center_pos), 3.0, "minecraft:diamond"),
            0
        );
    }

    #[test]
    fn skywars_cage_death_drops_border_and_heal() {
        use crate::content::SwEventDef;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_map(&root.join("content"), "mushroom").unwrap();
        game.map.events.clear();
        game.map.events.insert(
            "ShrinkingBorderEvent".into(),
            SwEventDef {
                min_start: 0,
                max_start: 0,
                length: 0,
                chance: 100,
                repeatable: false,
                starting_border_size: Some(300.0),
                shrink_repeat_delay: Some(3),
                title: None,
            },
        );
        let mut inst = test_instance(game);
        let p1 = Uuid::from_u128(10);
        let p2 = Uuid::from_u128(11);
        attach(&mut inst, p1, "Sky1");
        attach(&mut inst, p2, "Sky2");

        // Waiting cage death: not eliminated, items kept, returns to cage, full health.
        let cage = inst.resource::<SkyWarsGame>().unwrap().cages[&p1];
        let diamond_id = inst.item_table().get("minecraft:diamond").unwrap();
        inst.give(p1, ItemStack::new(diamond_id, 3));
        inst.set_health(p1, 0.0);
        {
            let g = inst.resource::<SkyWarsGame>().unwrap();
            assert!(g.alive.contains(&p1));
            assert!(!g.spectators.contains(&p1));
            assert!(matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting));
        }
        inst.tick();
        assert_eq!(inst.health(p1), Some(20.0));
        assert!(
            inst.inventory(p1)
                .is_some_and(|inv| inv.items.iter().any(|s| s.item == diamond_id && s.count >= 3))
        );
        let cage_pos = inst.position(p1).unwrap();
        assert!((cage_pos[0] - (cage[0] as f64 + 0.5)).abs() < 0.01);
        assert!((cage_pos[2] - (cage[2] as f64 + 0.5)).abs() < 0.01);

        inst.resource_scope(|inst, g: &mut SkyWarsGame| g.start_now(inst));
        inst.teleport(p1, [5.0, 80.0, 5.0], None);
        if let Some(inv) = inst.inventory_mut(p1) {
            inv.items.fill(ItemStack::EMPTY);
            inv.items[0] = ItemStack::new(diamond_id, 3);
        }
        inst.resource_scope(|inst, g: &mut SkyWarsGame| {
            g.trigger_event_now(inst, "ShrinkingBorderEvent");
        });
        assert_eq!(inst.world_border().map(|(_, _, s)| s), Some(300.0));
        // shrink_delay = 3 seconds: no shrink at 1s/2s, first shrink at 3s.
        for _ in 0..40 {
            inst.tick();
        }
        assert_eq!(inst.world_border().map(|(_, _, s)| s), Some(300.0));
        for _ in 0..20 {
            inst.tick();
        }
        assert_eq!(inst.world_border().map(|(_, _, s)| s), Some(299.0));

        // Playing death drops the victim's items at the death spot and spectates.
        let death_pos = inst.position(p1).unwrap();
        inst.set_health(p1, 0.0);
        {
            let g = inst.resource::<SkyWarsGame>().unwrap();
            assert!(!g.alive.contains(&p1));
            assert!(g.spectators.contains(&p1));
        }
        assert_eq!(inst.game_mode(p1), Some(3));
        assert_eq!(inst.count_nearby_items(death_pos, 3.0, "minecraft:diamond"), 3);

        // Match reset clears the border back to the vanilla default.
        inst.resource_scope(|inst, g: &mut SkyWarsGame| g.reset_for_next_match(inst));
        assert_eq!(inst.world_border().map(|(_, _, s)| s), Some(59_999_968.0));
    }

    #[test]
    fn loads_real_skywars_content() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/skywars");
        let c = SwContent::load_dir(&dir).expect("load skywars content");
        assert_eq!(c.maps.len(), 8);
        assert_eq!(c.loot.len(), 6);
        assert_eq!(c.kits.len(), 9);
    }

    #[test]
    fn skywars_votes_cages_events_and_elimination() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let game = load_map(&root.join("content"), "mushroom").unwrap();
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-sw".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-5..=5)
                    .flat_map(|x| {
                        (-5..=5).map(move |z| {
                            let pos = mc_types::ChunkPos::new(x, z);
                            (
                                pos,
                                Arc::new(
                                    sim_ctx()
                                        .maps
                                        .void_chunk(pos, mc_world::chunk::Dimension::OVERWORLD),
                                ),
                            )
                        })
                    })
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        });
        let s = Setup {
            profile: SimProfile::arena(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(sim_ctx(), "skywars-1", tpl, ([0.0, 95.0, 0.0], 0.0), &s);
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(10);
        let p2 = Uuid::from_u128(11);
        attach(&mut inst, p1, "Sky1");
        attach(&mut inst, p2, "Sky2");

        // Cages placed under each player's spawn!
        let cage_pos = inst.resource::<SkyWarsGame>().unwrap().cages[&p1];
        let floor = BlockPos::new(cage_pos[0], cage_pos[1] - 1, cage_pos[2]);
        assert!(!inst.block_table().info(inst.block(floor)).is_air);

        // Cast votes for OP chests, 15 hearts, midnight, and wind modifier.
        {
            let g = inst.resource_mut::<SkyWarsGame>().unwrap();
            g.votes.cast(p1, VoteKind::Chest, "op");
            g.votes.cast(p1, VoteKind::Health, "15");
            g.votes.cast(p1, VoteKind::Time, "midnight");
            g.votes.cast(p1, VoteKind::Modifier, "wind");
        }

        inst.resource_scope(|inst, g: &mut SkyWarsGame| {
            g.start_now(inst);
            // BreezeSupplyEvent gives 4 wind charges + Slow Falling.
            g.trigger_event_now(inst, "BreezeSupplyEvent");
            g.trigger_event_now(inst, "DisableRegenEvent");
        });

        // Cages cleared on match start!
        assert!(inst.block_table().info(inst.block(floor)).is_air);
        assert_eq!(inst.day_time(), 18_000);
        assert_eq!(inst.health(p1), Some(30.0));
        assert!(inst.has_effect(p1, "minecraft:slow_falling"));
        assert!(inst.resource::<SkyWarsGame>().unwrap().regen_off);

        // Quick-death below quickDeathY eliminates p2 -> team 0 wins!
        let mut fall = hk::PlayerMove {
            player: p2,
            from: [0.0, 5.0, 0.0],
            to: [0.0, -20.0, 0.0],
            cancelled: false,
        };
        inst.fire(&mut fall);
        let g = inst.resource::<SkyWarsGame>().unwrap();
        assert_eq!(g.state, SwMatchState::Ending);
        assert_eq!(g.winning_team, Some(0));
    }
}
