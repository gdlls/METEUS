//! Build Battle match logic (`Solo`, `Team`, `Guess The Build`) on static non-flowing blocks:
//! plot confinement, blacklisted item filter, plot floor/time/weather/biome/particle options,
//! theme voting, 1-6 plot voting (default 3 when unvoted), and GTB chat guess detection.

pub mod content;
mod menus;
mod mobs;
pub mod plot;

use content::{BbArena, BbContent, BbOptions, BbSettings, BbThemes, ClassicTimers, ThemeDef, holiday};
use mc_proto::packets::play::{GameEvent, SetTime};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::minigame::{
    self as mg, Boards, Finish, MatchResult, MemberResult, Outcome, Rotation, SideResult, Standing,
};
use meteus_hub::{cosmetics, matchflow};
use meteus_hub::{runtime::now_ms, sound};
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use meteus_sim::profile::SimProfile;
use platform_db::economy::CounterOp;
use platform_ui::lang::Messages;
use platform_ui::table::{self, Row};
use plot::{Plot, PlotTime, PlotWeather};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const BAR_ID: Uuid = Uuid::from_u128(0x6262_6174_746c_4000_8000_0000_0000_0001);
/// How far a builder may leave the plot (`keepInPlots`).
const PLOT_MARGIN: f64 = 5.0;
const THEMES_OFFERED: usize = 5;
const WAITING_NOTICE: i32 = 30;
/// A plot nobody voted on gets this from each voter.
const DEFAULT_VOTE: i32 = 3;
/// Seconds without a move or a look around: in a countdown, while waiting for players, building.
const IDLE_STARTING: i32 = 90;
const IDLE_WAITING: i32 = 300;
const IDLE_BUILDING: i32 = 180;
/// Guessers do not wait longer than this for a builder who places nothing.
const IDLE_BUILDER: i32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BbMatchState {
    Waiting,
    Starting,
    ThemeVote,
    Build,
    PlotVote,
    GtbSelect,
    GtbBuild,
    GtbDelay,
    Ending,
}

pub struct BuildBattleGame {
    pub settings: BbSettings,
    pub themes: BbThemes,
    pub options: BbOptions,
    pub arena: BbArena,
    pub messages: Arc<Messages>,
    pub state: BbMatchState,
    pub timer: i32,
    pub plots: Vec<Plot>,
    pub everyone: HashSet<Uuid>,
    pub join_order: Vec<Uuid>,
    pub plot_of: HashMap<Uuid, usize>,
    // Classic / Team
    pub theme_choices: Vec<ThemeDef>,
    pub theme_votes: HashMap<Uuid, usize>,
    pub active_theme: Option<ThemeDef>,
    pub vote_queue: Vec<usize>,
    pub voting_plot: Option<usize>,
    pub vote_of: HashMap<Uuid, i32>,
    /// (reporter, plot): everyone may report a build once.
    pub reported: HashSet<(Uuid, usize)>,
    pub ranked_plots: Vec<usize>,
    // GTB
    pub gtb_points: HashMap<Uuid, i32>,
    pub builders: Vec<Uuid>,
    /// Index into `builders`; one who leaves drops out of the list.
    pub round: usize,
    /// Rounds begun: the plots are used in turn.
    rounds_begun: usize,
    pub current_builder: Option<Uuid>,
    /// The builder's three themes, one of each difficulty.
    pub offered: Vec<ThemeDef>,
    pub gtb_difficulty: i32,
    pub gtb_guessed: Vec<Uuid>,
    /// Letters of the theme shown in the hint.
    revealed: HashSet<usize>,
    /// The length of the theme was told this round.
    length_told: bool,
    /// Who celebrates until everyone goes home.
    winners: Vec<Uuid>,
    arenas: std::collections::BTreeMap<String, BbArena>,
    rotation: Rotation,
    boards: Boards,
    match_id: Uuid,
    started_at_ms: i64,
    waiting_notice: i32,
    floor_npcs: Vec<i32>,
    /// Whose sky differs from the world's: (time set, raining).
    skies: HashMap<Uuid, (PlotTime, PlotWeather)>,
    tick_accum: u64,
    ticks: u64,
}

/// Lower case without spaces, hyphens and apostrophes: how guesses are compared.
fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '\''))
        .collect()
}

/// A random index below `n` (which is not 0).
fn random(n: usize) -> usize {
    (Uuid::new_v4().as_u128() % n as u128) as usize
}

fn text(s: impl ToString) -> Placeholder {
    Placeholder::Text(s.to_string())
}

impl BuildBattleGame {
    pub fn new(content: BbContent, arena_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let arena = content
            .arenas
            .get(arena_id)
            .cloned()
            .ok_or_else(|| format!("unknown buildbattle arena `{arena_id}`"))?;
        let mut game = Self {
            settings: content.settings,
            themes: content.themes,
            options: content.options,
            arena: arena.clone(),
            messages,
            state: BbMatchState::Waiting,
            timer: 0,
            plots: Vec::new(),
            everyone: HashSet::new(),
            join_order: Vec::new(),
            plot_of: HashMap::new(),
            theme_choices: Vec::new(),
            theme_votes: HashMap::new(),
            active_theme: None,
            vote_queue: Vec::new(),
            voting_plot: None,
            vote_of: HashMap::new(),
            reported: HashSet::new(),
            ranked_plots: Vec::new(),
            gtb_points: HashMap::new(),
            builders: Vec::new(),
            round: 0,
            rounds_begun: 0,
            current_builder: None,
            offered: Vec::new(),
            gtb_difficulty: 1,
            gtb_guessed: Vec::new(),
            revealed: HashSet::new(),
            length_told: false,
            winners: Vec::new(),
            arenas: content.arenas,
            rotation: Rotation::default(),
            boards: Boards::default(),
            match_id: Uuid::new_v4(),
            started_at_ms: 0,
            waiting_notice: 0,
            floor_npcs: Vec::new(),
            skies: HashMap::new(),
            tick_accum: 0,
            ticks: 0,
        };
        game.set_arena(arena);
        Ok(game)
    }

    fn set_arena(&mut self, arena: BbArena) {
        self.plots = arena
            .plots
            .iter()
            .enumerate()
            .map(|(i, corners)| Plot::from_corners(i, corners, &self.settings.default_floor))
            .collect();
        self.arena = arena;
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("buildbattle", key, args)
    }

    /// To everyone in the match and watching it.
    fn broadcast(&self, inst: &Instance, msg: &Component) {
        inst.broadcast_message(msg);
    }

    fn classic_timers(&self) -> &ClassicTimers {
        if self.arena.kind == "team" {
            &self.settings.timers.team
        } else {
            &self.settings.timers.classic
        }
    }

    fn lobby_time(&self) -> i32 {
        if self.arena.is_gtb() {
            self.settings.timers.gtb.lobby
        } else {
            self.classic_timers().lobby
        }
    }

    fn theme_name(&self) -> String {
        self.active_theme
            .as_ref()
            .map(|t| t.ko.clone())
            .unwrap_or_default()
    }

    /// Where this player may build right now.
    fn builder_plot(&self, player: Uuid) -> Option<usize> {
        let building = match self.state {
            BbMatchState::Build => true,
            BbMatchState::GtbBuild => self.current_builder == Some(player),
            _ => false,
        };
        building.then(|| self.plot_of.get(&player).copied()).flatten()
    }

    /// Whose options this player may change: also while the theme is voted on.
    fn option_plot(&self, player: Uuid) -> Option<usize> {
        if self.state == BbMatchState::ThemeVote {
            return self.plot_of.get(&player).copied();
        }
        self.builder_plot(player)
    }

    /// The plot the player is at: their own, or the one everybody visits.
    fn visited_plot(&self, player: Uuid) -> Option<usize> {
        match self.state {
            BbMatchState::Waiting | BbMatchState::Starting => None,
            BbMatchState::ThemeVote | BbMatchState::Build => self.plot_of.get(&player).copied(),
            BbMatchState::PlotVote => self.voting_plot,
            BbMatchState::GtbSelect | BbMatchState::GtbBuild | BbMatchState::GtbDelay => {
                self.current_builder.and_then(|b| self.plot_of.get(&b).copied())
            }
            BbMatchState::Ending => self.ranked_plots.first().copied(),
        }
    }

    pub fn is_blacklisted_item(&self, mc_name: &str) -> bool {
        let lower = mc_name
            .strip_prefix("minecraft:")
            .unwrap_or(mc_name)
            .to_ascii_lowercase();
        self.settings
            .blacklisted_items
            .iter()
            .any(|b| lower.contains(&b.to_ascii_lowercase()))
    }

    pub fn is_blacklisted_floor(&self, mat: &str) -> bool {
        let upper = mat.strip_prefix("minecraft:").unwrap_or(mat).to_ascii_uppercase();
        self.settings
            .blacklisted_floors
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&upper))
    }

    /// Solo and team themes: the holiday's own around it.
    fn theme_pool(&self, seoul_date: &str) -> Vec<ThemeDef> {
        let pool = holiday(seoul_date)
            .and_then(|h| self.themes.holidays.get(h))
            .unwrap_or(if self.arena.kind == "team" {
                &self.themes.teams
            } else {
                &self.themes.classic
            });
        pool.iter()
            .filter(|t| !self.themes.blacklist.contains(&t.en.to_lowercase()))
            .cloned()
            .collect()
    }

    /// Players by points; those who left come last. Equal points share a place.
    pub fn gtb_ranking(&self) -> Vec<(Uuid, i32)> {
        let mut list: Vec<(Uuid, i32)> = self.gtb_points.iter().map(|(u, p)| (*u, *p)).collect();
        list.sort_by_key(|&(u, p)| (!self.everyone.contains(&u), std::cmp::Reverse(p), u));
        list
    }

    pub fn start_classic_build_for_test(&mut self, inst: &mut Instance, theme: ThemeDef) {
        assign_plots(inst, self);
        self.active_theme = Some(theme);
        enter_build(inst, self);
    }

    pub fn begin_plot_vote_for_test(&mut self, inst: &mut Instance) {
        begin_plot_vote(inst, self);
    }

    pub fn advance_plot_vote_for_test(&mut self, inst: &mut Instance) {
        next_plot(inst, self);
    }

    pub fn start_gtb_round_for_test(&mut self, builder: Uuid, theme: ThemeDef, difficulty: i32) {
        self.plot_of.entry(builder).or_insert(0);
        self.state = BbMatchState::GtbBuild;
        self.current_builder = Some(builder);
        self.active_theme = Some(theme);
        self.gtb_difficulty = difficulty;
        self.gtb_guessed.clear();
        self.timer = self.settings.timers.gtb.build;
    }
}

