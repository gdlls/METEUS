//! The Bridge match logic (`Waiting -> Starting -> Playing -> Ending`):
//! team balancing, 9 level-unlocked kits, armor dyeing, build region limits, bow cooldown,
//! portal scoring, cage open/close, and periodic placed-block reset.

pub mod content;

use content::{
    BridgeArena, BridgeBox, BridgeContent, BridgeKit, BridgeSettings, team_leather_rgb, team_terracotta_name,
};
use mc_data::blocks::BlockState;
use mc_text::Component;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::profile::SimProfile;
use platform_ui::lang::Messages;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeMatchState {
    Waiting,
    Starting,
    Playing,
    Ending,
}

pub struct BridgeGame {
    pub settings: BridgeSettings,
    pub arena: BridgeArena,
    pub kits: HashMap<String, BridgeKit>,
    pub default_kit_id: String,
    pub messages: Arc<Messages>,
    pub state: BridgeMatchState,
    pub timer: i32,
    pub reset_countdown: i32,
    pub round: i32,
    pub border: BridgeBox,
    pub areas: Vec<BridgeBox>,
    pub portals: Vec<BridgeBox>,
    pub cages: Vec<Option<BridgeBox>>,
    pub cage_floors: Vec<BlockState>,
    pub bases: Vec<Vec<Uuid>>,
    pub points: Vec<i32>,
    pub everyone: HashSet<Uuid>,
    pub chosen_kit: HashMap<Uuid, String>,
    pub wanted_base: HashMap<Uuid, usize>,
    pub placed: HashMap<BlockPos, BlockState>,
    pub kills: HashMap<Uuid, i32>,
    pub deaths: HashMap<Uuid, i32>,
    pub scored: HashMap<Uuid, i32>,
    pub last_hit: HashMap<Uuid, Uuid>,
    pub bow_cooldown_until_tick: HashMap<Uuid, u64>,
    pub winner_base: Option<usize>,
    pending_heal: HashMap<Uuid, f32>,
    tick_accum: u64,
}

impl BridgeGame {
    pub fn new(content: BridgeContent, arena_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let arena = content
            .arenas
            .get(arena_id)
            .cloned()
            .ok_or_else(|| format!("unknown bridge arena `{arena_id}`"))?;
        let border = BridgeBox::from_corners(&arena.border);
        let mut areas = Vec::new();
        let mut portals = Vec::new();
        let mut cages = Vec::new();
        let mut bases = Vec::new();
        for b in &arena.bases {
            areas.push(BridgeBox::from_corners(&b.area));
            portals.push(BridgeBox::from_corners(&b.portal));
            cages.push(b.cage.as_ref().map(BridgeBox::from_corners));
            bases.push(Vec::new());
        }
        let n = arena.bases.len();
        let default_kit_id = content.default_kit().id.clone();
        Ok(Self {
            settings: content.settings,
            arena,
            default_kit_id,
            kits: content.kits.into_iter().collect(),
            messages,
            state: BridgeMatchState::Waiting,
            timer: 0,
            reset_countdown: 0,
            round: 0,
            border,
            areas,
            portals,
            cages,
            cage_floors: vec![BlockState::AIR; n],
            bases,
            points: vec![0; n],
            everyone: HashSet::new(),
            chosen_kit: HashMap::new(),
            wanted_base: HashMap::new(),
            placed: HashMap::new(),
            kills: HashMap::new(),
            deaths: HashMap::new(),
            scored: HashMap::new(),
            last_hit: HashMap::new(),
            bow_cooldown_until_tick: HashMap::new(),
            winner_base: None,
            pending_heal: HashMap::new(),
            tick_accum: 0,
        })
    }

    pub fn base_of(&self, player: Uuid) -> Option<usize> {
        self.bases.iter().position(|b| b.contains(&player))
    }

    pub fn can_build(&self, pos: BlockPos) -> bool {
        if !self.border.contains_block(pos) {
            return false;
        }
        !self.areas.iter().any(|a| a.contains_block(pos))
    }

    pub fn kit_for(&self, player: Uuid) -> &BridgeKit {
        let id = self
            .chosen_kit
            .get(&player)
            .map(String::as_str)
            .unwrap_or(&self.default_kit_id);
        self.kits
            .get(id)
            .unwrap_or_else(|| &self.kits[&self.default_kit_id])
    }

