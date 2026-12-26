//! Build Battle match logic (`Solo`, `Team`, `Guess The Build`) on static non-flowing blocks:
//! plot confinement, blacklisted item filter, plot floor/time/weather/biome/particle options,
//! theme voting, 1-6 plot voting (default 3 when unvoted), and GTB chat guess detection.

pub mod content;
pub mod plot;

use content::{BbArena, BbContent, BbOptions, BbSettings, BbThemes, ThemeDef};
use mc_nbt::{Compound, Tag};
use mc_text::Component;
use meteus_hub::cosmetics;
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use meteus_sim::profile::SimProfile;
use platform_ui::lang::Messages;
use plot::{PlacedParticle, Plot, PlotTime, PlotWeather};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const TAG_ITEM: &str = "meteus_bb_item";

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
    pub reported_plots: HashSet<usize>,
    pub ranked_plots: Vec<usize>,
    // GTB
    pub gtb_points: HashMap<Uuid, i32>,
    pub builders: Vec<Uuid>,
    pub round: usize,
    pub current_builder: Option<Uuid>,
    pub gtb_difficulty: i32,
    pub gtb_guessed: Vec<Uuid>,
    tick_accum: u64,
}

impl BuildBattleGame {
    pub fn new(content: BbContent, arena_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let arena = content
            .arenas
            .get(arena_id)
            .cloned()
            .ok_or_else(|| format!("unknown buildbattle arena `{arena_id}`"))?;
        let mut plots = Vec::with_capacity(arena.plots.len());
        for (i, corners) in arena.plots.iter().enumerate() {
            plots.push(Plot::from_corners(i, corners, &content.settings.default_floor));
        }
        Ok(Self {
            settings: content.settings,
            themes: content.themes,
            options: content.options,
            arena,
            messages,
            state: BbMatchState::Waiting,
            timer: 0,
            plots,
            everyone: HashSet::new(),
            join_order: Vec::new(),
            plot_of: HashMap::new(),
            theme_choices: Vec::new(),
            theme_votes: HashMap::new(),
            active_theme: None,
            vote_queue: Vec::new(),
            voting_plot: None,
            vote_of: HashMap::new(),
            reported_plots: HashSet::new(),
            ranked_plots: Vec::new(),
            gtb_points: HashMap::new(),
            builders: Vec::new(),
            round: 0,
            current_builder: None,
            gtb_difficulty: 1,
            gtb_guessed: Vec::new(),
            tick_accum: 0,
        })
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

    pub fn start_classic_build_for_test(&mut self, inst: &mut Instance, theme: ThemeDef) {
        assign_plots(self);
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
        if self.plot_of.is_empty() {
            assign_plots(self);
        }
        self.state = BbMatchState::GtbBuild;
        self.current_builder = Some(builder);
        self.active_theme = Some(theme);
        self.gtb_difficulty = difficulty;
        self.gtb_guessed.clear();
        self.timer = self.settings.timers.gtb.build;
    }

    pub fn set_plot_particle(&mut self, plot_idx: usize, particle: &str, pos: [f64; 3]) -> bool {
        if plot_idx >= self.plots.len() || self.plots[plot_idx].particles.len() >= self.settings.max_particles
        {
            return false;
        }
        self.plots[plot_idx].particles.push(PlacedParticle {
            particle: particle.to_owned(),
            pos,
        });
        true
    }

    pub fn set_plot_options(
        &mut self,
        plot_idx: usize,
        time: Option<PlotTime>,
        weather: Option<PlotWeather>,
        biome: Option<&str>,
    ) {
        let Some(p) = self.plots.get_mut(plot_idx) else {
            return;
        };
        if let Some(t) = time {
            p.time = t;
        }
        if let Some(w) = weather {
            p.weather = w;
        }
        if let Some(b) = biome {
            p.biome = b.to_owned();
        }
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

pub fn init_default(inst: &mut Instance) {
    let dir = find_content_dir();
    match load_arena(&dir, "duo1") {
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
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_player_move);
    reg.hooks.block_place.on(on_block_place);
    reg.hooks.block_break.on(on_block_break);
    reg.hooks.interact.on(on_interact);
    reg.hooks.chat.on(on_chat);
    reg.hooks.tick.on(on_tick);

    reg.hooks.damage.on(|inst, ev| {
        if inst.resource::<BuildBattleGame>().is_some() {
            ev.cancelled = true;
        }
    });

    let t = &mut reg.commands;
    for cmd in ["bb", "buildbattle"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| inst.transfer(u, "lobby-1")));
}

fn tagged_item(inst: &Instance, mat: &str, count: i32, tag: &str, name: &str) -> ItemStack {
    tagged_item_component(inst, mat, count, tag, Component::text(name))
}

fn tagged_item_component(inst: &Instance, mat: &str, count: i32, tag: &str, name: Component) -> ItemStack {
    let id = inst.item_table().get(mat).unwrap_or_default();
    let mut nbt = Compound::new();
    nbt.insert(TAG_ITEM, Tag::String(tag.to_owned()));
    ItemStack::new(id, count)
        .with(Comp::ItemName(name))
        .with(Comp::CustomData(nbt))
}

fn read_tag(stack: &ItemStack) -> Option<String> {
    let Some(Comp::CustomData(nbt)) = stack.get(CompKind::CustomData) else {
        return None;
    };
    nbt.get_str(TAG_ITEM).map(str::to_owned)
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    let join_info = inst.resource_mut::<BuildBattleGame>().map(|g| {
        let can_play = matches!(g.state, BbMatchState::Waiting | BbMatchState::Starting)
            && g.everyone.len() < g.arena.max_players;
        if can_play {
            g.everyone.insert(player);
            g.join_order.push(player);
            (
                true,
                [g.arena.waiting.x, g.arena.waiting.y, g.arena.waiting.z],
                Some((g.arena.waiting.yaw, g.arena.waiting.pitch)),
            )
        } else {
            let spec_pos = g
                .voting_plot
                .and_then(|idx| g.plots.get(idx))
                .or_else(|| {
                    g.current_builder
                        .and_then(|b| g.plot_of.get(&b))
                        .and_then(|&idx| g.plots.get(idx))
                })
                .or_else(|| g.plots.first())
                .map(|p| p.teleport_pos())
                .unwrap_or([g.arena.waiting.x, g.arena.waiting.y, g.arena.waiting.z]);
            (false, spec_pos, None)
        }
    });
    let Some((can_play, pos, rot)) = join_info else {
        return;
    };

    if can_play {
        inst.set_game_mode_of(player, 2);
        inst.set_allow_flight(player, false);
        inst.set_flying(player, false);
        inst.teleport(player, pos, rot);
        let leave = tagged_item(inst, "minecraft:red_bed", 1, "leave", "나가기");
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items.fill(ItemStack::EMPTY);
            inv.items[8] = leave;
        }
    } else {
        inst.set_game_mode_of(player, 3);
        inst.set_allow_flight(player, true);
        inst.set_flying(player, true);
        inst.teleport(player, pos, rot);
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items.fill(ItemStack::EMPTY);
        }
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    enum LeaveFollowUp {
        None,
        NextGtbBuilder,
        EndMatch,
    }
    let follow_up = {
        let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
            return;
        };
        g.everyone.remove(&player);
        g.join_order.retain(|&u| u != player);
        if let Some(pi) = g.plot_of.remove(&player)
            && let Some(p) = g.plots.get_mut(pi)
        {
            p.members.retain(|&u| u != player);
        }
        g.theme_votes.remove(&player);
        g.vote_of.remove(&player);
        g.gtb_guessed.retain(|&u| u != player);
        let removed_idx = g.builders.iter().position(|&u| u == player);
        if let Some(idx) = removed_idx {
            g.builders.remove(idx);
            if idx < g.round {
                g.round = g.round.saturating_sub(1);
            }
        }
        let active = matches!(
            g.state,
            BbMatchState::ThemeVote
                | BbMatchState::Build
                | BbMatchState::PlotVote
                | BbMatchState::GtbSelect
                | BbMatchState::GtbBuild
                | BbMatchState::GtbDelay
        );
        if active && g.everyone.len() < 2 {
            g.current_builder = None;
            LeaveFollowUp::EndMatch
        } else if g.current_builder == Some(player)
            && matches!(
                g.state,
                BbMatchState::GtbSelect | BbMatchState::GtbBuild | BbMatchState::GtbDelay
            )
        {
            g.current_builder = None;
            if g.round >= g.builders.len() {
                LeaveFollowUp::EndMatch
            } else {
                LeaveFollowUp::NextGtbBuilder
            }
        } else {
            if g.state == BbMatchState::GtbBuild && g.everyone.len() >= 2 {
                let guessers_total = g.everyone.len().saturating_sub(1);
                if g.gtb_guessed.len() >= guessers_total {
                    g.timer = g.timer.min(g.settings.timers.gtb.all_guessed);
                }
            }
            LeaveFollowUp::None
        }
    };
    match follow_up {
        LeaveFollowUp::NextGtbBuilder => {
            inst.resource_scope(|inst, g: &mut BuildBattleGame| start_gtb_select(inst, g));
        }
        LeaveFollowUp::EndMatch => {
            if let Some(g) = inst.resource_mut::<BuildBattleGame>() {
                g.state = BbMatchState::Ending;
                g.timer = if g.arena.is_gtb() {
                    g.settings.gtb_end_time
                } else {
                    g.settings.end_time
                }
                .max(1);
            }
        }
        LeaveFollowUp::None => {}
    }
}