pub fn setup() -> Setup {
    // BuildBattle explicitly disables fluid flow and world physics: static blocks!
    let profile = SimProfile::arcade();
    Setup {
        profile,
        install,
        init: init_default,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

/// The instances of a full server: one per mode.
pub fn setups() -> Vec<(String, Setup)> {
    ["buildbattle", "buildbattle-team", "buildbattle-gtb"]
        .into_iter()
        .map(|n| (n.to_owned(), setup()))
        .collect()
}

fn find_content_dir() -> PathBuf {
    if let Ok(p) = std::env::var("METEUS_CONTENT") {
        let pb = PathBuf::from(p);
        if pb.join("buildbattle/buildbattle.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("buildbattle/buildbattle.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

/// `buildbattle` is solo; `buildbattle-team` and `buildbattle-gtb` name their mode.
pub fn init_default(inst: &mut Instance) {
    let dir = find_content_dir();
    let mode = mg::instance_mode(inst.name()).unwrap_or("solo").to_owned();
    let loaded = BbContent::load_dir(&dir.join("buildbattle")).and_then(|c| {
        let ids: Vec<String> = c
            .arenas
            .iter()
            .filter(|(_, a)| a.kind == mode)
            .map(|(id, _)| id.clone())
            .collect();
        let first = ids
            .first()
            .ok_or_else(|| format!("no buildbattle arenas for `{mode}`"))?;
        let msgs = Arc::new(Messages::load_dir(&dir.join("lang"))?);
        let mut g = BuildBattleGame::new(c, first, msgs)?;
        inst.use_map(&g.arena.world)?;
        g.rotation = Rotation::new(ids);
        Ok(g)
    });
    match loaded {
        Ok(g) => inst.insert_resource(g),
        Err(e) => tracing::error!("buildbattle init failed: {e}"),
    }
}

pub fn load_arena(content_dir: &Path, arena_id: &str) -> Result<BuildBattleGame, String> {
    let c = BbContent::load_dir(&content_dir.join("buildbattle"))?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    BuildBattleGame::new(c, arena_id, msgs)
}

pub fn install(reg: &mut Registry) {
    matchflow::install(reg);
    reg.hooks.join.on(|inst, ev| {
        if let Some(messages) = inst.resource::<BuildBattleGame>().map(|g| g.messages.clone()) {
            mg::show_list_name(inst, &messages, ev.player);
        }
        admit(inst, ev.player);
    });
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_player_move);
    reg.hooks.block_place.on(on_block_place);
    reg.hooks.block_break.on(on_block_break);
    reg.hooks.interact.on(on_interact);
    reg.hooks.entity_interact.on(on_entity_interact);
    reg.hooks.cushion_place.on(on_cushion_place);
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.chat.on(on_chat);
    reg.hooks.tick.on(on_tick);

    reg.hooks.damage.on(|inst, ev| {
        if inst.resource::<BuildBattleGame>().is_some() {
            ev.cancelled = true;
        }
    });
    reg.hooks.item_drop.on(|_, ev| ev.cancelled = true);
    reg.hooks.explode.on(|_, ev| ev.blocks.clear());
    reg.hooks.player_launch_projectile.on(|inst, ev| {
        if plot_box(inst, ev.player).is_none() {
            ev.cancelled = true;
        }
    });
    reg.hooks.command.on(|inst, ev| {
        let Some((allowed, blocked)) = inst.resource::<BuildBattleGame>().and_then(|g| {
            g.everyone.contains(&ev.player).then(|| {
                (
                    g.settings.commands_allowed_in_game.clone(),
                    g.msg("game.command-blocked", &[]),
                )
            })
        }) else {
            return;
        };
        if !mg::command_allowed(
            inst,
            ev.player,
            &ev.line,
            &allowed,
            &["bb", "buildbattle", "빌드배틀"],
        ) {
            ev.cancelled = true;
            inst.send_message(ev.player, &blocked);
        }
    });

    let t = &mut reg.commands;
    for cmd in ["bb", "buildbattle", "빌드배틀"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
        let leave = t.literal(node, "leave");
        t.executes(leave, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
        let options = t.literal(node, "options");
        t.executes(options, CommandFn(|inst, u, _| menus::options(inst, u)));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
}

// ---- joining and leaving --------------------------------------------------------------------------

fn admit(inst: &mut Instance, player: Uuid) {
    let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| {
        // Between two matches the next arena is not there yet: they take their place with it.
        if g.rotation.due() {
            matchflow::keep(inst, &g.messages, player);
            matchflow::make_ghost(inst, &g.messages, player);
            return;
        }
        let can_play = matches!(g.state, BbMatchState::Waiting | BbMatchState::Starting)
            && g.everyone.len() < g.arena.max_players;
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items.fill(ItemStack::EMPTY);
        }
        if can_play {
            g.everyone.insert(player);
            g.join_order.push(player);
            matchflow::seat(inst, player);
            inst.set_game_mode_of(player, 2);
            let w = &g.arena.waiting;
            inst.teleport(player, [w.x, w.y, w.z], Some((w.yaw, w.pitch)));
            let leave = mg::action_item(inst, "red_bed", 1, "leave", g.msg("item.leave", &[]));
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[8] = leave;
            }
            announce_count(inst, g, player, "game.joined");
            mg::join_sound(inst, player);
        } else {
            let at = g
                .visited_plot(player)
                .or(g.join_order.first().and_then(|u| g.visited_plot(*u)))
                .and_then(|i| g.plots.get(i))
                .map_or([g.arena.waiting.x, g.arena.waiting.y, g.arena.waiting.z], |p| {
                    p.arrival(inst)
                });
            inst.teleport(player, at, None);
            let over = g.state == BbMatchState::Ending;
            matchflow::arrive_late(inst, &g.messages, player, over, &g.msg("game.spectating", &[]));
        }
        refresh_board(inst, g, player);
    });
}

/// "name joined/left (count/max)".
fn announce_count(inst: &Instance, g: &BuildBattleGame, player: Uuid, key: &str) {
    let args = [
        ("name", text(inst.player_name(player).unwrap_or("?"))),
        ("count", text(g.everyone.len())),
        ("max", text(g.arena.max_players)),
    ];
    g.broadcast(inst, &g.msg(key, &args));
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| {
        g.boards.forget(player);
        g.skies.remove(&player);
        if !g.everyone.remove(&player) {
            return;
        }
        g.join_order.retain(|&u| u != player);
        if let Some(p) = g.plot_of.remove(&player).and_then(|i| g.plots.get_mut(i)) {
            p.members.retain(|&u| u != player);
        }
        g.theme_votes.remove(&player);
        g.vote_of.remove(&player);
        g.gtb_guessed.retain(|&u| u != player);
        if let Some(idx) = g.builders.iter().position(|&u| u == player) {
            g.builders.remove(idx);
            if idx < g.round {
                g.round -= 1;
            }
        }
        announce_count(inst, g, player, "game.left");

        if matches!(
            g.state,
            BbMatchState::Waiting | BbMatchState::Starting | BbMatchState::Ending
        ) {
            return;
        }
        let sides = if g.arena.is_gtb() {
            g.everyone.len()
        } else {
            g.plots.iter().filter(|p| !p.members.is_empty()).count()
        };
        if sides < 2 {
            g.broadcast(inst, &g.msg("game.only-you", &[]));
            enter_ending(inst, g);
        } else if g.current_builder == Some(player) {
            if g.state == BbMatchState::GtbBuild {
                g.broadcast(inst, &g.msg("gtb.was", &[("theme", text(g.theme_name()))]));
            }
            g.current_builder = None;
            next_builder(inst, g);
        } else {
            all_guessed(inst, g);
        }
    });
}

// ---- staying in the plot, building ----------------------------------------------------------------

fn on_player_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let Some(g) = inst.resource::<BuildBattleGame>() else {
        return;
    };
    if !g.everyone.contains(&player) {
        return;
    }
    let confined = matches!(
        g.state,
        BbMatchState::ThemeVote | BbMatchState::Build | BbMatchState::GtbBuild
    );
    let floor = g
        .plots
        .iter()
        .map(|p| f64::from(p.min_y))
        .fold(g.arena.waiting.y, f64::min);
    let plot = g.visited_plot(player).and_then(|i| g.plots.get(i));
    match plot {
        Some(plot) if confined && !plot.contains_with_margin(ev.to, PLOT_MARGIN) => {
            let back = (!plot.contains_with_margin(ev.from, PLOT_MARGIN)).then(|| plot.arrival(inst));
            let warning = g.msg("game.stay-in-plot", &[]);
            ev.cancelled = true;
            if let Some(at) = back {
                inst.teleport(player, at, None);
            }
            mg::action_bar(inst, player, &warning);
        }
        // Out of the bottom of the map.
        _ if ev.to[1] < floor - 10.0 => {
            let w = &g.arena.waiting;
            let at = plot.map_or([w.x, w.y, w.z], |p| p.arrival(inst));
            ev.cancelled = true;
            inst.teleport(player, at, None);
        }
        _ => {}
    }
}

/// The player's own plot while they may build on it.
fn plot_box(inst: &Instance, player: Uuid) -> Option<&Plot> {
    let g = inst.resource::<BuildBattleGame>()?;
    g.plots.get(g.builder_plot(player)?)
}

/// Inside the plot and above its floor, which only the options menu changes.
fn can_edit_at(inst: &Instance, player: Uuid, pos: BlockPos) -> bool {
    plot_box(inst, player).is_some_and(|p| p.contains_block(pos) && pos.y > p.min_y)
}

fn refuse_item(inst: &mut Instance, player: Uuid) {
    if let Some(msg) = inst
        .resource::<BuildBattleGame>()
        .map(|g| g.msg("game.blacklisted", &[]))
    {
        mg::action_bar(inst, player, &msg);
    }
}

fn held_name(inst: &Instance, player: Uuid, hand: i32) -> String {
    inst.inventory(player)
        .map(|inv| {
            let stack = if hand == 1 {
                &inv.items[meteus_sim::menu::OFFHAND]
            } else {
                inv.selected_item()
            };
            if stack.is_empty() {
                String::new()
            } else {
                inst.item_table().info(stack.item).name.clone()
            }
        })
        .unwrap_or_default()
}

fn on_block_place(inst: &mut Instance, ev: &mut hk::BlockPlace) {
    if !can_edit_at(inst, ev.player, ev.pos) {
        ev.cancelled = true;
        return;
    }
    let block = inst.block_table().block_of(ev.state).name.clone();
    if inst
        .resource::<BuildBattleGame>()
        .is_some_and(|g| g.is_blacklisted_item(&block))
    {
        ev.cancelled = true;
        refuse_item(inst, ev.player);
        return;
    }
    touch(inst, ev.player);
}

/// Something was built on the player's plot.
fn touch(inst: &mut Instance, player: Uuid) {
    if let Some(g) = inst.resource_mut::<BuildBattleGame>()
        && let Some(plot) = g.builder_plot(player)
    {
        g.plots[plot].touched = true;
    }
}

fn on_block_break(inst: &mut Instance, ev: &mut hk::BlockBreak) {
    if !can_edit_at(inst, ev.player, ev.pos) {
        ev.cancelled = true;
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    if inst.resource::<BuildBattleGame>().is_none() {
        return;
    }
    if let Some(action) = mg::tool_action(inst, ev) {
        ev.cancelled = true;
        match action.as_str() {
            "leave" => mg::send_to_lobby(inst, player),
            "options" => menus::options(inst, player),
            "theme" => menus::theme_vote(inst, player),
            "gtb-theme" => menus::gtb_themes(inst, player),
            "report" => report_build(inst, player),
            other => {
                if let Some(points) = other.strip_prefix("vote:").and_then(|p| p.parse().ok()) {
                    cast_plot_vote(inst, player, points);
                }
            }
        }
        return;
    }
    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) {
        return;
    }
    // Voters, guessers and spectators leave the builds alone.
    if plot_box(inst, player).is_none() {
        ev.cancelled = true;
        return;
    }
    // Nor do builders use anything beyond their own plot, like a neighbour's door.
    if let Some(pos) = ev.pos
        && !plot_box(inst, player)
            .is_some_and(|p| p.contains_block(pos) || p.contains_block(block_side(pos, ev.face)))
    {
        ev.cancelled = true;
        return;
    }
    let held = held_name(inst, player, ev.hand);
    if inst
        .resource::<BuildBattleGame>()
        .is_some_and(|g| g.is_blacklisted_item(&held))
    {
        ev.cancelled = true;
        refuse_item(inst, player);
    } else if held.ends_with("_spawn_egg") {
        ev.cancelled = true;
        if ev.action == hk::InteractAction::RightClickBlock
            && let Some(pos) = ev.pos
        {
            spawn_mob(inst, player, block_side(pos, ev.face), &held);
        }
    } else if held.ends_with("bucket") && ev.action == hk::InteractAction::RightClickAir {
        let empty = held == "minecraft:bucket";
        if let Some((hit, beside)) = inst.look_target(player, empty)
            && !can_edit_at(inst, player, if empty { hit } else { beside })
        {
            ev.cancelled = true;
        }
    }
}

/// The block next to `pos` on that face (down, up, north, south, west, east).
fn block_side(pos: BlockPos, face: u8) -> BlockPos {
    let (dx, dy, dz) = match face {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    };
    BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz)
}

/// Spawn eggs: inside the plot, at most `mobsPerPlot`; the mobs stand still.
fn spawn_mob(inst: &mut Instance, player: Uuid, at: BlockPos, egg: &str) {
    let Some((kind, width, height, health)) = mobs::of_egg(egg) else {
        return;
    };
    if !can_edit_at(inst, player, at) {
        return;
    }
    let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| {
        let limit = g.settings.mobs_per_plot;
        if let Some(plot) = g.builder_plot(player).map(|i| &mut g.plots[i])
            && plot.mobs.len() < limit
        {
            let pos = [f64::from(at.x) + 0.5, f64::from(at.y), f64::from(at.z) + 0.5];
            plot.mobs
                .push(inst.spawn_static_mob(pos, kind, width, height, health));
            plot.touched = true;
        }
    });
}

/// Cushions lie on the builder's own plot (its floor included), at most `cushionsPerPlot`.
fn on_cushion_place(inst: &mut Instance, ev: &mut hk::CushionPlace) {
    let room = plot_box(inst, ev.player).is_some_and(|p| {
        let limit = inst
            .resource::<BuildBattleGame>()
            .map_or(0, |g| g.settings.cushions_per_plot);
        can_edit_at(inst, ev.player, ev.pos)
            && inst
                .cushions()
                .filter(|c| p.contains_with_margin(c.pos, 0.0))
                .count()
                < limit
    });
    if !room {
        ev.cancelled = true;
    }
}

/// Hitting a mob takes it off the player's own plot; the floor villager changes the floor.
fn on_entity_interact(inst: &mut Instance, ev: &mut hk::EntityInteract) {
    // Everybody may sit down on a cushion; only its builder takes it away.
    if let Some(at) = inst.cushion_at(ev.entity_id) {
        ev.cancelled =
            ev.attack && !plot_box(inst, ev.player).is_some_and(|p| p.contains_with_margin(at, 0.0));
        return;
    }
    let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
        return;
    };
    ev.cancelled = true;
    if g.floor_npcs.contains(&ev.entity_id) {
        if !ev.attack && ev.hand == 0 {
            menus::floor_from_hand(inst, ev.player);
        }
    } else if ev.attack
        && let Some(plot) = g.builder_plot(ev.player)
        && let Some(at) = g.plots[plot].mobs.iter().position(|&id| id == ev.entity_id)
    {
        g.plots[plot].mobs.remove(at);
        inst.remove_mob(ev.entity_id);
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    if let Some(action) = mg::clicked_button(inst, ev) {
        ev.cancelled = true;
        menus::click(inst, ev.player, ev.container, &action);
        return;
    }
    if inst
        .resource::<BuildBattleGame>()
        .is_some_and(|g| g.option_plot(ev.player).is_none())
    {
        ev.cancelled = true;
    }
}

// ---- votes and reports ----------------------------------------------------------------------------

fn cast_plot_vote(inst: &mut Instance, player: Uuid, points: i32) {
    let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
        return;
    };
    if g.state != BbMatchState::PlotVote || !g.everyone.contains(&player) {
        return;
    }
    let Some(vp) = g.voting_plot else { return };
    let reply = if g.plots[vp].is_member(player) {
        g.msg("vote.own", &[])
    } else if g.options.votes.iter().any(|v| v.points == points) {
        g.vote_of.insert(player, points);
        let name = g.msg(&format!("vote.item.{points}"), &[]);
        g.msg("vote.cast", &[("vote", Placeholder::Component(name))])
    } else {
        return;
    };
    inst.send_message(player, &reply);
    inst.sound_to(player, "minecraft:entity.cat.purreow", 1.0, 1.0);
}