    pub fn bow_cooldown_secs(&self, player: Uuid) -> i32 {
        self.kit_for(player)
            .bow_cooldown
            .unwrap_or(self.settings.bow_cooldown)
    }

    pub fn start_now(&mut self, inst: &mut Instance) {
        start_match(inst, self);
    }

    pub fn finish_reset_now(&mut self) {
        self.reset_countdown = 0;
    }

    /// Remembers the original state of a block the first time players touch it so every
    /// round/ match reset restores the arena exactly as loaded.
    fn remember_block(&mut self, pos: BlockPos, original: BlockState) {
        self.placed.entry(pos).or_insert(original);
    }

    fn restore_blocks(&mut self, inst: &mut Instance) {
        for (pos, original) in self.placed.drain() {
            inst.place(pos, original);
        }
    }

    pub fn reset_for_next_match(&mut self, inst: &mut Instance) {
        self.restore_blocks(inst);
        open_all_cages(inst, self);
        inst.clear_all_entities();
        self.state = BridgeMatchState::Waiting;
        self.timer = 0;
        self.reset_countdown = 0;
        self.round = 0;
        for b in &mut self.bases {
            b.clear();
        }
        self.points.fill(0);
        self.everyone.clear();
        self.chosen_kit.clear();
        self.wanted_base.clear();
        self.kills.clear();
        self.deaths.clear();
        self.scored.clear();
        self.last_hit.clear();
        self.bow_cooldown_until_tick.clear();
        self.winner_base = None;
        self.pending_heal.clear();
        self.tick_accum = 0;
    }
}

pub fn setup() -> Setup {
    let mut profile = SimProfile::arena();
    profile.rules.fall_damage = false;
    profile.hunger = false;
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
        if pb.join("bridge/bridge.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("bridge/bridge.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

pub fn init_default(inst: &mut Instance) {
    let dir = find_content_dir();
    match load_arena(&dir, "boo") {
        Ok(g) => inst.insert_resource(g),
        Err(e) => tracing::error!("bridge init failed: {e}"),
    }
}

pub fn load_arena(content_dir: &Path, arena_id: &str) -> Result<BridgeGame, String> {
    let c = BridgeContent::load_dir(&content_dir.join("bridge"))?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    BridgeGame::new(c, arena_id, msgs)
}

pub fn install(reg: &mut Registry) {
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_move);
    reg.hooks.block_place.on(on_block_place);
    reg.hooks.block_break.on(on_block_break);
    reg.hooks.shoot_bow.on(on_shoot_bow);
    reg.hooks.damage.on(on_damage);
    reg.hooks.death.on(on_death);
    reg.hooks.tick.on(on_tick);

    let t = &mut reg.commands;
    for cmd in ["bridge", "tb"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| inst.transfer(u, "lobby-1")));
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    enum JoinMode {
        Play([f64; 3], (f32, f32)),
        Spectate([f64; 3], (f32, f32)),
    }
    let Some(mode) = inst.resource_mut::<BridgeGame>().map(|g| {
        let wait_pos = [g.arena.waiting.x, g.arena.waiting.y, g.arena.waiting.z];
        let wait_rot = (g.arena.waiting.yaw, g.arena.waiting.pitch);
        if matches!(g.state, BridgeMatchState::Waiting | BridgeMatchState::Starting)
            && g.everyone.len() < g.arena.slots()
        {
            g.everyone.insert(player);
            g.chosen_kit
                .entry(player)
                .or_insert_with(|| g.default_kit_id.clone());
            JoinMode::Play(wait_pos, wait_rot)
        } else {
            JoinMode::Spectate(wait_pos, wait_rot)
        }
    }) else {
        return;
    };
    match mode {
        JoinMode::Play(pos, rot) => {
            inst.set_game_mode_of(player, 2);
            inst.teleport(player, pos, Some(rot));
        }
        JoinMode::Spectate(pos, rot) => {
            inst.set_game_mode_of(player, 3);
            inst.teleport(player, pos, Some(rot));
        }
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let forfeit_winner = inst.resource_mut::<BridgeGame>().and_then(|g| {
        let was_participant = g.everyone.remove(&player);
        for b in &mut g.bases {
            b.retain(|&u| u != player);
        }
        g.chosen_kit.remove(&player);
        g.wanted_base.remove(&player);
        g.last_hit.remove(&player);
        g.bow_cooldown_until_tick.remove(&player);
        g.kills.remove(&player);
        g.deaths.remove(&player);
        g.scored.remove(&player);
        if was_participant && g.state == BridgeMatchState::Playing {
            let live: Vec<usize> = (0..g.bases.len()).filter(|&i| !g.bases[i].is_empty()).collect();
            if live.len() == 1 {
                return Some(Some(live[0]));
            } else if live.is_empty() {
                return Some(None);
            }
        }
        None
    });
    if let Some(winner) = forfeit_winner {
        end_match(inst, winner);
    }
}

fn on_block_place(inst: &mut Instance, ev: &mut hk::BlockPlace) {
    let allow = inst.resource::<BridgeGame>().is_some_and(|g| {
        g.state == BridgeMatchState::Playing && g.reset_countdown == 0 && g.can_build(ev.pos)
    });
    if !allow {
        ev.cancelled = true;
        return;
    }
    let original = inst.block(ev.pos);
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        g.remember_block(ev.pos, original);
    }
}