fn on_player_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let action = inst.resource::<BuildBattleGame>().and_then(|g| {
        let plot_idx = match g.state {
            BbMatchState::Build => g.plot_of.get(&player).copied(),
            BbMatchState::GtbBuild if g.current_builder == Some(player) => g.plot_of.get(&player).copied(),
            _ => None,
        }?;
        let plot = g.plots.get(plot_idx)?;
        if plot.contains_with_margin(ev.to, 2.0) {
            return None;
        }
        let needs_tp = !plot.contains_with_margin(ev.from, 2.0);
        Some((needs_tp, plot.teleport_pos()))
    });
    if let Some((needs_tp, tp_pos)) = action {
        ev.cancelled = true;
        if needs_tp {
            inst.teleport(player, tp_pos, None);
        }
    }
}

fn can_edit_at(inst: &Instance, player: Uuid, pos: mc_types::BlockPos) -> bool {
    let Some(g) = inst.resource::<BuildBattleGame>() else {
        return false;
    };
    let allow_state = match g.state {
        BbMatchState::Build | BbMatchState::ThemeVote => g.plot_of.get(&player).copied(),
        BbMatchState::GtbBuild if g.current_builder == Some(player) => g.plot_of.get(&player).copied(),
        _ => None,
    };
    let Some(plot_idx) = allow_state else {
        return false;
    };
    let plot = &g.plots[plot_idx];
    // Protect floor layer (`min_y`) or allow inside `min_y + 1..=max_y` inside plot box.
    plot.contains_block(pos) && pos.y > plot.min_y
}