/// The build being voted on goes to the staff, once per player.
fn report_build(inst: &mut Instance, player: Uuid) {
    let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
        return;
    };
    let Some(vp) = g.voting_plot else { return };
    if !g.everyone.contains(&player) || g.plots[vp].is_member(player) {
        return;
    }
    let first = g.reported.insert((player, vp));
    let reply = g.msg(
        if first {
            "vote.reported"
        } else {
            "vote.reported-already"
        },
        &[],
    );
    if first {
        let reason = format!("빌드 배틀 작품 신고 ({})", g.arena.name);
        for owner in g.plots[vp].members.clone() {
            mg::file_report(inst, player, owner, &reason);
        }
    }
    inst.send_message(player, &reply);
}

// ---- Guess The Build chat ---------------------------------------------------------------------------

fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    let raw = ev.message.trim().to_owned();
    let Some(g) = inst.resource::<BuildBattleGame>() else {
        return;
    };
    let Some(theme) = g
        .active_theme
        .as_ref()
        .filter(|_| g.state == BbMatchState::GtbBuild)
    else {
        return;
    };
    let said = normalize(&raw);
    let answers = [normalize(&theme.ko), normalize(&theme.en)];
    let playing = g.everyone.contains(&player);
    let insider = g.current_builder == Some(player) || g.gtb_guessed.contains(&player);
    if playing && !insider {
        if answers.contains(&said) {
            ev.cancelled = true;
            let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| correct_guess(inst, g, player));
        } else {
            let close = answers
                .iter()
                .any(|a| nearly(&said, a))
                .then(|| g.msg("gtb.close", &[]));
            let hearers = inst.players();
            // Goes the way of team chat: no wait of several seconds between two guesses.
            ev.cancelled = mg::scoped_chat(inst, player, &raw, &Component::text(""), &hearers);
            if let Some(close) = close {
                inst.send_message(player, &close);
            }
        }
        return;
    }
    // The builder and those who know the answer talk among themselves, spectators too; nobody
    // spells the theme out.
    ev.cancelled = true;
    if answers
        .iter()
        .any(|a| said == *a || a.chars().count() > 1 && said.contains(a.as_str()))
    {
        let msg = g.msg("gtb.no-spoil", &[]);
        inst.send_message(player, &msg);
        return;
    }
    let hearers: Vec<Uuid> = inst
        .players()
        .into_iter()
        .filter(|u| {
            if playing {
                g.current_builder == Some(*u) || g.gtb_guessed.contains(u)
            } else {
                !g.everyone.contains(u)
            }
        })
        .collect();
    let scope = if g.gtb_guessed.contains(&player) {
        g.msg("chat.guessed", &[])
    } else {
        Component::text("")
    };
    mg::scoped_chat(inst, player, &raw, &scope, &hearers);
}

/// One letter off a word of at least three.
fn nearly(said: &str, answer: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (said.chars().collect(), answer.chars().collect());
    if b.len() < 3 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let front = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let back = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(a.len().min(b.len()) - front)
        .take_while(|(x, y)| x == y)
        .count();
    a.len().max(b.len()) - front - back == 1
}

fn correct_guess(inst: &mut Instance, g: &mut BuildBattleGame, player: Uuid) {
    let place = g.gtb_guessed.len();
    g.gtb_guessed.push(player);
    let points = g.gtb_difficulty.max(1);
    let bonus = g.settings.guessing_points.get(place).map_or(0, |b| (*b).max(0));
    *g.gtb_points.entry(player).or_default() += points + bonus;
    // The builder earns the theme's points once, for the first who got it.
    if place == 0
        && let Some(b) = g.current_builder
    {
        *g.gtb_points.entry(b).or_default() += points;
    }
    let name = text(inst.player_name(player).unwrap_or("?"));
    g.broadcast(inst, &g.msg("gtb.guessed", &[("name", name)]));
    inst.send_message(player, &g.msg("gtb.plus", &[("points", text(points + bonus))]));
    sound::success(inst, player);
    if g.timer >= 15 {
        g.timer -= g.settings.timers.gtb.shortener;
    }
    all_guessed(inst, g);
}

/// Nobody left to guess: the round ends in a few seconds.
fn all_guessed(inst: &Instance, g: &mut BuildBattleGame) {
    if g.state == BbMatchState::GtbBuild
        && g.gtb_guessed.len() + 1 >= g.everyone.len()
        && g.timer > g.settings.timers.gtb.all_guessed
    {
        g.timer = g.settings.timers.gtb.all_guessed;
        g.broadcast(inst, &g.msg("gtb.all-guessed", &[]));
    }
}

// ---- the clock --------------------------------------------------------------------------------------

fn on_tick(inst: &mut Instance, _ev: &mut hk::Tick) {
    let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| {
        g.ticks += 1;
        if g.ticks
            .is_multiple_of(g.settings.particle_refresh_ticks.max(1) as u64)
        {
            show_particles(inst, g);
        }
        show_skies(inst, g);
        g.tick_accum += 1;
        if g.tick_accum >= 20 {
            g.tick_accum = 0;
            second(inst, g);
        }
    });
    seat_strays(inst);
}

/// Players still here from the last match (their way to the lobby failed) join the next one.
fn seat_strays(inst: &mut Instance) {
    let players = inst.players();
    let ready = inst
        .resource_mut::<BuildBattleGame>()
        .filter(|g| g.state == BbMatchState::Waiting && g.tick_accum == 0)
        .map(|g| {
            let unseated: Vec<Uuid> = players.into_iter().filter(|u| !g.everyone.contains(u)).collect();
            (g.arena.max_players.saturating_sub(g.everyone.len()), unseated)
        });
    let Some((room, unseated)) = ready else { return };
    let ready = inst
        .resource_scope(|inst, g: &mut BuildBattleGame| g.rotation.strays(inst, &unseated, room))
        .unwrap_or_default();
    for u in ready {
        admit(inst, u);
    }
}

/// The seats of those who are away go to others; a builder who is away just loses the plot.
fn idle_second(inst: &mut Instance, g: &BuildBattleGame) {
    let limit = match g.state {
        BbMatchState::Waiting => IDLE_WAITING,
        BbMatchState::Starting => IDLE_STARTING,
        BbMatchState::Build => IDLE_BUILDING,
        _ => return,
    };
    matchflow::idle_second(inst, &g.messages, &g.join_order, limit);
}

/// The last seconds of a phase can be heard.
fn last_seconds(inst: &Instance, g: &BuildBattleGame, from: i32) {
    if (1..=from).contains(&g.timer) {
        for &u in &g.everyone {
            mg::countdown_sound(inst, u, g.timer);
        }
    }
}

fn second(inst: &mut Instance, g: &mut BuildBattleGame) {
    idle_second(inst, g);
    match g.state {
        BbMatchState::Waiting => waiting_second(inst, g),
        BbMatchState::Starting => starting_second(inst, g),
        BbMatchState::ThemeVote => {
            g.timer -= 1;
            last_seconds(inst, g, 3);
            if g.timer <= 0 {
                g.active_theme = Some(resolve_theme_vote(g));
                enter_build(inst, g);
            }
        }
        BbMatchState::Build => {
            g.timer -= 1;
            time_notice(inst, g);
            last_seconds(inst, g, 10);
            if g.timer <= 0 {
                begin_plot_vote(inst, g);
            }
        }
        BbMatchState::PlotVote => {
            g.timer -= 1;
            last_seconds(inst, g, 3);
            if g.timer <= 0 {
                next_plot(inst, g);
            }
        }
        BbMatchState::GtbSelect => {
            g.timer -= 1;
            if g.timer <= 0 {
                choose_gtb_theme(inst, g, 1 + random(3) as i32);
            }
        }
        BbMatchState::GtbBuild => {
            g.timer -= 1;
            time_notice(inst, g);
            gtb_hints(inst, g);
            last_seconds(inst, g, 5);
            let away = g.timer <= g.settings.timers.gtb.build - IDLE_BUILDER
                && g.current_builder
                    .and_then(|b| g.plot_of.get(&b))
                    .is_some_and(|&i| !g.plots[i].touched);
            if away {
                g.broadcast(inst, &g.msg("gtb.builder-away", &[]));
            }
            if away || g.timer <= 0 {
                enter_gtb_delay(inst, g);
            }
        }
        BbMatchState::GtbDelay => {
            g.timer -= 1;
            if g.timer <= 0 {
                g.round += 1;
                next_builder(inst, g);
            }
        }
        BbMatchState::Ending => {
            g.timer -= 1;
            matchflow::ending_second(inst, &g.messages, g.timer);
            if g.settings.fireworks && g.timer % 2 == 0 {
                for u in g.winners.clone() {
                    mg::victory_firework(inst, u);
                }
            }
            if g.timer <= 0 {
                reset_match(inst, g);
            }
        }
    }
    for u in inst.players() {
        refresh_board(inst, g, u);
    }
    refresh_bar(inst, g);
}

fn waiting_second(inst: &mut Instance, g: &mut BuildBattleGame) {
    if let Some(id) = g.rotation.next_arena(inst)
        && let Some(next) = g.arenas.get(&id).cloned()
    {
        match inst.use_map(&next.world) {
            Ok(()) => g.set_arena(next),
            Err(e) => tracing::error!("buildbattle arena {id}: {e}"),
        }
    }
    if g.everyone.len() >= g.arena.min_players {
        g.state = BbMatchState::Starting;
        g.timer = g.lobby_time();
        g.broadcast(inst, &g.msg("game.enough", &[]));
    } else if !g.everyone.is_empty() {
        g.waiting_notice -= 1;
        if g.waiting_notice <= 0 {
            g.waiting_notice = WAITING_NOTICE;
            g.broadcast(
                inst,
                &g.msg("game.waiting", &[("min", text(g.arena.min_players))]),
            );
        }
    }
}

fn starting_second(inst: &mut Instance, g: &mut BuildBattleGame) {
    if g.everyone.len() < g.arena.min_players {
        g.state = BbMatchState::Waiting;
        g.waiting_notice = 0;
        return;
    }
    g.timer -= 1;
    if (1..=5).contains(&g.timer) {
        for &u in &g.everyone {
            mg::countdown(inst, &g.messages, u, g.timer, &Component::text(""));
        }
    }
    if g.timer <= 0 {
        start_match(inst, g);
    }
}

fn time_notice(inst: &Instance, g: &BuildBattleGame) {
    if g.timer > 0 && g.settings.build_time_notices.contains(&g.timer) {
        g.broadcast(
            inst,
            &g.msg("game.time-left", &[("time", text(mg::clock(g.timer)))]),
        );
    }
}

fn start_match(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.match_id = Uuid::new_v4();
    g.started_at_ms = now_ms();
    if g.arena.is_gtb() {
        g.gtb_points = g.everyone.iter().map(|&u| (u, 0)).collect();
        g.builders = g.join_order.clone();
        g.round = 0;
        next_builder(inst, g);
        return;
    }
    assign_plots(inst, g);
    let mut pool = g.theme_pool(&platform_ui::display::seoul_date_string(now_ms()));
    g.theme_choices.clear();
    while !pool.is_empty() && g.theme_choices.len() < THEMES_OFFERED {
        g.theme_choices.push(pool.swap_remove(random(pool.len())));
    }
    g.state = BbMatchState::ThemeVote;
    g.timer = g.classic_timers().theme_vote;
    let vote = mg::action_item(inst, "paper", 1, "theme", g.msg("item.theme-vote", &[]));
    let options = options_item(inst, g);
    for u in g.join_order.clone() {
        visit(inst, g, u, 1);
        if let Some(inv) = inst.inventory_mut(u) {
            inv.items[4] = vote.clone();
            inv.items[8] = options.clone();
        }
        menus::show_theme_vote(inst, g, u);
    }
}

fn options_item(inst: &Instance, g: &BuildBattleGame) -> ItemStack {
    mg::action_item(inst, "nether_star", 1, "options", g.msg("item.options", &[]))
}

/// To the plot the player should be at, with an empty inventory, flying.
fn visit(inst: &mut Instance, g: &BuildBattleGame, player: Uuid, game_mode: u8) {
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
    fly(inst, player, game_mode);
    if let Some(at) = g.visited_plot(player).map(|i| g.plots[i].arrival(inst)) {
        inst.teleport(player, at, None);
    }
}

fn fly(inst: &mut Instance, player: Uuid, game_mode: u8) {
    inst.set_game_mode_of(player, game_mode);
    inst.set_allow_flight(player, true);
    inst.set_flying(player, true);
}

/// One plot each in join order; in teams two per plot, party members together.
fn assign_plots(inst: &Instance, g: &mut BuildBattleGame) {
    let team_size = g.arena.team_size();
    let mut order: Vec<Uuid> = Vec::with_capacity(g.join_order.len());
    if team_size > 1 {
        // Parties first: a pair must not be split over two plots.
        let mut alone = Vec::new();
        for &u in &g.join_order {
            if order.contains(&u) {
                continue;
            }
            let friend = mg::party_members(inst, u)
                .into_iter()
                .find(|m| *m != u && g.join_order.contains(m) && !order.contains(m));
            match friend {
                Some(m) => order.extend([u, m]),
                None => alone.push(u),
            }
        }
        alone.retain(|u| !order.contains(u));
        order.append(&mut alone);
    } else {
        order.clone_from(&g.join_order);
    }
    for (i, chunk) in order.chunks(team_size).enumerate() {
        let Some(plot) = g.plots.get_mut(i) else { break };
        plot.members = chunk.to_vec();
        g.plot_of.extend(chunk.iter().map(|&u| (u, i)));
    }
}

// ---- solo and teams: theme, build, votes --------------------------------------------------------------