fn on_block_break(inst: &mut Instance, ev: &mut hk::BlockBreak) {
    let allow = inst.resource::<BridgeGame>().is_some_and(|g| {
        g.state == BridgeMatchState::Playing && g.reset_countdown == 0 && g.can_build(ev.pos)
    });
    if !allow {
        ev.cancelled = true;
        return;
    }
    let original = inst.block(ev.pos);
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        g.remember_block(ev.pos, original);
    }
}

fn on_shoot_bow(inst: &mut Instance, ev: &mut hk::ShootBow) {
    let tick = inst.ticks();
    let mut blocked = false;
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        let until = g.bow_cooldown_until_tick.get(&ev.player).copied().unwrap_or(0);
        if tick < until {
            blocked = true;
        } else {
            let cd_ticks = (g.bow_cooldown_secs(ev.player).max(0) as u64) * 20;
            g.bow_cooldown_until_tick.insert(ev.player, tick + cd_ticks);
        }
    }
    if blocked {
        ev.cancelled = true;
    }
}

fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    let cancel = inst.resource::<BridgeGame>().is_some_and(|g| {
        if g.state != BridgeMatchState::Playing || g.reset_countdown > 0 {
            return true;
        }
        if !g.settings.fall_damage && ev.damage_type == "minecraft:fall" {
            return true;
        }
        if let (Some(att), Some(vb)) = (ev.attacker, g.base_of(ev.victim))
            && g.base_of(att) == Some(vb)
        {
            return true;
        }
        false
    });
    if cancel {
        ev.cancelled = true;
    } else if let Some(att) = ev.attacker
        && let Some(g) = inst.resource_mut::<BridgeGame>()
    {
        g.last_hit.insert(ev.victim, att);
    }
}

fn on_death(inst: &mut Instance, ev: &mut hk::PlayerDeath) {
    ev.cancelled = true;
    let player = ev.player;
    let state = inst.resource::<BridgeGame>().map(|g| g.state);
    if state == Some(BridgeMatchState::Playing) {
        respawn_player(inst, player);
        return;
    }
    // Cancelled deaths leave the player at 1 health; restore them next tick.
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        let hp = g.kit_for(player).max_health.unwrap_or(20) as f32;
        g.pending_heal.insert(player, hp);
    }
}

fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let action = inst.resource::<BridgeGame>().and_then(|g| {
        if g.state != BridgeMatchState::Playing || g.reset_countdown > 0 {
            return None;
        }
        let own = g.base_of(player)?;
        if !g.border.contains_pos(ev.to, 2.0) {
            return Some(MoveOutcome::Respawn);
        }
        for (idx, portal) in g.portals.iter().enumerate() {
            if idx != own && portal.contains_pos(ev.to, 0.25) && !g.bases[idx].is_empty() {
                return Some(MoveOutcome::Score { own });
            }
        }
        None
    });
    match action {
        Some(MoveOutcome::Respawn) => respawn_player(inst, player),
        Some(MoveOutcome::Score { own }) => score_goal(inst, player, own),
        None => {}
    }
}

enum MoveOutcome {
    Respawn,
    Score { own: usize },
}