fn on_block_place(inst: &mut Instance, ev: &mut hk::BlockPlace) {
    let item_name = inst
        .inventory(ev.player)
        .map(|inv| inst.item_table().info(inv.selected_item().item).name.as_str())
        .unwrap_or("");
    let state_block = inst.block_table().blocks[inst.block_table().info(ev.state).block as usize]
        .name
        .as_str();
    let blocked = inst
        .resource::<BuildBattleGame>()
        .is_some_and(|g| g.is_blacklisted_item(item_name) || g.is_blacklisted_item(state_block));
    if blocked || !can_edit_at(inst, ev.player, ev.pos) {
        ev.cancelled = true;
    }
}

fn on_block_break(inst: &mut Instance, ev: &mut hk::BlockBreak) {
    if !can_edit_at(inst, ev.player, ev.pos) {
        ev.cancelled = true;
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) {
        return;
    }
    let player = ev.player;
    let tag = inst
        .inventory(player)
        .and_then(|inv| read_tag(inv.selected_item()));
    let Some(tag) = tag else { return };
    if let Some(pts_str) = tag.strip_prefix("vote:")
        && let Ok(pts) = pts_str.parse::<i32>()
    {
        ev.cancelled = true;
        cast_plot_vote(inst, player, pts);
    } else if tag == "report" {
        ev.cancelled = true;
        let feedback = inst.resource_mut::<BuildBattleGame>().and_then(|g| {
            let vp = g.voting_plot?;
            let first = g.reported_plots.insert(vp);
            let key = if first {
                "vote.reported"
            } else {
                "vote.reported-already"
            };
            Some(g.messages.get_in("buildbattle", key, &[]))
        });
        if let Some(msg) = feedback {
            inst.send_message(player, &msg);
        }
    } else if tag == "leave" {
        ev.cancelled = true;
        inst.transfer(player, "lobby-1");
    }
}