/// Most votes; a tie is drawn by lot.
fn resolve_theme_vote(g: &BuildBattleGame) -> ThemeDef {
    let votes: Vec<usize> = (0..g.theme_choices.len())
        .map(|i| g.theme_votes.values().filter(|&&v| v == i).count())
        .collect();
    let most = votes.iter().max().copied().unwrap_or(0);
    let best: Vec<usize> = (0..votes.len()).filter(|&i| votes[i] == most).collect();
    if best.is_empty() {
        return ThemeDef {
            ko: "집".into(),
            en: "House".into(),
        };
    }
    g.theme_choices[best[random(best.len())]].clone()
}

fn enter_build(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::Build;
    g.timer = g.classic_timers().build;
    let theme = [("theme", text(g.theme_name()))];
    let title = g.msg("title.theme", &theme);
    let sub = g.msg("title.theme-sub", &[]);
    let started = g.msg("game.started", &theme);
    let options = options_item(inst, g);
    for u in g.join_order.clone() {
        close_menu(inst, u);
        visit(inst, g, u, 1);
        if let Some(inv) = inst.inventory_mut(u) {
            inv.items[8] = options.clone();
        }
        mg::title(inst, u, &title, &sub, (10, 70, 20));
        inst.send_message(u, &started);
        mg::start_sound(inst, u);
    }
    g.floor_npcs = g
        .arena
        .floor_npcs
        .iter()
        .map(|n| inst.spawn_static_mob([n.x, n.y, n.z], "minecraft:villager", 0.6, 1.95, 20.0))
        .collect();
}

fn close_menu(inst: &mut Instance, player: Uuid) {
    if let Some(id) = inst.menu_id(player).filter(|&id| id != 0) {
        inst.close_display(player, id);
    }
}

fn begin_plot_vote(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::PlotVote;
    // An empty plot is no build to judge, unless nobody built anything.
    let (built, empty): (Vec<&Plot>, Vec<&Plot>) = g
        .plots
        .iter()
        .filter(|p| !p.members.is_empty())
        .partition(|p| p.touched);
    let skipped = if built.is_empty() { &built } else { &empty };
    let skipped: Vec<String> = skipped.iter().map(|p| plot_names(inst, p)).collect();
    let visited = if built.is_empty() { empty } else { built };
    g.vote_queue = visited.iter().map(|p| p.index).collect();
    g.voting_plot = None;
    let mut items: Vec<(usize, ItemStack)> = g
        .options
        .votes
        .iter()
        .take(8)
        .enumerate()
        .map(|(i, v)| {
            let name = g.msg(&format!("vote.item.{}", v.points), &[]);
            (
                i,
                mg::action_item(inst, &v.icon, 1, &format!("vote:{}", v.points), name),
            )
        })
        .collect();
    let report = g.msg("vote.report", &[]);
    items.push((8, mg::action_item(inst, "book", 1, "report", report)));
    for u in g.join_order.clone() {
        close_menu(inst, u);
        visit(inst, g, u, 2);
        if let Some(inv) = inst.inventory_mut(u) {
            for (slot, stack) in &items {
                inv.items[*slot] = stack.clone();
            }
        }
    }
    g.broadcast(inst, &g.msg("game.build-over", &[]));
    if !skipped.is_empty() {
        let names = text(skipped.join(", "));
        g.broadcast(inst, &g.msg("vote.skipped", &[("names", names)]));
    }
    next_plot(inst, g);
}

fn plot_names(inst: &Instance, plot: &Plot) -> String {
    let names: Vec<&str> = plot
        .members
        .iter()
        .map(|&u| inst.player_name(u).unwrap_or("?"))
        .collect();
    names.join(", ")
}

/// The visited plot gets every present voter's points; then the next plot, or the results.
fn next_plot(inst: &mut Instance, g: &mut BuildBattleGame) {
    if let Some(vp) = g.voting_plot.take() {
        let total: i32 = g
            .everyone
            .iter()
            .filter(|&&u| !g.plots[vp].is_member(u))
            .map(|u| g.vote_of.get(u).copied().unwrap_or(DEFAULT_VOTE))
            .sum();
        g.plots[vp].points += total;
        g.vote_of.clear();
        if !g.plots[vp].members.is_empty() {
            let names = text(plot_names(inst, &g.plots[vp]));
            g.broadcast(inst, &g.msg("vote.was", &[("names", names)]));
        }
    }
    // A plot whose builders are gone is not worth a visit.
    let plots = &g.plots;
    g.vote_queue.retain(|&i| !plots[i].members.is_empty());
    if g.vote_queue.is_empty() {
        classic_results(inst, g);
        return;
    }
    let next = g.vote_queue.remove(0);
    g.voting_plot = Some(next);
    g.timer = g.classic_timers().plot_vote;
    let at = g.plots[next].arrival(inst);
    let (title, sub) = (g.msg("title.vote", &[]), g.msg("title.vote-sub", &[]));
    for u in inst.players() {
        inst.teleport(u, at, None);
        if g.everyone.contains(&u) {
            mg::title(inst, u, &title, &sub, (10, 40, 10));
        }
    }
    g.broadcast(inst, &g.msg("vote.next", &[]));
}

/// 1 for the most points; equal points share a place.
fn places(points: &[i32]) -> Vec<i32> {
    points
        .iter()
        .map(|p| 1 + points.iter().filter(|q| *q > p).count() as i32)
        .collect()
}

fn classic_results(inst: &mut Instance, g: &mut BuildBattleGame) {
    let mut ranked: Vec<usize> = g
        .plots
        .iter()
        .filter(|p| !p.members.is_empty())
        .map(|p| p.index)
        .collect();
    ranked.sort_by_key(|&i| std::cmp::Reverse(g.plots[i].points));
    let points: Vec<i32> = ranked.iter().map(|&i| g.plots[i].points).collect();
    let place = places(&points);
    let head = vec![
        g.msg("board.title", &[]),
        g.msg("results.theme", &[("theme", text(g.theme_name()))]),
    ];
    let standings = ranked
        .iter()
        .map(|&i| {
            standing(
                g.plots[i].members.clone(),
                plot_names(inst, &g.plots[i]),
                g.plots[i].points,
            )
        })
        .collect();
    MatchResult { head, standings }.send(inst, &g.messages);
    let winners: Vec<String> = ranked
        .iter()
        .zip(&place)
        .filter(|(_, p)| **p == 1)
        .map(|(&i, _)| plot_names(inst, &g.plots[i]))
        .collect();
    let title = g.msg("title.winner", &[("names", text(winners.join(", ")))]);
    let sub = g.msg(
        "title.winner-sub",
        &[("points", text(points.first().copied().unwrap_or(0)))],
    );
    let at = ranked.first().map(|&i| g.plots[i].arrival(inst));
    for (n, &i) in ranked.iter().enumerate() {
        for u in g.plots[i].members.clone() {
            if let Some(at) = at {
                inst.teleport(u, at, None);
            }
            finish(inst, g, u, place[n] == 1);
            mg::title(inst, u, &title, &sub, (6, 60, 14));
        }
    }
    let sides = ranked
        .iter()
        .enumerate()
        .map(|(n, &i)| SideResult {
            team: i.to_string(),
            placement: place[n],
            members: g.plots[i]
                .members
                .iter()
                .map(|&u| member_result(u, place[n] == 1, points[n]))
                .collect(),
        })
        .collect();
    g.ranked_plots = ranked;
    record(inst, g, sides);
    enter_ending(inst, g);
}

fn standing(ids: Vec<Uuid>, name: String, points: i32) -> Standing {
    Standing {
        ids,
        name,
        key: vec![i64::from(points)],
        values: vec![format!("{points}점")],
    }
}

fn finish(inst: &mut Instance, g: &mut BuildBattleGame, player: Uuid, won: bool) {
    let how = if won { Finish::Victory } else { Finish::Defeat };
    mg::finish_effect(inst, &g.messages, player, how, "");
    if won {
        g.winners.push(player);
        cosmetics::on_win(inst, &[player]);
    }
}

fn member_result(uuid: Uuid, won: bool, points: i32) -> MemberResult {
    MemberResult {
        uuid,
        won,
        coins: 0,
        counters: vec![
            ("games", CounterOp::Add, 1),
            (if won { "wins" } else { "losses" }, CounterOp::Add, 1),
            ("points", CounterOp::Add, i64::from(points)),
            ("highest_points", CounterOp::Max, i64::from(points)),
        ],
    }
}

fn record(inst: &Instance, g: &BuildBattleGame, sides: Vec<SideResult>) {
    let theme = g.active_theme.as_ref().map_or("", |t| t.en.as_str());
    mg::record_outcome(
        inst,
        &Outcome {
            match_id: g.match_id,
            game: "buildbattle",
            mode: format!("buildbattle:{}", g.arena.kind),
            map: g.arena.id.clone(),
            started_at_ms: g.started_at_ms,
            data: serde_json::json!({ "arena": g.arena.id, "theme": theme }),
            sides,
        },
    );
}

// ---- Guess The Build ------------------------------------------------------------------------------------

/// The round of `builders[round]`, or the results after the last one.
fn next_builder(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.gtb_guessed.clear();
    g.revealed.clear();
    g.length_told = false;
    let Some(builder) = g.builders.get(g.round).copied() else {
        gtb_results(inst, g);
        return;
    };
    // The plots are used in turn; one that was built on is cleared first.
    let used = g.rounds_begun;
    g.rounds_begun += 1;
    let idx = used % g.plots.len();
    if used >= g.plots.len() {
        let floor = g.settings.default_floor.clone();
        g.plots[idx].reset(inst, &floor);
    }
    for p in &mut g.plots {
        p.members.clear();
    }
    g.plots[idx].members.push(builder);
    g.plot_of.clear();
    g.plot_of.insert(builder, idx);
    g.current_builder = Some(builder);
    g.active_theme = None;
    g.offered = (1..=3)
        .filter_map(|d| {
            let pool = g.themes.gtb.of(d);
            (!pool.is_empty()).then(|| pool[random(pool.len())].clone())
        })
        .collect();
    g.state = BbMatchState::GtbSelect;
    g.timer = g.settings.timers.gtb.theme_select;

    let name = text(inst.player_name(builder).unwrap_or("?"));
    let selecting = g.msg("gtb.selecting", &[("name", name)]);
    let choose = mg::action_item(inst, "paper", 1, "gtb-theme", g.msg("menu.gtb.title", &[]));
    for u in g.join_order.clone() {
        close_menu(inst, u);
        visit(inst, g, u, 2);
        if u != builder {
            mg::title(inst, u, &Component::text(""), &selecting, (10, 60, 10));
        }
    }
    if let Some(inv) = inst.inventory_mut(builder) {
        inv.items[4] = choose;
    }
    menus::show_gtb_themes(inst, g, builder);
}

/// The builder's choice, or one drawn by lot when the time ran out.
fn choose_gtb_theme(inst: &mut Instance, g: &mut BuildBattleGame, difficulty: i32) {
    let Some(builder) = g.current_builder.filter(|_| g.state == BbMatchState::GtbSelect) else {
        return;
    };
    let difficulty = difficulty.clamp(1, 3);
    g.gtb_difficulty = difficulty;
    g.active_theme = Some(
        g.offered
            .get(difficulty as usize - 1)
            .cloned()
            .unwrap_or_else(|| ThemeDef {
                ko: "집".into(),
                en: "House".into(),
            }),
    );
    g.state = BbMatchState::GtbBuild;
    g.timer = g.settings.timers.gtb.build;
    close_menu(inst, builder);
    fly(inst, builder, 1);
    let options = options_item(inst, g);
    if let Some(inv) = inst.inventory_mut(builder) {
        inv.items[4] = ItemStack::EMPTY;
        inv.items[8] = options;
    }
    let yours = g.msg(
        "gtb.your-theme-chat",
        &[("theme", text(g.theme_name())), ("points", text(difficulty))],
    );
    inst.send_message(builder, &yours);
    let start = g.msg("gtb.start-guessing", &[]);
    let round = g.msg(
        "gtb.round",
        &[("round", text(g.round + 1)), ("rounds", text(g.builders.len()))],
    );
    for &u in &g.everyone {
        if u != builder {
            mg::title(inst, u, &start, &Component::text(""), (10, 40, 10));
        }
        inst.send_message(u, &round);
    }
    gtb_hints(inst, g);
}

/// The builder and those who guessed see the theme above the hotbar, the others its length from
/// 90 seconds on and a letter more every ten seconds from 70 (two always stay hidden). Right
/// answers shorten the round, so a hint is due once its second is reached or passed.
fn gtb_hints(inst: &mut Instance, g: &mut BuildBattleGame) {
    let theme = g.theme_name();
    let letters: Vec<char> = theme.chars().collect();
    let guessing = g.gtb_guessed.len() + 1 < g.everyone.len();
    if g.timer <= 90 && guessing && !g.length_told {
        g.length_told = true;
        let n = letters.iter().filter(|c| !c.is_whitespace()).count();
        g.broadcast(inst, &g.msg("gtb.length", &[("n", text(n))]));
    }
    let due = if g.timer <= 70 { (70 - g.timer) / 10 + 1 } else { 0 };
    while (g.revealed.len() as i32) < due {
        let hidden: Vec<usize> = (0..letters.len())
            .filter(|i| !letters[*i].is_whitespace() && !g.revealed.contains(i))
            .collect();
        if hidden.len() <= 2 {
            break;
        }
        g.revealed.insert(hidden[random(hidden.len())]);
    }
    let mask: Vec<String> = letters
        .iter()
        .enumerate()
        .map(|(i, c)| match c {
            c if c.is_whitespace() => " ".into(),
            c if g.revealed.contains(&i) => c.to_string(),
            _ => "_".into(),
        })
        .collect();
    let mask = Component::text(mask.join(" "));
    let known = g.msg("gtb.your-theme", &[("theme", text(&theme))]);
    for &u in &g.everyone {
        if g.current_builder == Some(u) || g.gtb_guessed.contains(&u) {
            mg::action_bar(inst, u, &known);
        } else if g.timer <= 90 {
            mg::action_bar(inst, u, &mask);
        }
    }
}