fn on_tick(inst: &mut Instance, _ev: &mut hk::Tick) {
    let heals: Vec<(Uuid, f32)> = inst
        .resource_mut::<BridgeGame>()
        .map(|g| g.pending_heal.drain().collect())
        .unwrap_or_default();
    for (u, hp) in heals {
        inst.set_health(u, hp);
    }
    let second = {
        let Some(g) = inst.resource_mut::<BridgeGame>() else {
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
    if !second {
        return;
    }

    let state = inst.resource::<BridgeGame>().map(|g| g.state);
    match state {
        Some(BridgeMatchState::Waiting) => {
            let ready = inst.resource_mut::<BridgeGame>().is_some_and(|g| {
                if g.everyone.len() >= g.arena.min_players {
                    g.state = BridgeMatchState::Starting;
                    g.timer = if g.everyone.len() >= g.arena.slots() {
                        g.settings.start_on_full
                    } else {
                        g.settings.waiting_time
                    };
                    true
                } else {
                    false
                }
            });
            let _ = ready;
        }
        Some(BridgeMatchState::Starting) => {
            let go = {
                let g = inst.resource_mut::<BridgeGame>().unwrap();
                if g.everyone.len() < g.arena.min_players {
                    g.state = BridgeMatchState::Waiting;
                    false
                } else {
                    g.timer -= 1;
                    g.timer <= 0
                }
            };
            if go {
                inst.resource_scope(|inst, g: &mut BridgeGame| start_match(inst, g));
            }
        }
        Some(BridgeMatchState::Playing) => {
            let (open_cages, time_winner) = {
                let g = inst.resource_mut::<BridgeGame>().unwrap();
                let mut open_cages = false;
                if g.reset_countdown > 0 {
                    g.reset_countdown -= 1;
                    if g.reset_countdown == 0 {
                        open_cages = true;
                    }
                }
                g.timer -= 1;
                let timeout = if g.timer <= 0 {
                    let max_pts = g.points.iter().copied().max().unwrap_or(0);
                    let leaders: Vec<usize> = g
                        .points
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &p)| (p == max_pts).then_some(i))
                        .collect();
                    Some((leaders.len() == 1).then_some(leaders[0]))
                } else {
                    None
                };
                (open_cages, timeout)
            };
            if open_cages {
                inst.resource_scope(|inst, g: &mut BridgeGame| open_all_cages(inst, g));
            }
            if let Some(winner) = time_winner {
                end_match(inst, winner);
            }
        }
        Some(BridgeMatchState::Ending) => {
            let close_now = inst.resource_mut::<BridgeGame>().is_some_and(|g| {
                g.timer -= 1;
                g.timer <= 0
            });
            if close_now {
                for u in inst.players() {
                    inst.transfer(u, "lobby-1");
                }
                inst.resource_scope(|inst, g: &mut BridgeGame| g.reset_for_next_match(inst));
            }
        }
        _ => {}
    }
}