fn cast_plot_vote(inst: &mut Instance, player: Uuid, points: i32) {
    if let Some(g) = inst.resource_mut::<BuildBattleGame>() {
        if g.state != BbMatchState::PlotVote || !g.everyone.contains(&player) {
            return;
        }
        let Some(vp) = g.voting_plot else { return };
        if g.plots[vp].is_member(player) {
            return;
        }
        g.vote_of.insert(player, points);
    }
}

fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    let raw = ev.message.trim().to_owned();
    enum ChatAction {
        None,
        CancelSpoiler,
        CorrectGuess,
    }
    let action = {
        let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
            return;
        };
        if g.state != BbMatchState::GtbBuild {
            ChatAction::None
        } else if !g.everyone.contains(&player) {
            if g.active_theme
                .as_ref()
                .is_some_and(|t| raw.eq_ignore_ascii_case(&t.ko) || raw.eq_ignore_ascii_case(&t.en))
            {
                ChatAction::CancelSpoiler
            } else {
                ChatAction::None
            }
        } else if g.current_builder == Some(player) || g.gtb_guessed.contains(&player) {
            ChatAction::CancelSpoiler
        } else if let Some(theme) = &g.active_theme
            && (raw.eq_ignore_ascii_case(&theme.ko) || raw.eq_ignore_ascii_case(&theme.en))
        {
            g.gtb_guessed.push(player);
            let pts = g.gtb_difficulty.max(1);
            *g.gtb_points.entry(player).or_insert(0) += pts;
            if let Some(b) = g.current_builder {
                *g.gtb_points.entry(b).or_insert(0) += pts;
            }
            let guessers_total = g.everyone.len().saturating_sub(1);
            let all_done = g.gtb_guessed.len() >= guessers_total;
            if all_done {
                g.timer = g.timer.min(g.settings.timers.gtb.all_guessed);
            } else {
                g.timer = (g.timer - g.settings.timers.gtb.shortener).max(1);
            }
            ChatAction::CorrectGuess
        } else {
            ChatAction::None
        }
    };
    match action {
        ChatAction::CancelSpoiler => ev.cancelled = true,
        ChatAction::CorrectGuess => {
            ev.cancelled = true;
            inst.send_message(player, &Component::text("정답입니다!"));
        }
        ChatAction::None => {}
    }
}