fn enter_gtb_delay(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::GtbDelay;
    g.timer = g.settings.timers.gtb.delay.max(1);
    if let Some(b) = g.current_builder {
        close_menu(inst, b);
        fly(inst, b, 2);
        if let Some(inv) = inst.inventory_mut(b) {
            inv.items.fill(ItemStack::EMPTY);
        }
    }
    let theme = [("theme", text(g.theme_name()))];
    g.broadcast(inst, &g.msg("gtb.was", &theme));
    let (title, sub) = (g.msg("gtb.was-title", &[]), g.msg("gtb.was-sub", &theme));
    for &u in &g.everyone {
        mg::title(inst, u, &title, &sub, (10, 60, 10));
    }
}

fn gtb_results(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.current_builder = None;
    let ranking = g.gtb_ranking();
    // Whoever left ranks below everyone who stayed.
    let scores: Vec<i32> = ranking
        .iter()
        .map(|&(u, p)| if g.everyone.contains(&u) { p } else { p - 1_000_000 })
        .collect();
    let place = places(&scores);
    let head = vec![
        g.msg("board.title", &[]),
        g.msg("results.gtb", &[("rounds", text(g.rounds_begun))]),
    ];
    let standings = ranking
        .iter()
        .filter(|(u, _)| g.everyone.contains(u))
        .map(|&(u, points)| standing(vec![u], mg::name_of(inst, u), points))
        .collect();
    MatchResult { head, standings }.send(inst, &g.messages);
    let mut sides = Vec::new();
    for (n, &(u, points)) in ranking.iter().enumerate() {
        let won = place[n] == 1;
        if g.everyone.contains(&u) {
            finish(inst, g, u, won);
        }
        sides.push(SideResult {
            team: "-".into(),
            placement: place[n],
            members: vec![member_result(u, won, points)],
        });
    }
    record(inst, g, sides);
    enter_ending(inst, g);
}

// ---- the end, what players see ----------------------------------------------------------------------------

fn enter_ending(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::Ending;
    g.current_builder = None;
    g.voting_plot = None;
    g.timer = if g.arena.is_gtb() {
        g.settings.gtb_end_time
    } else {
        g.settings.end_time
    }
    .max(1);
    matchflow::finish(inst, &g.messages);
}

fn reset_match(inst: &mut Instance, g: &mut BuildBattleGame) {
    matchflow::go_home(inst);
    if g.rotation.active() {
        inst.reset_sections_to_template();
        inst.clear_all_entities();
        g.set_arena(g.arena.clone());
    } else {
        inst.clear_all_entities();
        let default_floor = g.settings.default_floor.clone();
        for plot in &mut g.plots {
            plot.reset(inst, &default_floor);
            plot.members.clear();
        }
    }
    g.state = BbMatchState::Waiting;
    g.timer = 0;
    g.everyone.clear();
    g.join_order.clear();
    g.plot_of.clear();
    g.theme_choices.clear();
    g.theme_votes.clear();
    g.active_theme = None;
    g.vote_queue.clear();
    g.voting_plot = None;
    g.vote_of.clear();
    g.reported.clear();
    g.ranked_plots.clear();
    g.gtb_points.clear();
    g.builders.clear();
    g.round = 0;
    g.rounds_begun = 0;
    g.current_builder = None;
    g.offered.clear();
    g.gtb_difficulty = 1;
    g.gtb_guessed.clear();
    g.revealed.clear();
    g.floor_npcs.clear();
    g.winners.clear();
    g.waiting_notice = 0;
    g.tick_accum = 0;
    g.rotation.match_over();
}

fn show_particles(inst: &Instance, g: &BuildBattleGame) {
    if matches!(g.state, BbMatchState::Waiting | BbMatchState::Starting) {
        return;
    }
    let count = g.settings.particle_amount as i32;
    for p in g.plots.iter().flat_map(|p| &p.particles) {
        inst.spawn_particle(p.pos, &p.particle, [0.5; 3], 0.0, count, false);
    }
}

/// Everyone sees the time and weather of the plot they are at. The world's time goes out every
/// second just before this hook, so a plot's own is repeated.
fn show_skies(inst: &Instance, g: &mut BuildBattleGame) {
    let repeat = inst.ticks().is_multiple_of(20);
    let leader = g.join_order.first().copied();
    for u in inst.players() {
        let at = g.visited_plot(u).or(leader
            .filter(|_| !g.everyone.contains(&u))
            .and_then(|l| g.visited_plot(l)));
        let want = at.map_or((PlotTime::World, PlotWeather::Clear), |i| {
            (g.plots[i].time, g.plots[i].weather)
        });
        let have = g
            .skies
            .get(&u)
            .copied()
            .unwrap_or((PlotTime::World, PlotWeather::Clear));
        if want.0 != PlotTime::World && (repeat || want.0 != have.0) {
            inst.send_packet_to(
                u,
                &SetTime {
                    game_time: inst.ticks() as i64,
                    day_time: want.0.ticks(),
                    tick_day_time: false,
                },
            );
        } else if want.0 != have.0 {
            inst.send_packet_to(
                u,
                &SetTime {
                    game_time: inst.ticks() as i64,
                    day_time: inst.day_time(),
                    tick_day_time: false,
                },
            );
        }
        if want.1 != have.1 {
            let rain = want.1 == PlotWeather::Rain;
            let (event, level) = if rain { (1, 1.0) } else { (2, 0.0) };
            inst.send_packet_to(u, &GameEvent { event, param: 0.0 });
            inst.send_packet_to(
                u,
                &GameEvent {
                    event: 7,
                    param: level,
                },
            );
        }
        if want != have {
            g.skies.insert(u, want);
        }
    }
}

fn refresh_bar(inst: &mut Instance, g: &BuildBattleGame) {
    let seconds = [("seconds", text(g.timer.max(0)))];
    let part = |of: i32| (g.timer as f32 / of.max(1) as f32).clamp(0.0, 1.0);
    let timed = |key: &str, name: &str, value: String| {
        g.msg(key, &[(name, text(value)), ("time", text(mg::clock(g.timer)))])
    };
    let (name, progress) = match g.state {
        BbMatchState::Waiting => (g.msg("bar.waiting", &[]), 1.0),
        BbMatchState::Starting => (g.msg("bar.starting", &seconds), part(g.lobby_time())),
        BbMatchState::ThemeVote => (
            g.msg("bar.theme-vote", &seconds),
            part(g.classic_timers().theme_vote),
        ),
        BbMatchState::Build => (
            timed("bar.build", "theme", g.theme_name()),
            part(g.classic_timers().build),
        ),
        BbMatchState::PlotVote => (g.msg("bar.vote", &seconds), part(g.classic_timers().plot_vote)),
        BbMatchState::GtbSelect => (
            g.msg("bar.gtb-select", &seconds),
            part(g.settings.timers.gtb.theme_select),
        ),
        BbMatchState::GtbDelay => (
            timed("bar.gtb-delay", "theme", g.theme_name()),
            part(g.settings.timers.gtb.delay),
        ),
        BbMatchState::GtbBuild => (
            timed("bar.gtb-build", "name", builder_name(inst, g)),
            part(g.settings.timers.gtb.build),
        ),
        BbMatchState::Ending => (g.msg("bar.ended", &[]), 1.0),
    };
    for u in inst.players() {
        if let Some(mut hud) = inst.hud(u) {
            hud.boss_bar(BAR_ID, &name, progress, 4, 0);
        }
    }
}

fn builder_name(inst: &Instance, g: &BuildBattleGame) -> String {
    g.current_builder
        .and_then(|b| inst.player_name(b))
        .unwrap_or("-")
        .to_owned()
}

/// The best five and the viewer's own place.
fn gtb_rows(inst: &Instance, g: &BuildBattleGame, viewer: Uuid) -> Vec<Component> {
    let ranking: Vec<(Uuid, i32)> = g
        .gtb_ranking()
        .into_iter()
        .filter(|(u, _)| g.everyone.contains(u))
        .collect();
    let points: Vec<i32> = ranking.iter().map(|r| r.1).collect();
    let rows: Vec<Row> = ranking
        .iter()
        .zip(table::places(&points))
        .enumerate()
        .filter(|(i, ((u, _), _))| *i < 5 || *u == viewer)
        .map(|(_, (&(u, points), place))| {
            Row::new(place, mg::name_of(inst, u))
                .value(&g.messages, format!("{points}점"))
                .mine(u == viewer)
        })
        .collect();
    table::ranking(&g.messages, &rows, platform_ui::display::SIDEBAR_WIDTH)
}