fn start_match(inst: &mut Instance, g: &mut BridgeGame) {
    g.state = BridgeMatchState::Playing;
    g.timer = g.settings.gameplay_time;
    for b in &mut g.bases {
        b.clear();
    }
    let mut order: Vec<Uuid> = g.everyone.iter().copied().collect();
    order.sort();
    for &u in &order {
        if let Some(&want) = g.wanted_base.get(&u)
            && want < g.bases.len()
            && g.bases[want].len() < g.arena.team_size
        {
            g.bases[want].push(u);
        }
    }
    for u in order {
        if g.base_of(u).is_some() {
            continue;
        }
        if let Some((min_idx, _)) = g.bases.iter().enumerate().min_by_key(|(_, b)| b.len()) {
            g.bases[min_idx].push(u);
        }
    }
    // Snapshot cage floor materials and open cages.
    for i in 0..g.cages.len() {
        if let Some(c) = g.cages[i] {
            let st = inst.block(c.center_block());
            g.cage_floors[i] = st;
        }
    }
    let players: Vec<(usize, Uuid)> = g
        .bases
        .iter()
        .enumerate()
        .flat_map(|(bi, list)| list.iter().map(move |&u| (bi, u)))
        .collect();
    for (bi, u) in players {
        let loc = &g.arena.bases[bi].spawn;
        inst.set_game_mode_of(u, 0);
        equip_player(inst, g, u, bi);
        inst.teleport(u, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
    }
    open_all_cages(inst, g);
}

fn open_all_cages(inst: &mut Instance, g: &BridgeGame) {
    for c in g.cages.iter().flatten() {
        fill_box(inst, *c, BlockState::AIR);
    }
}

fn close_all_cages(inst: &mut Instance, g: &BridgeGame) {
    for (i, cage_opt) in g.cages.iter().enumerate() {
        if let Some(c) = cage_opt {
            let fill = if inst.block_table().info(g.cage_floors[i]).is_air {
                inst.block_table()
                    .state("minecraft:glass", &[])
                    .unwrap_or(BlockState::AIR)
            } else {
                g.cage_floors[i]
            };
            fill_box(inst, *c, fill);
        }
    }
}

fn fill_box(inst: &mut Instance, b: BridgeBox, state: BlockState) {
    for x in b.min_x..=b.max_x {
        for y in b.min_y..=b.max_y {
            for z in b.min_z..=b.max_z {
                inst.place(BlockPos::new(x, y, z), state);
            }
        }
    }
}

fn equip_player(inst: &mut Instance, g: &BridgeGame, player: Uuid, base_idx: usize) {
    let kit = g.kit_for(player).clone();
    let max_hp = kit.max_health.unwrap_or(20) as f32;
    inst.set_max_health(player, max_hp);
    inst.set_health(player, max_hp);
    inst.set_food(player, 20, 20.0);
    inst.clear_player_effects(player);
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }

    for item_def in &kit.items {
        let stack = item_def.build_stack(inst.item_table());
        if stack.is_empty() {
            continue;
        }
        if let Some(slot) = item_def.slot
            && slot < 36
        {
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[slot] = stack;
            }
        } else {
            inst.give(player, stack);
        }
    }

    let armor_mode = kit.armor.as_deref().unwrap_or("team");
    if armor_mode == "team" && !kit.no_armor.unwrap_or(false) {
        let color_rgb = team_leather_rgb(&g.arena.bases[base_idx].color);
        let pieces = [
            (36, "minecraft:leather_boots"),
            (37, "minecraft:leather_leggings"),
            (38, "minecraft:leather_chestplate"),
            (39, "minecraft:leather_helmet"),
        ];
        for (slot, mat) in pieces {
            if let Some(id) = inst.item_table().get(mat)
                && let Some(inv) = inst.inventory_mut(player)
            {
                inv.items[slot] = ItemStack::new(id, 1)
                    .with(Comp::DyedColor(color_rgb))
                    .with(Comp::Unbreakable);
            }
        }
    } else if armor_mode == "iron" && !kit.no_armor.unwrap_or(false) {
        for (slot, mat) in [
            (36, "minecraft:iron_boots"),
            (37, "minecraft:iron_leggings"),
            (38, "minecraft:iron_chestplate"),
            (39, "minecraft:iron_helmet"),
        ] {
            if let Some(id) = inst.item_table().get(mat)
                && let Some(inv) = inst.inventory_mut(player)
            {
                inv.items[slot] = ItemStack::new(id, 1);
            }
        }
    }

    let block_name = team_terracotta_name(&g.arena.bases[base_idx].color, &g.settings.block_material);
    if let Some(id) = inst.item_table().get(&block_name) {
        let blocks = ItemStack::new(id, 64);
        if let Some(inv) = inst.inventory_mut(player)
            && inv.items[8].is_empty()
        {
            inv.items[8] = blocks;
        } else {
            inst.give(player, blocks);
        }
    }
}