fn on_tick(inst: &mut Instance, _ev: &mut hk::Tick) {
    let second = {
        let Some(g) = inst.resource_mut::<BuildBattleGame>() else {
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

    let state = inst.resource::<BuildBattleGame>().map(|g| g.state);
    match state {
        Some(BbMatchState::Waiting) => {
            if let Some(g) = inst.resource_mut::<BuildBattleGame>()
                && g.everyone.len() >= g.arena.min_players
            {
                g.state = BbMatchState::Starting;
                g.timer = if g.arena.is_gtb() {
                    g.settings.timers.gtb.lobby
                } else {
                    g.settings.timers.classic.lobby
                };
            }
        }
        Some(BbMatchState::Starting) => {
            let start = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                if g.everyone.len() < g.arena.min_players {
                    g.state = BbMatchState::Waiting;
                    false
                } else {
                    g.timer -= 1;
                    g.timer <= 0
                }
            };
            if start {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| {
                    assign_plots(g);
                    if g.arena.is_gtb() {
                        g.builders = g.join_order.clone();
                        g.round = 0;
                        start_gtb_select(inst, g);
                    } else {
                        let pool = if g.arena.kind == "team" {
                            &g.themes.teams
                        } else {
                            &g.themes.classic
                        };
                        g.theme_choices = pool.iter().take(5).cloned().collect();
                        g.state = BbMatchState::ThemeVote;
                        g.timer = g.settings.timers.classic.theme_vote;
                    }
                });
            }
        }
        Some(BbMatchState::ThemeVote) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| {
                    let chosen = resolve_theme_vote(g);
                    g.active_theme = Some(chosen);
                    enter_build(inst, g);
                });
            }
        }
        Some(BbMatchState::Build) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| begin_plot_vote(inst, g));
            }
        }
        Some(BbMatchState::PlotVote) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| next_plot(inst, g));
            }
        }
        Some(BbMatchState::GtbSelect) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| enter_gtb_build(inst, g));
            }
        }
        Some(BbMatchState::GtbBuild) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| enter_gtb_delay(inst, g));
            }
        }
        Some(BbMatchState::GtbDelay) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                inst.resource_scope(|inst, g: &mut BuildBattleGame| advance_gtb_round(inst, g));
            }
        }
        Some(BbMatchState::Ending) => {
            let done = {
                let g = inst.resource_mut::<BuildBattleGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            if done {
                reset_match(inst);
            }
        }
        None => {}
    }
}

fn assign_plots(g: &mut BuildBattleGame) {
    let team_size = g.arena.team_size();
    for (plot_idx, chunk) in g.join_order.chunks(team_size).enumerate() {
        if plot_idx >= g.plots.len() {
            break;
        }
        for &u in chunk {
            g.plots[plot_idx].members.push(u);
            g.plot_of.insert(u, plot_idx);
        }
    }
}

fn resolve_theme_vote(g: &BuildBattleGame) -> ThemeDef {
    let mut best_idx = 0usize;
    let mut best_cnt = 0usize;
    for idx in 0..g.theme_choices.len() {
        let cnt = g.theme_votes.values().filter(|&&v| v == idx).count();
        if cnt > best_cnt {
            best_cnt = cnt;
            best_idx = idx;
        }
    }
    g.theme_choices
        .get(best_idx)
        .cloned()
        .unwrap_or_else(|| ThemeDef {
            ko: "집".into(),
            en: "House".into(),
        })
}

fn enter_build(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::Build;
    g.timer = if g.arena.kind == "team" {
        g.settings.timers.team.build
    } else {
        g.settings.timers.classic.build
    };
    let members: Vec<(Uuid, [f64; 3])> = g
        .plots
        .iter()
        .filter(|p| !p.members.is_empty())
        .flat_map(|p| {
            let pos = p.teleport_pos();
            p.members.iter().map(move |&u| (u, pos))
        })
        .collect();
    for (u, pos) in members {
        inst.set_game_mode_of(u, 1);
        inst.set_allow_flight(u, true);
        inst.set_flying(u, true);
        inst.teleport(u, pos, None);
    }
}

fn begin_plot_vote(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::PlotVote;
    g.vote_queue = g
        .plots
        .iter()
        .filter(|p| !p.members.is_empty())
        .map(|p| p.index)
        .collect();
    g.voting_plot = None;
    let vote_items: Vec<(usize, ItemStack)> = g
        .options
        .votes
        .iter()
        .take(8)
        .enumerate()
        .map(|(i, v)| {
            (
                i,
                tagged_item(
                    inst,
                    &format!("minecraft:{}", v.icon.to_ascii_lowercase()),
                    1,
                    &format!("vote:{}", v.points),
                    &v.name,
                ),
            )
        })
        .collect();
    let report_item = tagged_item_component(
        inst,
        "minecraft:paper",
        1,
        "report",
        g.messages.get_in("buildbattle", "vote.report", &[]),
    );
    let players: Vec<Uuid> = g.everyone.iter().copied().collect();
    for u in players {
        inst.set_game_mode_of(u, 2);
        inst.set_allow_flight(u, true);
        inst.set_flying(u, true);
        if let Some(inv) = inst.inventory_mut(u) {
            inv.items.fill(ItemStack::EMPTY);
            for (slot, stack) in &vote_items {
                inv.items[*slot] = stack.clone();
            }
            inv.items[8] = report_item.clone();
        }
    }
    next_plot(inst, g);
}