/// `BbBoard`.
fn refresh_board(inst: &mut Instance, g: &mut BuildBattleGame, player: Uuid) {
    let blank = || Component::text("");
    let players = g.msg(
        "board.players",
        &[
            ("count", text(g.everyone.len())),
            ("max", text(g.arena.max_players)),
        ],
    );
    let seconds = [("seconds", text(g.timer.max(0)))];
    let theme = g.msg("board.theme", &[("theme", text(g.theme_name()))]);
    let time = g.msg("board.time", &[("time", text(mg::clock(g.timer)))]);
    let mode = g.msg(&format!("mode.{}", g.arena.kind), &[]);
    let mut lines = vec![g.msg("board.mode", &[("mode", Placeholder::Component(mode))])];
    match g.state {
        BbMatchState::Waiting | BbMatchState::Starting => {
            lines.push(players);
            lines.push(g.msg("board.min-players", &[("n", text(g.arena.min_players))]));
            if g.state == BbMatchState::Starting {
                lines.push(g.msg("board.starting", &seconds));
            }
        }
        BbMatchState::ThemeVote => lines.push(g.msg("board.theme-vote", &seconds)),
        BbMatchState::Build => lines.extend([theme, time, players]),
        BbMatchState::PlotVote => lines.extend([theme, g.msg("board.voting", &seconds)]),
        BbMatchState::GtbSelect | BbMatchState::GtbBuild | BbMatchState::GtbDelay => {
            lines.push(g.msg(
                "board.round",
                &[
                    ("round", text((g.round + 1).min(g.builders.len()))),
                    ("rounds", text(g.builders.len())),
                ],
            ));
            lines.push(g.msg("board.builder", &[("name", text(builder_name(inst, g)))]));
            if g.state == BbMatchState::GtbBuild {
                lines.push(time);
            }
            lines.push(blank());
            lines.extend(gtb_rows(inst, g, player));
        }
        BbMatchState::Ending => lines.push(g.msg("board.ended", &[])),
    }
    let title = g.msg("board.title", &[]);
    g.boards.show(inst, &g.messages, player, &title, lines);
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<BuildBattleGame>().map_or_else(
        || Component::text("BuildBattle"),
        |g| {
            Component::text(format!(
                "[빌드 배틀] {} ({}, 참여자 {}명)",
                g.arena.name,
                match g.state {
                    BbMatchState::Waiting => "대기 중",
                    BbMatchState::Starting => "곧 시작",
                    BbMatchState::Ending => "종료",
                    _ => "진행 중",
                },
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

    /// The tests that bring their own small arena.
    fn bare_setup() -> Setup {
        Setup {
            init: |_| {},
            ..setup()
        }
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

    /// The sidebar in each phase, inside the frame every sidebar has.
    #[test]
    fn golden_sidebars() {
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let game = load_arena(&content, "duo1").unwrap();
        let tpl = sim_ctx().maps.template("lobby2").unwrap();
        let s = bare_setup();
        let mut inst = Instance::new(sim_ctx(), "buildbattle-team", tpl, ([0.5, 70.0, 0.5], 0.0), &s);
        inst.insert_resource(game);
        let p = Uuid::from_u128(1);
        attach(&mut inst, p, "Hero");
        let mut board = |change: fn(&mut BuildBattleGame, Uuid)| {
            inst.resource_scope(|inst, g: &mut BuildBattleGame| {
                change(g, p);
                refresh_board(inst, g, p);
                let lines = g.boards.written(p);
                println!("{}\n", lines.join("\n"));
                lines
            })
            .unwrap()
        };
        assert_eq!(
            board(|_, _| {}),
            [
                "빌드 배틀",
                "<white> ",
                "<white>모드 : <yellow>듀오",
                "<white>인원 : <green>1<gray>/24명",
                "<white>최소 인원 : <yellow>4",
                "<white> ",
                "<gray>오늘 <dark_gray>빌드 배틀 듀오",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
        assert_eq!(
            board(|g, _| {
                g.state = BbMatchState::Build;
                g.timer = 125;
            }),
            [
                "빌드 배틀",
                "<white> ",
                "<white>모드 : <yellow>듀오",
                "<white>주제 : ",
                "<white>남은 시간 : <green>2:05",
                "<white>인원 : <green>1<gray>/24명",
                "<white> ",
                "<gray>오늘 <dark_gray>빌드 배틀 듀오",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
    }

    #[test]
    fn loads_15_buildbattle_arenas_themes_and_options() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/buildbattle");
        let c = BbContent::load_dir(&dir).expect("load buildbattle");
        assert_eq!(c.arenas.len(), 15);
        assert!(!c.themes.classic.is_empty());
        assert!(!c.themes.gtb.easy.is_empty());
        assert!(!c.options.biomes.is_empty());
        assert!(!c.options.particles.is_empty());
        assert!(!c.options.votes.is_empty());
        // Biomes and particles exist, and every client has something to show for the particles.
        for b in &c.options.biomes {
            let name = format!("minecraft:{}", b.biome.to_ascii_lowercase());
            assert!(sim_ctx().maps.biome_id(&name).is_some(), "{name}");
        }
        for p in &c.options.particles {
            let name = format!("minecraft:{}", p.particle.to_ascii_lowercase());
            for v in mc_proto::ProtocolVersion::ALL {
                assert!(
                    sim_ctx().globals.ids[&v].particles.contains_key(&name),
                    "{name} {v:?}"
                );
            }
        }
    }

    #[test]
    fn buildbattle_classic_voting_floor_and_gtb_guess() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        // Override arena plots into local coords around chunk (0, 0) so BlockPos edits stay in loaded chunks.
        let mut game = load_arena(&root.join("content"), "duo1").unwrap();
        game.arena.kind = "solo".into();
        game.arena.plots = vec![[[0, 64, 0], [8, 80, 8]], [[20, 64, 0], [28, 80, 8]]];
        game.plots = game
            .arena
            .plots
            .iter()
            .enumerate()
            .map(|(i, c)| Plot::from_corners(i, c, &game.settings.default_floor))
            .collect();

        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-bb".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=2)
                    .flat_map(|x| {
                        (-1..=2).map(move |z| {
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
        let s = bare_setup();
        // Verify static blocks (no scheduled liquid ticks).
        assert!(!s.profile.scheduled_ticks);

        let mut inst = Instance::new(sim_ctx(), "bb-1", tpl, ([4.0, 65.0, 4.0], 0.0), &s);
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        attach(&mut inst, p1, "Builder1");
        attach(&mut inst, p2, "Builder2");

        inst.resource_scope(|inst, g: &mut BuildBattleGame| {
            g.start_classic_build_for_test(
                inst,
                ThemeDef {
                    ko: "사과".into(),
                    en: "Apple".into(),
                },
            );
        });

        // Placing stone inside own plot succeeds; water (blacklisted) or outside plot fails.
        let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
        let water = inst.block_table().state("minecraft:water", &[]).unwrap();
        let mut good = hk::BlockPlace {
            player: p1,
            pos: BlockPos::new(2, 66, 2),
            state: stone,
            against: BlockPos::new(2, 65, 2),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut good);
        assert!(!good.cancelled);

        let mut bad_outside = hk::BlockPlace {
            player: p1,
            pos: BlockPos::new(22, 66, 2),
            state: stone,
            against: BlockPos::new(22, 65, 2),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut bad_outside);
        assert!(bad_outside.cancelled);

        let mut bad_water = hk::BlockPlace {
            player: p1,
            pos: BlockPos::new(3, 66, 3),
            state: water,
            against: BlockPos::new(3, 65, 3),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut bad_water);
        assert!(bad_water.cancelled);

        // Floor change updates plot 0 base layer (min_y = 64).
        inst.resource_scope(|inst, g: &mut BuildBattleGame| {
            assert!(g.plots[0].set_floor(inst, "QUARTZ_BLOCK"));
            g.plots[1].touched = true;
        });
        assert_eq!(
            inst.block_table().blocks
                [inst.block_table().info(inst.block(BlockPos::new(4, 64, 4))).block as usize]
                .name,
            "minecraft:quartz_block"
        );

        // Voting: p2 votes 6 for plot 0; plot 1 gets default 3 from p1.
        inst.resource_scope(|inst, g: &mut BuildBattleGame| g.begin_plot_vote_for_test(inst));
        // The report item is in slot 8. A build is reported by others, once each.
        for player in [p1, p2, p2] {
            assert_eq!(
                mg::item_action(&inst.inventory(player).unwrap().items[8]),
                Some("report")
            );
            inst.inventory_mut(player).unwrap().selected = 8;
            assert!(use_item(&mut inst, player));
        }
        assert_eq!(
            inst.resource::<BuildBattleGame>().unwrap().reported,
            HashSet::from([(p2, 0)])
        );
        // Nobody votes on their own build or with points that are not on offer.
        cast_plot_vote(&mut inst, p1, 6);
        cast_plot_vote(&mut inst, p2, 60);
        assert!(inst.resource::<BuildBattleGame>().unwrap().vote_of.is_empty());
        cast_plot_vote(&mut inst, p2, 6);
        inst.resource_scope(|inst, g: &mut BuildBattleGame| {
            g.advance_plot_vote_for_test(inst); // scores plot 0, enters plot 1
            g.advance_plot_vote_for_test(inst); // scores plot 1, enters Ending
        });
        let g = inst.resource::<BuildBattleGame>().unwrap();
        assert_eq!(g.state, BbMatchState::Ending);
        assert_eq!(g.plots[0].points, 6);
        assert_eq!(g.plots[1].points, 3);
        assert_eq!(g.ranked_plots, vec![0, 1]);

        // GTB guess detection & spoiler chat blocking:
        inst.resource_mut::<BuildBattleGame>()
            .unwrap()
            .start_gtb_round_for_test(
                p1,
                ThemeDef {
                    ko: "사과".into(),
                    en: "Apple".into(),
                },
                2,
            );
        let mut guess = hk::Chat {
            player: p2,
            message: "apple".into(),
            rendered: None,
            cancelled: false,
        };
        inst.fire(&mut guess);
        assert!(guess.cancelled);
        let g = inst.resource::<BuildBattleGame>().unwrap();
        assert_eq!(g.gtb_points[&p2], 2);
        assert_eq!(g.gtb_points[&p1], 2);
    }

    #[test]
    fn buildbattle_confinement_spectator_filter_gtb_ticks_and_ending_reset() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_arena(&root.join("content"), "duo1").unwrap();
        game.arena.kind = "gtb".into();
        game.arena.min_players = 2;
        game.arena.max_players = 2;
        game.arena.plots = vec![[[0, 64, 0], [8, 80, 8]], [[20, 64, 0], [28, 80, 8]]];
        game.plots = game
            .arena
            .plots
            .iter()
            .enumerate()
            .map(|(i, c)| Plot::from_corners(i, c, &game.settings.default_floor))
            .collect();
        game.settings.timers.gtb.lobby = 1;
        game.settings.timers.gtb.theme_select = 1;
        game.settings.timers.gtb.build = 2;
        game.settings.timers.gtb.delay = 1;
        game.settings.gtb_end_time = 1;

        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-bb-gtb".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=2)
                    .flat_map(|x| {
                        (-1..=2).map(move |z| {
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
        let mut inst = Instance::new(sim_ctx(), "bb-gtb", tpl, ([4.0, 65.0, 4.0], 0.0), &bare_setup());
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(101);
        let p2 = Uuid::from_u128(102);
        let spec = Uuid::from_u128(103);
        attach(&mut inst, p1, "GtbOne");
        attach(&mut inst, p2, "GtbTwo");
        // Third joiner exceeds max_players -> spectates cleanly.
        attach(&mut inst, spec, "GtbSpec");
        assert!(matchflow::is_ghost(&inst, spec));
        assert!(
            !inst
                .resource::<BuildBattleGame>()
                .unwrap()
                .everyone
                .contains(&spec)
        );

        // 1s Waiting->Starting, 1s Starting->GtbSelect, 1s GtbSelect->GtbBuild.
        for _ in 0..60 {
            inst.tick();
        }
        let (state, active_theme, builder) = {
            let g = inst.resource::<BuildBattleGame>().unwrap();
            (
                g.state,
                g.active_theme.clone().unwrap(),
                g.current_builder.unwrap(),
            )
        };
        assert_eq!(state, BbMatchState::GtbBuild);
        assert_eq!(builder, p1);

        // Plot confinement cancels escape moves for the current builder.
        let mut escape = hk::PlayerMove {
            player: p1,
            from: [4.0, 65.0, 4.0],
            to: [50.0, 65.0, 50.0],
            cancelled: false,
        };
        inst.fire(&mut escape);
        assert!(escape.cancelled);

        // Place block inside plot so we can verify Plot::reset cleans it on Ending.
        let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
        inst.place(BlockPos::new(2, 66, 2), stone);

        // Spectator typing theme cannot score GTB points.
        let mut spec_chat = hk::Chat {
            player: spec,
            message: active_theme.en.clone(),
            rendered: None,
            cancelled: false,
        };
        inst.fire(&mut spec_chat);
        assert!(spec_chat.cancelled);
        assert!(
            !inst
                .resource::<BuildBattleGame>()
                .unwrap()
                .gtb_points
                .contains_key(&spec)
        );

        // 2s GtbBuild -> GtbDelay, 1s GtbDelay -> round 2 (GtbSelect for p2).
        for _ in 0..60 {
            inst.tick();
        }
        let g = inst.resource::<BuildBattleGame>().unwrap();
        assert_eq!(g.state, BbMatchState::GtbSelect);
        assert_eq!(g.current_builder, Some(p2));

        // Builder p2 leaving mid-round terminates remaining GTB rounds -> Ending, then 1s Ending -> Waiting + Plot::reset.
        inst.push_input(meteus_sim::InMsg::Disconnected { player: p2 });
        inst.drain();
        assert_eq!(
            inst.resource::<BuildBattleGame>().unwrap().state,
            BbMatchState::Ending
        );
        for _ in 0..20 {
            inst.tick();
        }
        let g = inst.resource::<BuildBattleGame>().unwrap();
        assert_eq!(g.state, BbMatchState::Waiting);
        assert!(g.everyone.is_empty());
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(2, 66, 2)))
                .is_air
        );
    }

    #[test]
    fn buildbattle_gtb_delay_builder_leave_and_classic_last_player_leave() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-bb-leave".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=2)
                    .flat_map(|x| {
                        (-1..=2).map(move |z| {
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

        // GTB: builder leaving during GtbDelay must advance to the next builder without skipping.
        let mut game = load_arena(&root.join("content"), "duo1").unwrap();
        game.arena.kind = "gtb".into();
        game.arena.min_players = 2;
        game.arena.max_players = 3;
        game.arena.plots = vec![
            [[0, 64, 0], [8, 80, 8]],
            [[20, 64, 0], [28, 80, 8]],
            [[40, 64, 0], [48, 80, 8]],
        ];
        game.plots = game
            .arena
            .plots
            .iter()
            .enumerate()
            .map(|(i, c)| Plot::from_corners(i, c, &game.settings.default_floor))
            .collect();
        game.settings.timers.gtb.lobby = 1;
        game.settings.timers.gtb.theme_select = 1;
        game.settings.timers.gtb.build = 1;
        game.settings.timers.gtb.delay = 3;
        game.settings.gtb_end_time = 1;
        let mut inst = Instance::new(
            sim_ctx(),
            "bb-leave",
            tpl.clone(),
            ([4.0, 65.0, 4.0], 0.0),
            &bare_setup(),
        );
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(201);
        let p2 = Uuid::from_u128(202);
        let p3 = Uuid::from_u128(203);
        attach(&mut inst, p1, "DelayBuilder1");
        attach(&mut inst, p2, "DelayBuilder2");
        attach(&mut inst, p3, "DelayBuilder3");
        for _ in 0..200 {
            if inst.resource::<BuildBattleGame>().unwrap().state == BbMatchState::GtbDelay {
                break;
            }
            inst.tick();
        }
        {
            let g = inst.resource::<BuildBattleGame>().unwrap();
            assert_eq!(g.state, BbMatchState::GtbDelay);
            assert_eq!(g.current_builder, Some(p1));
            assert_eq!(g.builders, vec![p1, p2, p3]);
        }
        inst.push_input(meteus_sim::InMsg::Disconnected { player: p1 });
        inst.drain();
        {
            let g = inst.resource::<BuildBattleGame>().unwrap();
            assert_eq!(g.state, BbMatchState::GtbSelect);
            assert_eq!(g.current_builder, Some(p2));
            assert_eq!(g.round, 0);
            assert_eq!(g.builders, vec![p2, p3]);
        }

        // Classic: when fewer than two players remain, the match ends instead of idling on the build timer.
        let mut classic = load_arena(&root.join("content"), "duo1").unwrap();
        classic.arena.kind = "solo".into();
        classic.arena.min_players = 2;
        classic.arena.max_players = 2;
        classic.arena.plots = vec![[[0, 64, 0], [8, 80, 8]], [[20, 64, 0], [28, 80, 8]]];
        classic.plots = classic
            .arena
            .plots
            .iter()
            .enumerate()
            .map(|(i, c)| Plot::from_corners(i, c, &classic.settings.default_floor))
            .collect();
        classic.settings.timers.classic.build = 480;
        classic.settings.end_time = 1;
        let mut inst2 = Instance::new(
            sim_ctx(),
            "bb-classic-leave",
            tpl,
            ([4.0, 65.0, 4.0], 0.0),
            &bare_setup(),
        );
        inst2.insert_resource(classic);
        let c1 = Uuid::from_u128(211);
        let c2 = Uuid::from_u128(212);
        attach(&mut inst2, c1, "Classic1");
        attach(&mut inst2, c2, "Classic2");
        inst2.resource_scope(|inst, g: &mut BuildBattleGame| {
            g.start_classic_build_for_test(
                inst,
                ThemeDef {
                    ko: "사과".into(),
                    en: "Apple".into(),
                },
            );
        });
        inst2.push_input(meteus_sim::InMsg::Disconnected { player: c1 });
        inst2.drain();
        let g = inst2.resource::<BuildBattleGame>().unwrap();
        assert_eq!(g.state, BbMatchState::Ending);
        assert_eq!(g.timer, 1);
        for _ in 0..20 {
            inst2.tick();
        }
        assert_eq!(
            inst2.resource::<BuildBattleGame>().unwrap().state,
            BbMatchState::Waiting
        );
    }

    /// Right click with the main hand; true when the game took it.
    fn use_item(inst: &mut Instance, player: Uuid) -> bool {
        let mut ev = hk::Interact {
            player,
            action: hk::InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        ev.cancelled
    }

    /// The named instance as a server boots it: real maps, rotation and the platform hub.
    fn hub_instance(name: &str) -> (Instance, Arc<meteus_hub::runtime::SharedHub>) {
        let messages =
            Messages::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang"))
                .unwrap();
        let hub = meteus_hub::runtime::build(Arc::new(messages), [name].into_iter());
        let mut services = meteus_sim::Services::default();
        services.insert(hub.clone());
        let lobby = sim_ctx().maps.template("lobby2").unwrap();
        let inst = Instance::new_with_services(
            sim_ctx(),
            name,
            lobby,
            ([0.0, 64.0, 0.0], 0.0),
            &setup(),
            Arc::new(services),
        );
        (inst, hub)
    }

    fn game(inst: &Instance) -> &BuildBattleGame {
        inst.resource::<BuildBattleGame>().unwrap()
    }

    fn leave(inst: &mut Instance, player: Uuid) {
        inst.push_input(meteus_sim::InMsg::Disconnected { player });
        inst.drain();
    }

    fn run_until(inst: &mut Instance, seconds: usize, done: impl Fn(&BuildBattleGame) -> bool) {
        for _ in 0..seconds * 20 {
            if done(game(inst)) {
                return;
            }
            inst.tick();
        }
        panic!("not reached, still {:?}", game(inst).state);
    }

    fn click(inst: &mut Instance, player: Uuid, action: &str) {
        let slot = inst
            .menu_items(player)
            .expect("an open menu")
            .iter()
            .position(|s| mg::item_action(s) == Some(action))
            .unwrap_or_else(|| panic!("no `{action}` button"));
        let mut ev = hk::InventoryClick {
            player,
            container: inst.menu_id(player).unwrap(),
            slot: slot as i16,
            button: 0,
            click: mc_proto::packets::inventory::ClickType::Pickup,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert!(ev.cancelled);
    }

    fn say(inst: &mut Instance, player: Uuid, line: &str) -> bool {
        let mut ev = hk::Chat {
            player,
            message: line.into(),
            rendered: None,
            cancelled: false,
        };
        inst.fire(&mut ev);
        ev.cancelled
    }

    fn place(inst: &mut Instance, player: Uuid, pos: BlockPos, block: &str) -> bool {
        let state = inst.block_table().state(block, &[]).unwrap();
        let mut ev = hk::BlockPlace {
            player,
            pos,
            state,
            against: pos,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        if !ev.cancelled {
            inst.place(pos, state);
        }
        !ev.cancelled
    }

    fn hold(inst: &mut Instance, player: Uuid, item: &str) {
        let id = inst.item_table().get(item).unwrap();
        let inv = inst.inventory_mut(player).unwrap();
        inv.selected = 0;
        inv.items[0] = ItemStack::new(id, 1);
    }

    /// A right click on top of a block, as a client sends it.
    fn click_on(inst: &mut Instance, player: Uuid, pos: BlockPos, face: i32) {
        let pk = mc_proto::packets::inventory::UseItemOn {
            hand: 0,
            pos,
            face,
            cursor: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        };
        let body = mc_proto::packets::encode_to_vec(&pk, mc_proto::ProtocolVersion::LATEST).unwrap();
        inst.push_input(meteus_sim::InMsg::Packet { player, body });
        inst.drain();
    }

    #[test]
    fn every_new_block_can_be_picked_placed_and_is_cleared_with_the_plot() {
        let (mut inst, _hub) = hub_instance("buildbattle");
        let [a, b] = [1, 2].map(|n| Uuid::from_u128(320 + n));
        attach(&mut inst, a, "Alpha");
        attach(&mut inst, b, "Beta");
        run_until(&mut inst, 200, |g| g.state == BbMatchState::Build);
        let plot = game(&inst).plots[game(&inst).plot_of[&a]].clone();
        let palette = game(&inst).options.palette.clone();
        assert!(palette.iter().all(|p| !p.items.is_empty() && p.items.len() <= 45));

        // The menu hands out one of each; its label is Korean.
        inst.execute_command(a, "bb options");
        click(&mut inst, a, "opt:palette");
        click(&mut inst, a, "palette:0");
        click(&mut inst, a, "pick:0:0");
        let first = format!("minecraft:{}", palette[0].items[0].to_ascii_lowercase());
        let id = inst.item_table().get(&first).unwrap();
        assert!(inst.inventory(a).unwrap().items.iter().any(|s| s.item == id));
        close_menu(&mut inst, a);

        let floor = BlockPos::new(
            (plot.min_x + plot.max_x) / 2,
            plot.min_y,
            (plot.min_z + plot.max_z) / 2,
        );
        let above = BlockPos::new(floor.x, floor.y + 1, floor.z);
        inst.teleport(
            a,
            [
                f64::from(floor.x) + 3.0,
                f64::from(floor.y) + 1.0,
                f64::from(floor.z) + 0.5,
            ],
            None,
        );
        // No block is placed before the client confirms where it is.
        for id in 0..64 {
            let pk = mc_proto::packets::play::AcceptTeleportation {
                id,
                at: Some((inst.position(a).unwrap(), (0.0, 0.0))),
            };
            let body = mc_proto::packets::encode_to_vec(&pk, mc_proto::ProtocolVersion::LATEST).unwrap();
            inst.push_input(meteus_sim::InMsg::Packet { player: a, body });
        }
        inst.drain();
        let name_at = |inst: &Instance, p| inst.block_table().block_of(inst.block(p)).name.clone();
        let mut placed = 0;
        for item in palette.iter().flat_map(|p| &p.items) {
            let item = format!("minecraft:{}", item.to_ascii_lowercase());
            assert!(
                inst.korean_item_name(&item).is_some(),
                "{item} has no Korean name"
            );
            if item.ends_with("_spawn_egg") {
                assert!(mobs::of_egg(&item).is_some(), "{item}");
                continue;
            }
            // What is clicked, on which face, and where the block goes.
            let up = BlockPos::new(above.x, above.y + 1, above.z);
            let east = BlockPos::new(above.x + 1, above.y, above.z);
            let (ground, clicked, face, at) = match item.as_str() {
                "minecraft:shelf_mushroom" => ("minecraft:oak_log", above, 5, east),
                "minecraft:poplar_hanging_sign" => ("minecraft:stone", up, 0, above),
                "minecraft:golden_dandelion" | "minecraft:red_shrub" | "minecraft:poplar_sapling" => {
                    ("minecraft:grass_block", floor, 1, above)
                }
                _ => ("minecraft:stone", floor, 1, above),
            };
            let state = inst.block_table().state(ground, &[]).unwrap();
            inst.place(clicked, state);
            hold(&mut inst, a, &item);
            click_on(&mut inst, a, clicked, face);
            if item.ends_with("_cushion") {
                assert_eq!(inst.cushions().count(), 1, "{item}");
                inst.clear_all_entities();
                continue;
            }
            assert_eq!(name_at(&inst, at), item);
            placed += 1;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for dy in 1..=3 {
                        inst.place(
                            BlockPos::new(floor.x + dx, floor.y + dy, floor.z + dz),
                            mc_data::blocks::BlockState::AIR,
                        );
                    }
                }
            }
        }
        assert!(placed > 120, "{placed}");

        // Cushions: nobody lays one on another's plot, everybody may sit, the reset takes them.
        hold(&mut inst, a, "minecraft:red_cushion");
        click_on(&mut inst, a, floor, 1);
        let seat = inst.cushions().next().unwrap().id;
        for (player, stays) in [(b, true), (a, false)] {
            let mut ev = hk::EntityInteract {
                player,
                entity_id: seat,
                attack: true,
                hand: 0,
                cancelled: false,
            };
            inst.fire(&mut ev);
            assert_eq!(ev.cancelled, stays);
        }
        let mut ev = hk::CushionPlace {
            player: b,
            pos: above,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert!(ev.cancelled);
        inst.resource_mut::<BuildBattleGame>()
            .unwrap()
            .settings
            .cushions_per_plot = 1;
        inst.place(
            BlockPos::new(floor.x + 1, floor.y, floor.z),
            inst.block_table().state("minecraft:stone", &[]).unwrap(),
        );
        click_on(&mut inst, a, BlockPos::new(floor.x + 1, floor.y, floor.z), 1);
        assert_eq!(inst.cushions().count(), 1, "the plot's limit");
        assert!(inst.sit_down(b, seat));
        inst.resource_scope(|inst, g: &mut BuildBattleGame| {
            let floor = g.settings.default_floor.clone();
            let k = g.plot_of[&a];
            g.plots[k].reset(inst, &floor);
        });
        inst.tick();
        assert_eq!((inst.cushions().count(), inst.seat_of(b)), (0, None));
    }

    #[test]
    fn two_solo_matches_with_votes_options_results_and_records() {
        let (mut inst, hub) = hub_instance("buildbattle");
        let [a, b, c] = [1, 2, 3].map(|n| Uuid::from_u128(300 + n));
        let mut maps = Vec::new();
        for round in 1..=2i64 {
            maps.push(game(&inst).arena.id.clone());
            attach(&mut inst, a, "Alpha");
            attach(&mut inst, b, "Beta");
            run_until(&mut inst, 3, |g| g.state == BbMatchState::Starting);
            leave(&mut inst, b);
            run_until(&mut inst, 3, |g| g.state == BbMatchState::Waiting);
            attach(&mut inst, b, "Beta");
            attach(&mut inst, c, "Gamma");
            run_until(&mut inst, 65, |g| g.state == BbMatchState::ThemeVote);

            // The vote opens by itself, a changed mind counts once and a leaver's vote is gone.
            assert!((1..=THEMES_OFFERED).contains(&game(&inst).theme_choices.len()));
            click(&mut inst, a, "theme:1");
            click(&mut inst, a, "theme:0");
            click(&mut inst, b, "theme:0");
            click(&mut inst, c, "theme:1");
            assert_eq!(game(&inst).theme_votes.len(), 3);
            leave(&mut inst, c);
            assert_eq!(game(&inst).theme_votes.len(), 2);
            let chosen = game(&inst).theme_choices[0].clone();
            let plot = game(&inst).plots[game(&inst).plot_of[&a]].clone();
            let (x, y, z) = (plot.min_x + 2, plot.min_y, plot.min_z + 2);
            assert!(!place(
                &mut inst,
                a,
                BlockPos::new(x, y + 1, z),
                "minecraft:stone"
            ));
            run_until(&mut inst, 30, |g| g.state == BbMatchState::Build);
            assert_eq!(game(&inst).active_theme.as_ref(), Some(&chosen));

            // Only on their own plot, without the blacklisted items; the floor through the menu.
            let was = inst.block(BlockPos::new(x, y + 1, z));
            assert!(inst.block_table().info(was).is_air, "an empty plot");
            assert!(place(&mut inst, a, BlockPos::new(x, y + 1, z), "minecraft:stone"));
            assert!(!place(
                &mut inst,
                b,
                BlockPos::new(x, y + 2, z),
                "minecraft:stone"
            ));
            assert!(!place(&mut inst, a, BlockPos::new(x, y + 2, z), "minecraft:tnt"));
            let next = game(&inst).plots[game(&inst).plot_of[&b]].clone();
            let theirs = BlockPos::new(next.min_x + 2, next.min_y + 1, next.min_z + 2);
            if round == 1 {
                assert!(place(&mut inst, b, theirs, "minecraft:stone"));
            }
            // A neighbour's blocks are not for use, their own are.
            for (pos, stopped) in [(theirs, true), (BlockPos::new(x, y + 1, z), false)] {
                let mut ev = hk::Interact {
                    player: a,
                    action: hk::InteractAction::RightClickBlock,
                    pos: Some(pos),
                    face: 1,
                    hand: 0,
                    cancelled: false,
                };
                inst.inventory_mut(a).unwrap().selected = 1;
                inst.fire(&mut ev);
                assert_eq!(ev.cancelled, stopped);
            }
            hold(&mut inst, a, "minecraft:water_bucket");
            assert!(use_item(&mut inst, a));
            hold(&mut inst, a, "minecraft:gold_block");
            inst.execute_command(a, "bb options");
            click(&mut inst, a, "opt:floor");
            let gold = inst.block_table().state("minecraft:gold_block", &[]).unwrap();
            assert_eq!(inst.block(BlockPos::new(x, y, z)), gold);
            hold(&mut inst, a, "minecraft:tnt");
            click(&mut inst, a, "opt:floor");
            assert_eq!(inst.block(BlockPos::new(x, y, z)), gold);

            click(&mut inst, a, "opt:time");
            click(&mut inst, a, "time:night");
            click(&mut inst, a, "opt:back");
            click(&mut inst, a, "opt:weather");
            click(&mut inst, a, "weather:downfall");
            click(&mut inst, a, "opt:back");
            click(&mut inst, a, "opt:biomes");
            click(&mut inst, a, "biome:1");
            click(&mut inst, a, "opt:back");
            click(&mut inst, a, "opt:particles");
            for _ in 0..30 {
                click(&mut inst, a, "particle:0");
            }
            click(&mut inst, a, "opt:particles:1");
            click(&mut inst, a, "opt:back");
            click(&mut inst, a, "opt:heads");
            click(&mut inst, a, "heads:0");
            click(&mut inst, a, "head:0:0");
            {
                let p = &game(&inst).plots[plot.index];
                assert_eq!((p.time, p.weather), (PlotTime::Night, PlotWeather::Rain));
                assert_eq!(p.biome, game(&inst).options.biomes[1].biome);
                assert_eq!(p.particles.len(), game(&inst).settings.max_particles);
            }
            let head = inst.item_table().get("minecraft:player_head").unwrap();
            assert!(inst.inventory(a).unwrap().items.iter().any(|s| s.item == head));

            // Spawn eggs stop at the plot's limit; hitting a mob takes it away again.
            hold(&mut inst, a, "minecraft:cow_spawn_egg");
            for _ in 0..25 {
                inst.fire(&mut hk::Interact {
                    player: a,
                    action: hk::InteractAction::RightClickBlock,
                    pos: Some(BlockPos::new(x + 3, y, z)),
                    face: 1,
                    hand: 0,
                    cancelled: false,
                });
            }
            assert_eq!(game(&inst).plots[plot.index].mobs.len(), 20);
            let cow = game(&inst).plots[plot.index].mobs[0];
            for player in [b, a] {
                inst.fire(&mut hk::EntityInteract {
                    player,
                    entity_id: cow,
                    attack: true,
                    hand: 0,
                    cancelled: false,
                });
            }
            assert_eq!(game(&inst).plots[plot.index].mobs.len(), 19);
            assert_eq!(inst.mob_health(cow), None);

            // Somebody who comes late watches, and cannot build, vote or get a record.
            let late = Uuid::from_u128(310);
            attach(&mut inst, late, "Late");
            assert!(matchflow::is_ghost(&inst, late));
            assert!(!place(
                &mut inst,
                late,
                BlockPos::new(x, y + 3, z),
                "minecraft:stone"
            ));

            run_until(&mut inst, 490, |g| g.state == BbMatchState::PlotVote);
            // Alpha's build gets 5. Beta's one gets 1, or is not even visited while it is empty.
            let beta = game(&inst).plot_of[&b];
            while let Some(vp) = game(&inst).voting_plot {
                cast_plot_vote(&mut inst, late, 6);
                if vp == game(&inst).plot_of[&a] {
                    cast_plot_vote(&mut inst, b, 1);
                    cast_plot_vote(&mut inst, b, 5);
                } else if round == 1 {
                    cast_plot_vote(&mut inst, a, 1);
                }
                run_until(&mut inst, 25, |g| g.voting_plot != Some(vp));
            }
            assert_eq!(game(&inst).state, BbMatchState::Ending);
            assert_eq!(game(&inst).ranked_plots[0], plot.index);
            assert_eq!(game(&inst).plots[plot.index].points, 5);
            assert_eq!(game(&inst).plots[beta].points, i32::from(round == 1));
            {
                let hub = hub.lock();
                for (u, wins) in [(a, round), (b, 0)] {
                    assert_eq!(hub.stat_counter(u, "buildbattle", "games"), round);
                    assert_eq!(hub.stat_counter(u, "buildbattle", "wins"), wins);
                }
                assert_eq!(hub.stat_counter(a, "buildbattle", "points"), 5 * round);
                assert_eq!(hub.stat_counter(a, "buildbattle", "highest_points"), 5);
                assert_eq!(hub.stat_counter(late, "buildbattle", "games"), 0);
                assert_eq!(hub.stat_counter(c, "buildbattle", "games"), 0);
                assert!(hub.rating(a, "buildbattle:solo") > 1000);
            }
            run_until(&mut inst, 15, |g| g.state == BbMatchState::Waiting);
            assert!(game(&inst).everyone.is_empty() && game(&inst).plot_of.is_empty());
            for u in [a, b, late] {
                leave(&mut inst, u);
            }
            for _ in 0..40 {
                inst.tick();
            }
        }
        assert_ne!(maps[0], maps[1], "the next match is on the next map");
    }

    #[test]
    fn two_guess_the_build_matches_without_leaks() {
        let (mut inst, hub) = hub_instance("buildbattle-gtb");
        let [a, b, c] = [1, 2, 3].map(|n| Uuid::from_u128(400 + n));
        for round in 1..=2i64 {
            for (u, name) in [(a, "Alpha"), (b, "Beta"), (c, "Gamma")] {
                attach(&mut inst, u, name);
            }
            let watcher = Uuid::from_u128(410);
            for turn in 0..3usize {
                run_until(&mut inst, 70, |g| {
                    g.state == BbMatchState::GtbSelect && g.round == turn
                });
                if turn == 0 {
                    attach(&mut inst, watcher, "Watcher");
                }
                let builder = game(&inst).current_builder.unwrap();
                assert_eq!(builder, [a, b, c][turn]);
                assert_eq!(game(&inst).offered.len(), 3);
                assert_eq!(game(&inst).active_theme, None);
                if turn == 0 {
                    // The builder's pick; nobody else has the menu.
                    assert!(inst.menu_items(b).is_none());
                    click(&mut inst, a, "gtb:3");
                    assert_eq!(game(&inst).gtb_difficulty, 3);
                } else {
                    run_until(&mut inst, 20, |g| g.state == BbMatchState::GtbBuild);
                }
                let points = game(&inst).gtb_difficulty;
                let theme = game(&inst).active_theme.clone().unwrap();
                let guessers: Vec<Uuid> = [a, b, c].into_iter().filter(|u| *u != builder).collect();
                let before = game(&inst).gtb_points.clone();
                // Neither the builder nor a spectator can say it, alone or in a sentence.
                assert!(say(&mut inst, builder, &format!("정답은 {}!", theme.ko)));
                assert!(say(&mut inst, watcher, &theme.en.to_uppercase()));
                assert!(!say(&mut inst, guessers[0], "전혀 모르겠어요"));
                assert_eq!(game(&inst).gtb_points, before);
                if turn < 2 {
                    // Spaces do not matter, a second try does not pay again.
                    let spaced: Vec<String> = theme.ko.chars().map(String::from).collect();
                    assert!(say(&mut inst, guessers[0], &spaced.join(" ")));
                    assert!(say(&mut inst, guessers[0], &theme.ko));
                    assert!(say(&mut inst, guessers[1], &theme.en));
                    let g = game(&inst);
                    for u in [builder, guessers[0], guessers[1]] {
                        assert_eq!(g.gtb_points[&u] - before[&u], points, "one share each");
                    }
                    assert!(g.timer <= g.settings.timers.gtb.all_guessed);
                } else {
                    // The builder walks out: the round is over and with it the match.
                    leave(&mut inst, builder);
                    assert_eq!(game(&inst).state, BbMatchState::Ending);
                }
            }
            {
                let hub = hub.lock();
                for u in [a, b, c] {
                    assert_eq!(hub.stat_counter(u, "buildbattle", "games"), round);
                }
                assert_eq!(
                    hub.stat_counter(c, "buildbattle", "wins"),
                    0,
                    "who left cannot win"
                );
                let wins =
                    hub.stat_counter(a, "buildbattle", "wins") + hub.stat_counter(b, "buildbattle", "wins");
                assert!(wins >= round);
                assert_eq!(hub.stat_counter(watcher, "buildbattle", "games"), 0);
            }
            run_until(&mut inst, 20, |g| g.state == BbMatchState::Waiting);
            for u in [a, b, watcher] {
                leave(&mut inst, u);
            }
            for _ in 0..40 {
                inst.tick();
            }
        }
    }

    #[test]
    fn hints_come_although_answers_shorten_the_round_and_an_absent_builder_is_skipped() {
        let (mut inst, _hub) = hub_instance("buildbattle-gtb");
        let ids: Vec<Uuid> = (1..=4).map(Uuid::from_u128).collect();
        for (i, u) in ids.iter().enumerate() {
            attach(&mut inst, *u, &format!("Player{i}"));
        }
        run_until(&mut inst, 80, |g| g.state == BbMatchState::GtbSelect);
        inst.resource_scope(|inst, g: &mut BuildBattleGame| {
            g.offered[0] = ThemeDef {
                ko: "크리스마스트리".into(),
                en: "Christmas Tree".into(),
            };
            choose_gtb_theme(inst, g, 1);
        });
        let builder = game(&inst).current_builder.unwrap();
        inst.resource_mut::<BuildBattleGame>().unwrap().plots[0].touched = true;
        run_until(&mut inst, 40, |g| g.timer == 91);
        assert!(!game(&inst).length_told);
        let guesser = *ids.iter().find(|u| **u != builder).unwrap();
        assert!(!say(&mut inst, guesser, "크리스마스트라"));
        assert!(say(&mut inst, guesser, "크리스마스 트리"));
        assert_eq!(game(&inst).timer, 81, "the second 90 never comes");
        run_until(&mut inst, 2, |g| g.length_told);
        // Every ten seconds from 70 on there is a letter more, whatever the clock skipped.
        inst.resource_mut::<BuildBattleGame>().unwrap().timer = 55;
        run_until(&mut inst, 2, |g| g.timer == 54);
        assert_eq!(game(&inst).revealed.len(), 2);
        inst.resource_mut::<BuildBattleGame>().unwrap().timer = 2;
        run_until(&mut inst, 3, |g| g.state == BbMatchState::GtbDelay);
        assert_eq!(game(&inst).revealed.len(), 5, "two letters stay hidden");

        // The next builder is away: a minute without a block and the round is over.
        run_until(&mut inst, 40, |g| g.state == BbMatchState::GtbBuild);
        assert_eq!(game(&inst).round, 1);
        run_until(&mut inst, 61, |g| g.state == BbMatchState::GtbDelay);
    }

    #[test]
    fn one_letter_off_is_close() {
        for (said, close) in [
            ("눈사람들", true),
            ("눈사랑", true),
            ("눈람", true),
            ("눈사람", false),
            ("사람", true),
            ("집사랑", false),
            ("", false),
        ] {
            assert_eq!(nearly(said, "눈사람"), close, "{said}");
        }
        assert!(!nearly("집", "짐"), "short words give nothing away");
    }

    #[test]
    fn teams_pair_parties_and_end_when_one_plot_is_left() {
        let (mut inst, hub) = hub_instance("buildbattle-team");
        let [a, b, c, d] = [1, 2, 3, 4].map(|n| Uuid::from_u128(500 + n));
        for (u, name) in [(a, "Alpha"), (b, "Beta"), (c, "Gamma"), (d, "Delta")] {
            attach(&mut inst, u, name);
        }
        {
            let mut hub = hub.lock();
            for (u, name) in [(a, "Alpha"), (d, "Delta")] {
                hub.attach(u, name, "buildbattle-team");
            }
            hub.social_action(a, "party.create", None).unwrap();
            hub.social_action(a, "party.invite", Some(d)).unwrap();
            hub.social_action(d, "party.accept", Some(a)).unwrap();
        }
        assert_eq!(mg::party_members(&inst, a).len(), 2, "the party stands");
        run_until(&mut inst, 65, |g| g.state == BbMatchState::ThemeVote);
        let g = game(&inst);
        assert_eq!(g.plot_of[&a], g.plot_of[&d]);
        assert_eq!(g.plot_of[&b], g.plot_of[&c]);
        assert_ne!(g.plot_of[&a], g.plot_of[&b]);
        leave(&mut inst, b);
        assert_eq!(game(&inst).state, BbMatchState::ThemeVote);
        leave(&mut inst, c);
        assert_eq!(game(&inst).state, BbMatchState::Ending);
        assert_eq!(hub.lock().stat_counter(a, "buildbattle", "games"), 0);
    }

    #[test]
    fn every_arena_has_empty_plots_on_its_map() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/buildbattle");
        let c = BbContent::load_dir(&dir).unwrap();
        for a in c.arenas.values() {
            let world = sim_ctx().maps.template(&a.world).unwrap().instantiate();
            let empty = |x: i32, y: i32, z: i32| sim_ctx().maps.blocks.info(world.block(x, y, z)).is_air;
            for (i, corners) in a.plots.iter().enumerate() {
                let p = Plot::from_corners(i, corners, "OAK_LOG");
                let (x, z) = ((p.min_x + p.max_x) / 2, (p.min_z + p.max_z) / 2);
                assert!(!empty(x, p.min_y, z), "{} plot {i} has a floor", a.id);
                assert!(empty(x, p.min_y + 1, z), "{} plot {i} is free", a.id);
            }
        }
    }

    #[test]
    fn holidays_ties_and_answers() {
        assert_eq!(holiday("2026.12.26"), Some("Christmas"));
        assert_eq!(holiday("2026.12.30"), None);
        assert_eq!(holiday("2026.04.05"), Some("April-Fools"));
        assert_eq!(places(&[9, 7, 9, 1]), vec![1, 3, 1, 4]);
        assert_eq!(normalize("Jack-o' Lantern"), "jackolantern");
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let mut g = load_arena(&root, "solo1").unwrap();
        assert_eq!(g.theme_pool("2026.12.26"), g.themes.holidays["Christmas"]);
        assert_eq!(g.theme_pool("2026.07.01").len(), g.themes.classic.len());
        g.theme_choices = g.themes.classic[..3].to_vec();
        g.theme_votes = HashMap::from([(Uuid::from_u128(1), 1), (Uuid::from_u128(2), 2)]);
        for _ in 0..20 {
            assert_ne!(
                resolve_theme_vote(&g),
                g.theme_choices[0],
                "a tie is between the leaders"
            );
        }
    }

    #[test]
    fn guess_the_build_points_stand_in_columns() {
        let (mut inst, _hub) = hub_instance("buildbattle-gtb");
        let ids: Vec<Uuid> = (501..=507).map(Uuid::from_u128).collect();
        for (u, n) in ids
            .iter()
            .zip(["WWWWWWWWWWWWWWWW", "a", "iIl", "uteus", "venhit", "W4PL", "last"])
        {
            attach(&mut inst, *u, n);
        }
        let g = inst.resource_mut::<BuildBattleGame>().unwrap();
        g.everyone = ids.iter().copied().collect();
        g.gtb_points = ids.iter().copied().zip([12, 7, 7, 3, 2, 1, 0]).collect();
        let g = inst.resource::<BuildBattleGame>().unwrap();
        let rows = gtb_rows(&inst, g, ids[6]);
        println!(
            "{}",
            rows.iter().map(Component::plain).collect::<Vec<_>>().join("\n")
        );
        assert_eq!(rows.len(), 6, "the best five and the viewer");
        for r in &rows {
            assert_eq!(
                mc_text::layout::stops(r, '|'),
                mc_text::layout::stops(&rows[0], '|')
            );
            assert!(mc_text::layout::width(r) <= platform_ui::display::SIDEBAR_WIDTH);
        }
        assert!(rows[5].plain().starts_with("7 | last"), "{}", rows[5].plain());
        assert!(rows[2].plain().starts_with("2 |"), "{}", rows[2].plain());
    }
}