fn score_goal(inst: &mut Instance, scorer: Uuid, own: usize) {
    let won = inst.resource_mut::<BridgeGame>().is_some_and(|g| {
        g.points[own] += 1;
        *g.scored.entry(scorer).or_insert(0) += 1;
        g.points[own] >= g.arena.goal
    });
    if won {
        end_match(inst, Some(own));
        return;
    }

    inst.resource_scope(|inst, g: &mut BridgeGame| {
        // With no reset delay the cages must stay open; otherwise they are closed once
        // and never reopened (on_tick only opens them when the countdown reaches 0).
        if g.arena.reset_time > 0 {
            close_all_cages(inst, g);
            g.reset_countdown = g.arena.reset_time;
        } else {
            g.reset_countdown = 0;
        }
        g.round += 1;
        if g.arena.reset_blocks != 0 && g.round >= g.arena.reset_blocks {
            g.restore_blocks(inst);
            g.round = 0;
        }
        g.last_hit.clear();
        g.bow_cooldown_until_tick.clear();
        let players: Vec<(usize, Uuid)> = g
            .bases
            .iter()
            .enumerate()
            .flat_map(|(bi, list)| list.iter().map(move |&u| (bi, u)))
            .collect();
        for (bi, u) in players {
            let loc = &g.arena.bases[bi].spawn;
            inst.teleport(u, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
            equip_player(inst, g, u, bi);
        }
    });
}

fn respawn_player(inst: &mut Instance, player: Uuid) {
    inst.resource_scope(|inst, g: &mut BridgeGame| {
        g.bow_cooldown_until_tick.remove(&player);
        *g.deaths.entry(player).or_insert(0) += 1;
        let killer = g.last_hit.remove(&player);
        if let Some(killer) = killer {
            *g.kills.entry(killer).or_insert(0) += 1;
        }
        cosmetics::on_kill(inst, killer, player, cosmetics::KillLine::Everyone);
        if let Some(bi) = g.base_of(player) {
            let loc = &g.arena.bases[bi].respawn;
            inst.set_game_mode_of(player, 0);
            inst.teleport(player, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
            equip_player(inst, g, player, bi);
            inst.add_effect(player, "minecraft:blindness", 0, 60);
            let hp = g.kit_for(player).max_health.unwrap_or(20) as f32;
            g.pending_heal.insert(player, hp);
        }
    });
}

fn end_match(inst: &mut Instance, winner: Option<usize>) {
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        if g.state == BridgeMatchState::Ending {
            return;
        }
        g.state = BridgeMatchState::Ending;
        g.winner_base = winner;
        g.timer = g.settings.ending_time.max(1);
        let winners = winner.map(|w| g.bases[w].clone()).unwrap_or_default();
        cosmetics::on_win(inst, &winners);
    }
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<BridgeGame>().map_or_else(
        || Component::text("Bridge"),
        |g| {
            Component::text(format!(
                "[더 브릿지] {} ({:?}, 점수 {:?})",
                g.arena.name, g.state, g.points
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
    use meteus_sim::item::ItemStack;
    use meteus_sim::maps::MapStore;
    use meteus_sim::{CarryCore, PlayerCarry, SimContext};
    use platform_db::ranks::Rank;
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

    #[test]
    fn loads_all_12_bridge_arenas_and_9_kits() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/bridge");
        let c = BridgeContent::load_dir(&dir).expect("load bridge content");
        assert_eq!(c.arenas.len(), 12);
        assert_eq!(c.kits.len(), 9);
        let archer = &c.kits["archer"];
        assert!(!archer.is_unlocked(Rank::Default, 1));
        assert!(archer.is_unlocked(Rank::Default, 2));
        assert!(!archer.is_unlocked(Rank::Youtuber, 0));
        for kit in ["naked", "premium_hardcore"] {
            assert!(c.kits[kit].is_unlocked(Rank::Default, 0));
        }
    }

    #[test]
    fn bridge_portal_scoring_bow_cooldown_and_block_reset() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_arena(&root.join("content"), "boo").unwrap();
        // Force quick round block reset after 1 round for test.
        game.arena.reset_blocks = 1;
        game.arena.goal = 2;

        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-bridge".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-4..=4)
                    .flat_map(|x| {
                        (-4..=4).map(move |z| {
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
        let mut inst = Instance::new(sim_ctx(), "bridge-1", tpl, ([0.0, 93.0, 0.0], 0.0), &s);
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        attach(&mut inst, p1, "Bridge1");
        attach(&mut inst, p2, "Bridge2");

        inst.resource_scope(|inst, g: &mut BridgeGame| g.start_now(inst));

        // Build inside bridge middle (0, 93, 0) allowed; inside base area rejected!
        let mid_pos = BlockPos::new(0, 93, 0);
        let terra = inst.block_table().state("minecraft:red_terracotta", &[]).unwrap();
        let mut ok_place = hk::BlockPlace {
            player: p1,
            pos: mid_pos,
            state: terra,
            against: BlockPos::new(0, 92, 0),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut ok_place);
        assert!(!ok_place.cancelled);
        inst.place(mid_pos, terra);

        let base0_area = inst.resource::<BridgeGame>().unwrap().areas[0].center_block();
        let mut bad_place = hk::BlockPlace {
            player: p1,
            pos: base0_area,
            state: terra,
            against: base0_area,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut bad_place);
        assert!(bad_place.cancelled);

        // Bow cooldown: first shot succeeds, immediate second shot is cancelled.
        let mut shot1 = hk::ShootBow {
            player: p1,
            projectile: 1,
            hand: 0,
            weapon: ItemStack::EMPTY,
            ammunition: ItemStack::EMPTY,
            force: 1.0,
            velocity: [1.0, 0.0, 0.0],
            cancelled: false,
        };
        inst.fire(&mut shot1);
        assert!(!shot1.cancelled);
        let mut shot2 = shot1.clone();
        inst.fire(&mut shot2);
        assert!(shot2.cancelled);

        // Portal scoring by p1 (team 0) into team 1 portal awards point and clears placed block!
        let enemy_portal = inst.resource::<BridgeGame>().unwrap().portals[1].center_block();
        let mut score_move = hk::PlayerMove {
            player: p1,
            from: [0.0, 93.0, 0.0],
            to: [
                enemy_portal.x as f64 + 0.5,
                enemy_portal.y as f64 + 0.2,
                enemy_portal.z as f64 + 0.5,
            ],
            cancelled: false,
        };
        inst.fire(&mut score_move);
        assert_eq!(inst.resource::<BridgeGame>().unwrap().points[0], 1);
        assert!(inst.block_table().info(inst.block(mid_pos)).is_air);

        // Finish round countdown then score 2nd goal -> match ends with winner_base = Some(0)!
        inst.resource_mut::<BridgeGame>().unwrap().finish_reset_now();
        inst.fire(&mut score_move);
        let g = inst.resource::<BridgeGame>().unwrap();
        assert_eq!(g.state, BridgeMatchState::Ending);
        assert_eq!(g.winner_base, Some(0));
    }

    #[test]
    fn bridge_waiting_death_heals_and_zero_reset_time_keeps_cages_open() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_arena(&root.join("content"), "boo").unwrap();
        game.arena.reset_time = 0;
        game.arena.goal = 5;

        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-bridge".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-4..=4)
                    .flat_map(|x| {
                        (-4..=4).map(move |z| {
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
        let mut inst = Instance::new(sim_ctx(), "bridge-unit", tpl, ([0.0, 93.0, 0.0], 0.0), &s);
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        attach(&mut inst, p1, "Bridge1");
        attach(&mut inst, p2, "Bridge2");

        // Waiting death is cancelled without counting a death or eliminating; health returns.
        assert!(matches!(
            inst.resource::<BridgeGame>().unwrap().state,
            BridgeMatchState::Waiting | BridgeMatchState::Starting
        ));
        inst.set_health(p1, 0.0);
        {
            let g = inst.resource::<BridgeGame>().unwrap();
            assert!(!g.deaths.contains_key(&p1));
            assert!(g.everyone.contains(&p1));
        }
        inst.tick();
        assert_eq!(inst.health(p1), Some(20.0));

        // Playing death respawns with the kit's max health on the following tick.
        inst.resource_scope(|inst, g: &mut BridgeGame| g.start_now(inst));
        inst.set_health(p1, 0.0);
        assert_eq!(inst.resource::<BridgeGame>().unwrap().deaths.get(&p1), Some(&1));
        inst.tick();
        assert_eq!(inst.health(p1), Some(20.0));

        // With reset_time == 0 the cages stay open and no reset countdown blocks play.
        let cage_center = inst.resource::<BridgeGame>().unwrap().cages[0]
            .unwrap()
            .center_block();
        let enemy_portal = inst.resource::<BridgeGame>().unwrap().portals[1].center_block();
        let mut score_move = hk::PlayerMove {
            player: p1,
            from: [0.0, 93.0, 0.0],
            to: [
                enemy_portal.x as f64 + 0.5,
                enemy_portal.y as f64 + 0.2,
                enemy_portal.z as f64 + 0.5,
            ],
            cancelled: false,
        };
        inst.fire(&mut score_move);
        let g = inst.resource::<BridgeGame>().unwrap();
        assert_eq!(g.points[0], 1);
        assert_eq!(g.reset_countdown, 0);
        assert_eq!(g.round, 1);
        assert!(inst.block_table().info(inst.block(cage_center)).is_air);
    }
}