fn next_plot(inst: &mut Instance, g: &mut BuildBattleGame) {
    if let Some(vp) = g.voting_plot {
        let mut total_add = 0;
        let voters: Vec<Uuid> = g.everyone.iter().copied().collect();
        for u in voters {
            if !g.plots[vp].is_member(u) {
                total_add += g.vote_of.get(&u).copied().unwrap_or(3);
            }
        }
        g.plots[vp].points += total_add;
        g.vote_of.clear();
    }
    if g.vote_queue.is_empty() {
        let mut ranked: Vec<usize> = g
            .plots
            .iter()
            .filter(|p| !p.members.is_empty())
            .map(|p| p.index)
            .collect();
        ranked.sort_by(|&a, &b| g.plots[b].points.cmp(&g.plots[a].points));
        if let Some(&best) = ranked.first() {
            cosmetics::on_win(inst, &g.plots[best].members);
        }
        g.ranked_plots = ranked;
        g.state = BbMatchState::Ending;
        g.voting_plot = None;
        g.timer = g.settings.end_time.max(1);
        return;
    }
    let next_idx = g.vote_queue.remove(0);
    g.voting_plot = Some(next_idx);
    g.timer = g.settings.timers.classic.plot_vote;
    let pos = g.plots[next_idx].teleport_pos();
    for &u in &g.everyone {
        inst.teleport(u, pos, None);
    }
}

fn start_gtb_select(inst: &mut Instance, g: &mut BuildBattleGame) {
    let Some(builder) = g.builders.get(g.round).copied() else {
        g.current_builder = None;
        g.state = BbMatchState::Ending;
        g.timer = g.settings.gtb_end_time.max(1);
        return;
    };
    g.current_builder = Some(builder);
    g.gtb_guessed.clear();
    g.gtb_difficulty = 1;
    let pool = g.themes.gtb.of(g.gtb_difficulty);
    let fallback = pool
        .get(g.round % pool.len().max(1))
        .or_else(|| g.themes.classic.first())
        .cloned()
        .unwrap_or_else(|| ThemeDef {
            ko: "집".into(),
            en: "House".into(),
        });
    g.active_theme = Some(fallback);
    g.state = BbMatchState::GtbSelect;
    g.timer = g.settings.timers.gtb.theme_select;

    if let Some(pos) = g
        .plot_of
        .get(&builder)
        .and_then(|&idx| g.plots.get(idx))
        .map(|p| p.teleport_pos())
    {
        for &u in &g.everyone {
            inst.set_game_mode_of(u, 2);
            inst.set_allow_flight(u, true);
            inst.set_flying(u, true);
            inst.teleport(u, pos, None);
        }
    }
}

fn enter_gtb_build(inst: &mut Instance, g: &mut BuildBattleGame) {
    let Some(builder) = g.current_builder else {
        advance_gtb_round(inst, g);
        return;
    };
    if g.active_theme.is_none() {
        let pool = g.themes.gtb.of(g.gtb_difficulty);
        g.active_theme = pool.first().cloned().or_else(|| {
            Some(ThemeDef {
                ko: "집".into(),
                en: "House".into(),
            })
        });
    }
    g.state = BbMatchState::GtbBuild;
    g.timer = g.settings.timers.gtb.build;
    if let Some(pos) = g
        .plot_of
        .get(&builder)
        .and_then(|&idx| g.plots.get(idx))
        .map(|p| p.teleport_pos())
    {
        for &u in &g.everyone {
            let mode = if u == builder { 1 } else { 2 };
            inst.set_game_mode_of(u, mode);
            inst.set_allow_flight(u, true);
            inst.set_flying(u, true);
            inst.teleport(u, pos, None);
        }
    }
}

fn enter_gtb_delay(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.state = BbMatchState::GtbDelay;
    g.timer = g.settings.timers.gtb.delay.max(1);
    if let Some(b) = g.current_builder {
        inst.set_game_mode_of(b, 2);
    }
    if let Some(theme) = &g.active_theme {
        let msg = Component::text(format!("주제: {} ({})", theme.ko, theme.en));
        for &u in &g.everyone {
            inst.send_message(u, &msg);
        }
    }
}

fn advance_gtb_round(inst: &mut Instance, g: &mut BuildBattleGame) {
    g.round += 1;
    if g.round < g.builders.len() {
        start_gtb_select(inst, g);
    } else {
        g.current_builder = None;
        g.state = BbMatchState::Ending;
        g.timer = g.settings.gtb_end_time.max(1);
        let best = g.gtb_points.iter().max_by_key(|&(&u, &points)| (points, u));
        cosmetics::on_win(inst, best.map(|(&u, _)| u).as_slice());
    }
}

fn reset_match(inst: &mut Instance) {
    for u in inst.players() {
        inst.set_allow_flight(u, false);
        inst.set_flying(u, false);
        inst.transfer(u, "lobby-1");
    }
    inst.resource_scope(|inst, g: &mut BuildBattleGame| {
        let default_floor = g.settings.default_floor.clone();
        for plot in &mut g.plots {
            plot.reset(inst, &default_floor);
            plot.members.clear();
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
        g.reported_plots.clear();
        g.ranked_plots.clear();
        g.gtb_points.clear();
        g.builders.clear();
        g.round = 0;
        g.current_builder = None;
        g.gtb_difficulty = 1;
        g.gtb_guessed.clear();
        g.tick_accum = 0;
    });
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<BuildBattleGame>().map_or_else(
        || Component::text("BuildBattle"),
        |g| {
            Component::text(format!(
                "[빌드 배틀] {} ({:?}, 참여자 {}명)",
                g.arena.name,
                g.state,
                g.everyone.len()
            ))
        },
    );
    inst.send_message(player, &text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_types::BlockPos;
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
    }

    #[test]
    fn buildbattle_classic_voting_floor_and_gtb_guess() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        // Override arena plots into local coords around chunk (0, 0) so BlockPos edits stay in loaded chunks.
        let mut game = load_arena(&root.join("content"), "duo1").unwrap();
        game.arena.kind = "classic".into();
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
        let s = setup();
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
        });
        assert_eq!(
            inst.block_table().blocks
                [inst.block_table().info(inst.block(BlockPos::new(4, 64, 4))).block as usize]
                .name,
            "minecraft:quartz_block"
        );

        // Voting: p2 votes 6 for plot 0; plot 1 gets default 3 from p1.
        inst.resource_scope(|inst, g: &mut BuildBattleGame| g.begin_plot_vote_for_test(inst));
        // Report item is granted in slot 8 and marks the currently voted plot.
        assert_eq!(
            read_tag(&inst.inventory(p1).unwrap().items[8]).as_deref(),
            Some("report")
        );
        if let Some(inv) = inst.inventory_mut(p1) {
            inv.selected = 8;
        }
        let mut report = hk::Interact {
            player: p1,
            action: hk::InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut report);
        assert!(report.cancelled);
        assert!(
            inst.resource::<BuildBattleGame>()
                .unwrap()
                .reported_plots
                .contains(&0)
        );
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
        let mut inst = Instance::new(sim_ctx(), "bb-gtb", tpl, ([4.0, 65.0, 4.0], 0.0), &setup());
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(101);
        let p2 = Uuid::from_u128(102);
        let spec = Uuid::from_u128(103);
        attach(&mut inst, p1, "GtbOne");
        attach(&mut inst, p2, "GtbTwo");
        // Third joiner exceeds max_players -> spectates cleanly.
        attach(&mut inst, spec, "GtbSpec");
        assert_eq!(inst.game_mode(spec), Some(3));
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
            &setup(),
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
        classic.arena.kind = "classic".into();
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
            &setup(),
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
}
