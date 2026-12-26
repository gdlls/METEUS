//! The Bridge match logic (`Waiting -> Starting -> Playing -> Ending`):
//! team balancing, 10 level-unlocked kits, armor dyeing, build region limits, bow cooldown,
//! portal scoring, cage open/close, and periodic placed-block reset.

pub mod content;

use content::{
    BridgeArena, BridgeBox, BridgeContent, BridgeKit, BridgeSettings, level, team_korean, team_label,
    team_leather_rgb, team_terracotta_name, team_text_color,
};
use mc_data::blocks::BlockState;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::minigame::{
    self as mg, Boards, Button, Finish, MatchResult, MemberResult, Outcome, Rotation, SideResult, Standing,
    TeamTag,
};
use meteus_hub::{cosmetics, matchflow};
use meteus_hub::{runtime::now_ms, sound};
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::instance::frost::FrostRules;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::profile::SimProfile;
use platform_db::economy::CounterOp;
use platform_ui::lang::Messages;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// Who hit whom last, and when.
    pub last_hit: HashMap<Uuid, (Uuid, u64)>,
    pub bow_cooldown_until_tick: HashMap<Uuid, u64>,
    pub winner_base: Option<usize>,
    pending_heal: HashMap<Uuid, f32>,
    tick_accum: u64,
    arenas: BTreeMap<String, BridgeArena>,
    kit_order: Vec<String>,
    rotation: Rotation,
    boards: Boards,
    match_id: Uuid,
    started_at_ms: i64,
    /// Everyone who was in a base at the start (also those who left since), for the record.
    lineup: HashMap<Uuid, usize>,
    /// Experience earned this match.
    xp: HashMap<Uuid, i64>,
    /// Players standing in their own portal: since when and in which round.
    own_portal: HashMap<Uuid, (u64, i32)>,
    waiting_notice: i32,
    bar_shown: Option<BridgeMatchState>,
    /// The cages are closed for the first time: the match opens with them.
    opening: bool,
}

/// A hit counts for the kill this long.
const KILL_CREDIT_TICKS: u64 = 200;
/// Seconds without a move or a look around, in a countdown and while waiting for players.
const IDLE_STARTING: i32 = 90;
const IDLE_WAITING: i32 = 300;

const BAR_ID: Uuid = Uuid::from_u128(0x6272_6964_6765_4000_8000_0000_0000_0001);
/// Falling this low while waiting brings a player back (the bottom of the world plus two).
const WAITING_VOID_Y: f64 = -62.0;

impl BridgeGame {
    pub fn new(content: BridgeContent, arena_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let arena = content
            .arenas
            .get(arena_id)
            .cloned()
            .ok_or_else(|| format!("unknown bridge arena `{arena_id}`"))?;
        let default_kit_id = content.default_kit().id.clone();
        let mut game = Self {
            settings: content.settings,
            border: BridgeBox::from_corners(&arena.border),
            arena: arena.clone(),
            default_kit_id,
            kits: content.kits.into_iter().collect(),
            messages,
            state: BridgeMatchState::Waiting,
            timer: 0,
            reset_countdown: 0,
            round: 0,
            areas: Vec::new(),
            portals: Vec::new(),
            cages: Vec::new(),
            cage_floors: Vec::new(),
            bases: Vec::new(),
            points: Vec::new(),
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
            arenas: content.arenas,
            kit_order: content.kit_order,
            rotation: Rotation::default(),
            boards: Boards::default(),
            match_id: Uuid::nil(),
            started_at_ms: 0,
            lineup: HashMap::new(),
            xp: HashMap::new(),
            own_portal: HashMap::new(),
            waiting_notice: 0,
            bar_shown: None,
            opening: false,
        };
        game.set_arena(arena);
        Ok(game)
    }

    fn frost_rules(&self) -> FrostRules {
        let f = &self.settings.frost;
        FrostRules {
            ice_ball_damage: f.ice_ball_damage,
            ice_ball_freeze: f.ice_ball_freeze_seconds * 20,
            crack_ticks: f.brittle_ice_crack_ticks,
            keep_cracking: true,
            // Every team wears dyed leather.
            leather_protects: false,
        }
    }

    fn set_arena(&mut self, arena: BridgeArena) {
        let n = arena.bases.len();
        self.border = BridgeBox::from_corners(&arena.border);
        self.areas = arena
            .bases
            .iter()
            .map(|b| BridgeBox::from_corners(&b.area))
            .collect();
        self.portals = arena
            .bases
            .iter()
            .map(|b| BridgeBox::from_corners(&b.portal))
            .collect();
        self.cages = arena
            .bases
            .iter()
            .map(|b| b.cage.as_ref().map(BridgeBox::from_corners))
            .collect();
        self.cage_floors = vec![BlockState::AIR; n];
        self.bases = vec![Vec::new(); n];
        self.points = vec![0; n];
        self.arena = arena;
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("bridge", key, args)
    }

    /// To everyone in the match and watching it.
    pub fn broadcast(&self, inst: &Instance, msg: &Component) {
        inst.broadcast_message(msg);
    }

    fn label(&self, base: usize) -> Placeholder {
        Placeholder::Component(team_label(&self.arena.bases[base].color))
    }

    fn score_line(&self) -> String {
        let parts: Vec<String> = self.points.iter().map(i32::to_string).collect();
        parts.join(" - ")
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
        self.opening = false;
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
        if self.rotation.active() {
            inst.reset_sections_to_template();
        }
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
        self.lineup.clear();
        self.xp.clear();
        self.own_portal.clear();
        self.waiting_notice = 0;
        self.opening = false;
        self.rotation.match_over();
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

/// `bridge` plays the 1v1 arenas in turn, `bridge-2v2` and `bridge-4v4` the larger ones.
pub fn init_default(inst: &mut Instance) {
    let dir = find_content_dir();
    let group = mg::instance_mode(inst.name()).unwrap_or("1v1").to_owned();
    let loaded = BridgeContent::load_dir(&dir.join("bridge")).and_then(|c| {
        let ids: Vec<String> = c
            .arenas
            .iter()
            .filter(|(_, a)| a.group() == group)
            .map(|(id, _)| id.clone())
            .collect();
        let first = ids
            .first()
            .ok_or_else(|| format!("no bridge arenas for `{group}`"))?;
        let msgs = Arc::new(Messages::load_dir(&dir.join("lang"))?);
        let mut g = BridgeGame::new(c, first, msgs)?;
        inst.use_map(&g.arena.world)?;
        inst.set_frost_rules(g.frost_rules());
        g.rotation = Rotation::new(ids);
        Ok(g)
    });
    match loaded {
        Ok(g) => inst.insert_resource(g),
        Err(e) => tracing::error!("bridge init failed: {e}"),
    }
}

/// The instances of a full server: one per team size.
pub fn setups() -> Vec<(String, Setup)> {
    ["bridge", "bridge-2v2", "bridge-4v4"]
        .into_iter()
        .map(|n| (n.to_owned(), setup()))
        .collect()
}

pub fn load_arena(content_dir: &Path, arena_id: &str) -> Result<BridgeGame, String> {
    let c = BridgeContent::load_dir(&content_dir.join("bridge"))?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    BridgeGame::new(c, arena_id, msgs)
}

pub fn install(reg: &mut Registry) {
    matchflow::install(reg);
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_move);
    reg.hooks.block_place.on(on_block_place);
    reg.hooks.block_break.on(on_block_break);
    reg.hooks.shoot_bow.on(on_shoot_bow);
    reg.hooks.player_launch_projectile.on(on_launch_projectile);
    reg.hooks.damage.on(on_damage);
    reg.hooks.death.on(on_death);
    reg.hooks.tick.on(on_tick);
    reg.hooks.interact.on(on_interact);
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.chat.on(on_chat);
    // Every round hands out a full kit: nothing is dropped, picked up or traded.
    reg.hooks.item_drop.on(|_, ev| ev.cancelled = true);
    reg.hooks.item_pickup.on(|_, ev| ev.cancelled = true);
    reg.hooks.command.on(|inst, ev| {
        let Some((allowed, blocked)) = inst.resource::<BridgeGame>().and_then(|g| {
            (g.state == BridgeMatchState::Playing && g.base_of(ev.player).is_some()).then(|| {
                (
                    g.settings.commands_allowed_in_game.clone(),
                    g.msg("game.command-blocked", &[]),
                )
            })
        }) else {
            return;
        };
        if !mg::command_allowed(inst, ev.player, &ev.line, &allowed, &["bridge", "tb"]) {
            ev.cancelled = true;
            inst.send_message(ev.player, &blocked);
        }
    });

    let t = &mut reg.commands;
    for cmd in ["bridge", "tb"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
        let leave = t.literal(node, "leave");
        t.executes(leave, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
        let kit = t.literal(node, "kit");
        t.executes(kit, CommandFn(|inst, u, _| open_kits(inst, u)));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
}

fn choosing(g: &BridgeGame, player: Uuid) -> bool {
    matches!(g.state, BridgeMatchState::Waiting | BridgeMatchState::Starting) && g.everyone.contains(&player)
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    if let Some(action) = mg::tool_action(inst, ev) {
        ev.cancelled = true;
        match action.as_str() {
            "kit" => open_kits(inst, player),
            "base" => open_bases(inst, player),
            "leave" => mg::send_to_lobby(inst, player),
            _ => {}
        }
        return;
    }
    // Waiting players, spectators and finished matches leave the map alone.
    if !inst
        .resource::<BridgeGame>()
        .is_some_and(|g| g.state == BridgeMatchState::Playing && g.base_of(player).is_some())
    {
        ev.cancelled = true;
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let player = ev.player;
    if let Some(action) = mg::clicked_button(inst, ev) {
        ev.cancelled = true;
        match action.split_once(':') {
            Some(("kit", id)) => choose_kit(inst, player, id),
            Some(("base", n)) => {
                if let Ok(base) = n.parse() {
                    choose_base(inst, player, base);
                }
            }
            _ => inst.close_display(player, ev.container),
        }
        return;
    }
    if !inst
        .resource::<BridgeGame>()
        .is_some_and(|g| g.state == BridgeMatchState::Playing && g.base_of(player).is_some())
    {
        ev.cancelled = true;
    }
}

// ---- kits and bases --------------------------------------------------------------------------------

fn kit_lock(g: &BridgeGame, kit: &BridgeKit) -> Component {
    match kit.unlock.kind.as_str() {
        "level" => {
            let level = kit.unlock.level.unwrap_or(0).to_string();
            g.msg("menu.kits.need-level", &[("level", Placeholder::Text(level))])
        }
        "rank" => {
            let rank = kit.unlock.rank.clone().unwrap_or_default();
            g.msg("menu.kits.need-rank", &[("rank", Placeholder::Text(rank))])
        }
        _ => Component::text(""),
    }
}

fn open_kits(inst: &mut Instance, player: Uuid) {
    let level = level(mg::stat(inst, player, "bridge", "xp"));
    let rank = mg::rank(inst, player);
    let Some((title, buttons)) = inst
        .resource::<BridgeGame>()
        .filter(|g| choosing(g, player))
        .map(|g| {
            let body = g.msg(
                "menu.kits.body",
                &[("level", Placeholder::Text(level.to_string()))],
            );
            let mut buttons: Vec<Button> = g
                .kit_order
                .iter()
                .filter_map(|id| g.kits.get(id))
                .map(|kit| {
                    let key = if g.kit_for(player).id == kit.id {
                        "menu.kits.chosen"
                    } else if kit.is_unlocked(rank, level) {
                        "menu.kits.entry"
                    } else {
                        "menu.kits.locked"
                    };
                    let label = g.msg(
                        key,
                        &[
                            ("kit", Placeholder::Text(kit.name.clone())),
                            ("lock", Placeholder::Component(kit_lock(g, kit))),
                        ],
                    );
                    Button::new(&kit.icon, label, format!("kit:{}", kit.id))
                        .lore(Component::text(kit.description.clone()).color(mc_text::Named::Gray))
                        .lore(body.clone())
                })
                .collect();
            buttons.push(Button::new("barrier", g.msg("menu.close", &[]), "close"));
            (g.msg("menu.kits.title", &[]), buttons)
        })
    else {
        return;
    };
    mg::open_buttons(inst, player, title, buttons);
}

fn choose_kit(inst: &mut Instance, player: Uuid, id: &str) {
    let level = level(mg::stat(inst, player, "bridge", "xp"));
    let rank = mg::rank(inst, player);
    let Some((unlocked, msg)) = inst.resource_mut::<BridgeGame>().and_then(|g| {
        if !choosing(g, player) {
            return None;
        }
        let kit = g.kits.get(id)?.clone();
        let name = Placeholder::Text(kit.name.clone());
        if !kit.is_unlocked(rank, level) {
            let lock = Placeholder::Component(kit_lock(g, &kit));
            return Some((false, g.msg("kit.locked", &[("kit", name), ("lock", lock)])));
        }
        g.chosen_kit.insert(player, kit.id);
        Some((true, g.msg("kit.chosen", &[("kit", name)])))
    }) else {
        return;
    };
    inst.send_message(player, &msg);
    if unlocked {
        sound::click(inst, player);
        open_kits(inst, player);
    } else {
        sound::deny(inst, player);
    }
}

fn open_bases(inst: &mut Instance, player: Uuid) {
    let Some((title, buttons)) = inst
        .resource::<BridgeGame>()
        .filter(|g| choosing(g, player))
        .map(|g| {
            let mut buttons: Vec<Button> = (0..g.arena.bases.len())
                .map(|b| {
                    let count = g.wanted_base.values().filter(|&&w| w == b).count();
                    let key = if g.wanted_base.get(&player) == Some(&b) {
                        "menu.bases.mine"
                    } else {
                        "menu.bases.entry"
                    };
                    let label = g.msg(
                        key,
                        &[
                            ("base", g.label(b)),
                            ("count", Placeholder::Text(count.to_string())),
                            ("max", Placeholder::Text(g.arena.team_size.to_string())),
                        ],
                    );
                    let icon = team_terracotta_name(&g.arena.bases[b].color, &g.settings.block_material);
                    Button::new(&icon, label, format!("base:{b}"))
                })
                .collect();
            buttons.push(Button::new("barrier", g.msg("menu.close", &[]), "close"));
            (g.msg("menu.bases.title", &[]), buttons)
        })
    else {
        return;
    };
    mg::open_buttons(inst, player, title, buttons);
}

fn choose_base(inst: &mut Instance, player: Uuid, base: usize) {
    let Some((chosen, msg)) = inst.resource_mut::<BridgeGame>().and_then(|g| {
        if !choosing(g, player) || base >= g.arena.bases.len() {
            return None;
        }
        let taken = g
            .wanted_base
            .iter()
            .filter(|&(&u, &b)| b == base && u != player)
            .count();
        if taken >= g.arena.team_size {
            return Some((false, g.msg("base.full", &[])));
        }
        g.wanted_base.insert(player, base);
        Some((true, g.msg("base.chosen", &[("base", g.label(base))])))
    }) else {
        return;
    };
    inst.send_message(player, &msg);
    if chosen {
        sound::click(inst, player);
        open_bases(inst, player);
    } else {
        sound::deny(inst, player);
    }
}

// ---- joining and leaving ---------------------------------------------------------------------------

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    admit(inst, ev.player);
}

/// Seats a player in the next match, or lets them watch when it runs or is full.
fn admit(inst: &mut Instance, player: Uuid) {
    enum JoinMode {
        Play([f64; 3], (f32, f32)),
        Spectate([f64; 3], (f32, f32)),
    }
    // Between two matches the next arena is not there yet: they take their seat with it.
    if let Some(messages) = inst
        .resource::<BridgeGame>()
        .filter(|g| g.rotation.due())
        .map(|g| g.messages.clone())
    {
        matchflow::keep(inst, &messages, player);
        matchflow::make_ghost(inst, &messages, player);
        return;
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
            let s = &g.arena.spectator;
            JoinMode::Spectate([s.x, s.y, s.z], (s.yaw, s.pitch))
        }
    }) else {
        return;
    };
    match mode {
        JoinMode::Play(pos, rot) => {
            matchflow::seat(inst, player);
            inst.set_game_mode_of(player, 2);
            inst.set_max_health(player, 20.0);
            inst.set_health(player, 20.0);
            inst.clear_player_effects(player);
            inst.teleport(player, pos, Some(rot));
            let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
                let tools = [
                    (0, "nether_star", "kit"),
                    (1, "white_wool", "base"),
                    (8, "red_bed", "leave"),
                ]
                .map(|(slot, icon, action)| {
                    let name = g.msg(&format!("item.{action}"), &[]);
                    (slot, mg::action_item(inst, icon, 1, action, name))
                });
                if let Some(inv) = inst.inventory_mut(player) {
                    inv.items.fill(ItemStack::EMPTY);
                    for (slot, item) in tools {
                        inv.items[slot] = item;
                    }
                }
                g.bar_shown = None;
                announce_count(inst, g, player, "game.joined");
            });
            mg::join_sound(inst, player);
        }
        JoinMode::Spectate(pos, rot) => {
            inst.teleport(player, pos, Some(rot));
            if let Some((messages, over, watching)) = inst.resource_mut::<BridgeGame>().map(|g| {
                g.bar_shown = None;
                let over = g.state == BridgeMatchState::Ending;
                (g.messages.clone(), over, g.msg("game.spectating", &[]))
            }) {
                matchflow::arrive_late(inst, &messages, player, over, &watching);
            }
        }
    }
    let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
        refresh_board(inst, g, player);
        if g.state == BridgeMatchState::Playing {
            tag_teams(inst, g);
        }
    });
}

/// "name joined/left (count/max)".
fn announce_count(inst: &Instance, g: &BridgeGame, player: Uuid, key: &str) {
    let name = inst.player_name(player).unwrap_or("Player").to_owned();
    g.broadcast(
        inst,
        &g.msg(
            key,
            &[
                ("name", Placeholder::Text(name)),
                ("count", Placeholder::Text(g.everyone.len().to_string())),
                ("max", Placeholder::Text(g.arena.slots().to_string())),
            ],
        ),
    );
}

/// Coloured team tags over the heads.
fn tag_teams(inst: &mut Instance, g: &BridgeGame) {
    let tags: Vec<TeamTag> = g
        .arena
        .bases
        .iter()
        .zip(&g.bases)
        .enumerate()
        .map(|(i, (base, members))| {
            let color = team_text_color(&base.color);
            TeamTag {
                id: format!("tb{i}"),
                prefix: Component::text(format!("[{}] ", team_korean(&base.color))).color(color),
                color,
                members: members.clone(),
            }
        })
        .collect();
    mg::show_team_tags(inst, &tags);
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let forfeit_winner = inst.resource_scope(|inst, g: &mut BridgeGame| {
        let was_participant = g.everyone.remove(&player);
        for b in &mut g.bases {
            b.retain(|&u| u != player);
        }
        g.chosen_kit.remove(&player);
        g.wanted_base.remove(&player);
        // Their kills, deaths and goals stay for the record; nobody is credited to a leaver.
        g.last_hit.remove(&player);
        g.last_hit.retain(|_, (by, _)| *by != player);
        g.bow_cooldown_until_tick.remove(&player);
        g.pending_heal.remove(&player);
        g.own_portal.remove(&player);
        g.boards.forget(player);
        if was_participant {
            announce_count(inst, g, player, "game.left");
        }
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
    if let Some(Some(winner)) = forfeit_winner {
        end_match(inst, winner);
    }
}

/// With several players in a team, chat goes to the team; `!` reaches everyone.
fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    if ev.cancelled || !mg::in_local_chat(inst, player) {
        return;
    }
    let Some((scope, to, line)) = inst.resource::<BridgeGame>().and_then(|g| {
        if g.state != BridgeMatchState::Playing || g.arena.team_size < 2 {
            return None;
        }
        let base = g.base_of(player)?;
        Some(match ev.message.strip_prefix('!') {
            Some(rest) => (g.msg("chat.all", &[]), inst.players(), rest.trim().to_owned()),
            None => (g.msg("chat.team", &[]), g.bases[base].clone(), ev.message.clone()),
        })
    }) else {
        return;
    };
    if mg::scoped_chat(inst, player, &line, &scope, &to) {
        ev.cancelled = true;
    }
}

fn on_block_place(inst: &mut Instance, ev: &mut hk::BlockPlace) {
    let allow = inst.resource::<BridgeGame>().is_some_and(|g| {
        g.state == BridgeMatchState::Playing && g.reset_countdown == 0 && g.can_build(ev.pos)
    });
    if !allow {
        ev.cancelled = true;
        refuse_build(inst, ev.player);
        return;
    }
    let original = inst.block(ev.pos);
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        g.remember_block(ev.pos, original);
    }
}

fn refuse_build(inst: &mut Instance, player: Uuid) {
    if let Some(msg) = inst
        .resource::<BridgeGame>()
        .filter(|g| g.state == BridgeMatchState::Playing)
        .map(|g| g.msg("game.cannot-build", &[]))
    {
        mg::action_bar(inst, player, &msg);
    }
}

fn on_block_break(inst: &mut Instance, ev: &mut hk::BlockBreak) {
    let allow = inst.resource::<BridgeGame>().is_some_and(|g| {
        g.state == BridgeMatchState::Playing && g.reset_countdown == 0 && g.can_build(ev.pos)
    });
    if !allow {
        ev.cancelled = true;
        refuse_build(inst, ev.player);
        return;
    }
    ev.drop_items = false;
    let original = inst.block(ev.pos);
    if let Some(g) = inst.resource_mut::<BridgeGame>() {
        g.remember_block(ev.pos, original);
    }
}

/// A shot every few seconds (the kit's cooldown), none outside a running round.
fn on_shoot_bow(inst: &mut Instance, ev: &mut hk::ShootBow) {
    let tick = inst.ticks();
    let player = ev.player;
    enum Shot {
        Refused,
        Wait(Box<Component>),
        Fired(i32),
    }
    let Some(shot) = inst.resource_mut::<BridgeGame>().map(|g| {
        if g.state != BridgeMatchState::Playing || g.reset_countdown > 0 {
            return Shot::Refused;
        }
        let until = g.bow_cooldown_until_tick.get(&player).copied().unwrap_or(0);
        if tick < until {
            let seconds = (until - tick).div_ceil(20).to_string();
            return Shot::Wait(Box::new(
                g.msg("game.bow-cooldown", &[("seconds", Placeholder::Text(seconds))]),
            ));
        }
        let ticks = g.bow_cooldown_secs(player).max(0) * 20;
        g.bow_cooldown_until_tick.insert(player, tick + ticks as u64);
        Shot::Fired(ticks)
    }) else {
        return;
    };
    match shot {
        Shot::Refused => ev.cancelled = true,
        Shot::Wait(msg) => {
            ev.cancelled = true;
            mg::action_bar(inst, player, &msg);
        }
        Shot::Fired(ticks) => set_bow_cooldown(inst, player, ticks),
    }
}

fn on_launch_projectile(inst: &mut Instance, ev: &mut hk::PlayerLaunchProjectile) {
    if inst.item_table().info(ev.item.item).name == "minecraft:ice_ball" {
        let ticks = inst
            .resource::<BridgeGame>()
            .map_or(0, |g| g.settings.frost.ice_ball_cooldown_ticks);
        inst.set_cooldown(ev.player, ev.item.item, ticks);
    }
}

fn set_bow_cooldown(inst: &mut Instance, player: Uuid, ticks: i32) {
    if let Some(bow) = inst.item_table().get("minecraft:bow") {
        inst.set_cooldown(player, bow, ticks);
    }
}

fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    let now = inst.ticks();
    let cancel = inst.resource::<BridgeGame>().is_some_and(|g| {
        if g.state != BridgeMatchState::Playing || g.reset_countdown > 0 {
            return true;
        }
        let Some(victim_base) = g.base_of(ev.victim) else {
            return true;
        };
        if !g.settings.fall_damage && ev.damage_type == "minecraft:fall"
            || ev.damage_type == "minecraft:drown"
        {
            return true;
        }
        // Only a player of another base hits: no teammate, no own arrow, nobody who is not playing.
        ev.attacker
            .is_some_and(|att| g.base_of(att).is_none_or(|b| b == victim_base))
    });
    if cancel {
        ev.cancelled = true;
    } else if let Some(att) = ev.attacker
        && let Some(g) = inst.resource_mut::<BridgeGame>()
    {
        g.last_hit.insert(ev.victim, (att, now));
        if ev.damage_type == "minecraft:arrow" {
            let left = inst.health(ev.victim).unwrap_or(0.0) - ev.final_damage;
            let name = inst.player_name(ev.victim).unwrap_or("Player").to_owned();
            if left > 0.0
                && let Some(g) = inst.resource::<BridgeGame>()
            {
                let hearts = format!("{:.1}", left / 2.0);
                let msg = g.msg(
                    "game.bow-hit",
                    &[
                        ("victim", Placeholder::Text(name)),
                        ("hearts", Placeholder::Text(hearts)),
                    ],
                );
                inst.send_message(att, &msg);
            }
        }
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
    let tick = inst.ticks();
    let action = inst.resource::<BridgeGame>().and_then(|g| {
        if g.state != BridgeMatchState::Playing {
            return (ev.to[1] < WAITING_VOID_Y).then_some(MoveOutcome::Waiting);
        }
        if g.reset_countdown > 0 {
            return None;
        }
        let own = g.base_of(player)?;
        // The build limit is no ceiling: some cages stand above it.
        let level = [ev.to[0], ev.to[1].min(f64::from(g.border.max_y)), ev.to[2]];
        if !g.border.contains_pos(level, 2.0) {
            return Some(MoveOutcome::Respawn);
        }
        for (idx, portal) in g.portals.iter().enumerate() {
            if idx != own && portal.contains_pos(ev.to, 0.25) && !g.bases[idx].is_empty() {
                return Some(MoveOutcome::Score { own, into: idx });
            }
        }
        if g.portals[own].contains_pos(ev.to, 0.0) {
            return (!g.own_portal.contains_key(&player)).then_some(MoveOutcome::OwnPortal);
        }
        None
    });
    match action {
        Some(MoveOutcome::Respawn) => respawn_player(inst, player),
        Some(MoveOutcome::Score { own, into }) => score_goal(inst, player, own, into),
        Some(MoveOutcome::OwnPortal) => {
            if let Some(msg) = inst.resource_mut::<BridgeGame>().map(|g| {
                g.own_portal.insert(player, (tick, g.round));
                g.msg("game.own-portal", &[])
            }) {
                inst.send_message(player, &msg);
            }
        }
        Some(MoveOutcome::Waiting) => {
            if let Some((pos, rot)) = inst.resource::<BridgeGame>().map(|g| {
                let w = &g.arena.waiting;
                ([w.x, w.y, w.z], (w.yaw, w.pitch))
            }) {
                inst.teleport(player, pos, Some(rot));
            }
        }
        None => {}
    }
}

enum MoveOutcome {
    Respawn,
    Score { own: usize, into: usize },
    OwnPortal,
    Waiting,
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
            wait_second(inst);
        }
        Some(BridgeMatchState::Starting) => {
            let go = inst.resource_scope(|inst, g: &mut BridgeGame| starting_second(inst, g));
            if go == Some(true) {
                inst.resource_scope(|inst, g: &mut BridgeGame| start_match(inst, g));
            }
        }
        Some(BridgeMatchState::Playing) => {
            let _ = inst.resource_scope(|inst, g: &mut BridgeGame| round_notices(inst, g));
            leave_own_portals(inst);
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
                inst.resource_scope(|inst, g: &mut BridgeGame| {
                    open_all_cages(inst, g);
                    g.opening = false;
                    for &u in g.bases.iter().flatten() {
                        mg::start_sound(inst, u);
                    }
                });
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
            if let Some((messages, left)) = inst
                .resource::<BridgeGame>()
                .map(|g| (g.messages.clone(), g.timer))
            {
                matchflow::ending_second(inst, &messages, left);
            }
            if close_now {
                matchflow::go_home(inst);
                inst.resource_scope(|inst, g: &mut BridgeGame| g.reset_for_next_match(inst));
            }
        }
        _ => {}
    }
    if let Some((messages, waiting, limit)) = inst.resource::<BridgeGame>().and_then(|g| {
        let limit = match g.state {
            BridgeMatchState::Waiting => IDLE_WAITING,
            BridgeMatchState::Starting => IDLE_STARTING,
            _ => return None,
        };
        Some((
            g.messages.clone(),
            g.everyone.iter().copied().collect::<Vec<_>>(),
            limit,
        ))
    }) {
        matchflow::idle_second(inst, &messages, &waiting, limit);
    }
    let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
        for u in inst.players() {
            refresh_board(inst, g, u);
        }
        refresh_bar(inst, g);
    });
}

/// Waiting: the next arena once everyone from the last match is gone, then the countdown.
fn wait_second(inst: &mut Instance) {
    let players = inst.players();
    let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
        if let Some(id) = g.rotation.next_arena(inst)
            && let Some(next) = g.arenas.get(&id).cloned()
        {
            match inst.use_map(&next.world) {
                Ok(()) => g.set_arena(next),
                Err(e) => tracing::error!("bridge arena {id}: {e}"),
            }
        }
    });
    let Some((room, unseated)) = inst.resource_mut::<BridgeGame>().map(|g| {
        let unseated: Vec<Uuid> = players.into_iter().filter(|u| !g.everyone.contains(u)).collect();
        (g.arena.slots().saturating_sub(g.everyone.len()), unseated)
    }) else {
        return;
    };
    let ready = inst
        .resource_scope(|inst, g: &mut BridgeGame| g.rotation.strays(inst, &unseated, room))
        .unwrap_or_default();
    for u in ready {
        admit(inst, u);
    }
    let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
        if g.everyone.len() >= g.arena.min_players {
            g.state = BridgeMatchState::Starting;
            g.timer = if g.everyone.len() >= g.arena.slots() {
                g.settings.start_on_full
            } else {
                g.settings.waiting_time
            };
            g.broadcast(inst, &g.msg("game.enough", &[]));
        } else if !g.everyone.is_empty() {
            g.waiting_notice -= 1;
            if g.waiting_notice <= 0 {
                g.waiting_notice = 45;
                waiting_message(inst, g);
            }
        }
    });
}

fn waiting_message(inst: &Instance, g: &BridgeGame) {
    let min = Placeholder::Text(g.arena.min_players.to_string());
    g.broadcast(inst, &g.msg("game.waiting", &[("min", min)]));
}

/// One second of the countdown; true when it is over.
fn starting_second(inst: &mut Instance, g: &mut BridgeGame) -> bool {
    if g.everyone.len() < g.arena.min_players {
        g.state = BridgeMatchState::Waiting;
        g.waiting_notice = 45;
        waiting_message(inst, g);
        return false;
    }
    if g.everyone.len() >= g.arena.slots() && g.timer > g.settings.start_on_full {
        g.timer = g.settings.start_on_full;
        let seconds = Placeholder::Text(g.timer.to_string());
        g.broadcast(inst, &g.msg("game.start-in", &[("seconds", seconds)]));
    }
    g.timer -= 1;
    if (1..=5).contains(&g.timer) {
        for &u in &g.everyone {
            mg::countdown(inst, &g.messages, u, g.timer, &Component::text(""));
        }
    }
    g.timer <= 0
}

/// The round reset countdown and the last two minutes.
fn round_notices(inst: &mut Instance, g: &BridgeGame) {
    let seconds = |n: i32| [("seconds", Placeholder::Text(n.to_string()))];
    if g.reset_countdown > 0 {
        // The goal's title stands for the first seconds of a reset.
        if !g.opening && g.reset_countdown > 3 {
            return;
        }
        let title = g.msg(if g.opening { "title.opening" } else { "title.reset" }, &[]);
        let sub = g.msg("title.reset-sub", &seconds(g.reset_countdown));
        for &u in &g.everyone {
            mg::title(inst, u, &title, &sub, (0, 22, 4));
            if g.reset_countdown <= 3 {
                mg::countdown_sound(inst, u, g.reset_countdown);
            }
        }
        if g.reset_countdown == 1 {
            g.broadcast(inst, &g.msg("game.reset-run", &[]));
        }
    } else if matches!(g.timer, 120 | 60 | 30) {
        let title = g.msg("title.time-left", &[]);
        let left = Placeholder::Text(mg::clock(g.timer));
        let sub = g.msg("title.time-left-sub", &[("time", left)]);
        for &u in &g.everyone {
            mg::title(inst, u, &title, &sub, (10, 70, 20));
        }
    } else if (1..=10).contains(&g.timer) {
        let line = g.msg("bar.last-seconds", &seconds(g.timer));
        for &u in &g.everyone {
            mg::action_bar(inst, u, &line);
            mg::countdown_sound(inst, u, g.timer);
        }
    }
}

/// Whoever stays in their own portal for three seconds goes back to the base.
fn leave_own_portals(inst: &mut Instance) {
    let tick = inst.ticks();
    let stuck: Vec<Uuid> = {
        let Some(g) = inst.resource::<BridgeGame>() else {
            return;
        };
        g.own_portal
            .iter()
            .filter(|(_, (since, _))| tick.saturating_sub(*since) >= 60)
            .map(|(&u, _)| u)
            .collect()
    };
    for u in stuck {
        let pos = inst.position(u);
        let still = inst.resource_mut::<BridgeGame>().is_some_and(|g| {
            let Some((_, round)) = g.own_portal.remove(&u) else {
                return false;
            };
            round == g.round
                && g.reset_countdown == 0
                && g.base_of(u)
                    .zip(pos)
                    .is_some_and(|(b, p)| g.portals[b].contains_pos(p, 1.0))
        });
        if still {
            respawn_player(inst, u);
        }
    }
}

/// The boss bar: every second while it counts down, otherwise once per state and new player.
fn refresh_bar(inst: &mut Instance, g: &mut BridgeGame) {
    if !g.settings.bossbar || (g.state != BridgeMatchState::Starting && g.bar_shown == Some(g.state)) {
        return;
    }
    g.bar_shown = Some(g.state);
    let (name, progress) = match g.state {
        BridgeMatchState::Waiting => (g.msg("bar.waiting", &[]), 1.0),
        BridgeMatchState::Starting => (
            g.msg(
                "bar.starting",
                &[("seconds", Placeholder::Text(g.timer.to_string()))],
            ),
            (g.timer as f32 / g.settings.waiting_time.max(1) as f32).clamp(0.0, 1.0),
        ),
        BridgeMatchState::Playing => {
            let mut score = Component::empty();
            for (i, points) in g.points.iter().enumerate() {
                if i > 0 {
                    score = score.append(g.msg("bar.versus", &[]));
                }
                let args = [("base", g.label(i)), ("points", Placeholder::text(points))];
                score = score.append(g.msg("bar.score", &args));
            }
            (score, 1.0)
        }
        BridgeMatchState::Ending => (g.msg("bar.ended", &[]), 1.0),
    };
    for u in inst.players() {
        if let Some(mut hud) = inst.hud(u) {
            hud.boss_bar(BAR_ID, &name, progress, 1, 0);
        }
    }
}

/// `BridgeBoard`.
fn refresh_board(inst: &mut Instance, g: &mut BridgeGame, player: Uuid) {
    let blank = || Component::text("");
    let text = |s: String| Placeholder::Text(s);
    let mode = g.msg(
        "board.mode",
        &[
            ("group", text(g.arena.group())),
            ("goal", text(g.arena.goal.to_string())),
        ],
    );
    let mut lines = Vec::new();
    match g.state {
        BridgeMatchState::Waiting | BridgeMatchState::Starting => {
            if g.state == BridgeMatchState::Starting {
                lines.push(g.msg("board.starting", &[("seconds", text(g.timer.to_string()))]));
                lines.push(blank());
            }
            lines.push(g.msg(
                "board.players",
                &[
                    ("count", text(g.everyone.len().to_string())),
                    ("max", text(g.arena.slots().to_string())),
                ],
            ));
            lines.push(g.msg(
                "board.min-players",
                &[("n", text(g.arena.min_players.to_string()))],
            ));
            lines.push(blank());
            lines.push(g.msg("board.map", &[("map", text(g.arena.name.clone()))]));
            lines.push(mode);
        }
        BridgeMatchState::Playing | BridgeMatchState::Ending => {
            lines.push(g.msg("board.time", &[("time", text(mg::clock(g.timer)))]));
            lines.push(g.msg("board.teams", &[]));
            let teams = g.bases.iter().enumerate().map(|(i, members)| {
                let done = g.points[i].clamp(0, g.arena.goal) as usize;
                let left = (g.arena.goal.max(0) as usize).saturating_sub(done);
                let dots = g.msg(
                    "board.points",
                    &[("done", text("●".repeat(done))), ("left", text("●".repeat(left)))],
                );
                let you = if members.contains(&player) {
                    g.msg("board.you", &[])
                } else {
                    blank()
                };
                let base = g.msg(
                    "board.base",
                    &[
                        ("base", g.label(i)),
                        ("count", text(members.len().to_string())),
                        ("you", Placeholder::Component(you)),
                    ],
                );
                (base, dots)
            });
            lines.extend(platform_ui::table::pairs(teams.collect()));
            lines.push(blank());
            for (key, map) in [
                ("board.match-kills", &g.kills),
                ("board.match-deaths", &g.deaths),
                ("board.match-scored", &g.scored),
            ] {
                let n = map.get(&player).copied().unwrap_or(0);
                lines.push(g.msg(key, &[("n", text(n.to_string()))]));
            }
            lines.push(blank());
            lines.push(mode);
            if g.arena.reset_blocks > 0 {
                let left = g.arena.reset_blocks - g.round;
                lines.push(g.msg("board.block-reset", &[("n", text(left.to_string()))]));
            }
        }
    }
    let title = g.msg("board.title", &[]);
    g.boards.show(inst, &g.messages, player, &title, lines);
}

/// The chosen bases as long as the teams stay even, then parties together, then whoever is left.
fn assign_bases(inst: &Instance, g: &mut BridgeGame) {
    let mut order: Vec<Uuid> = g.everyone.iter().copied().collect();
    order.sort();
    let even = order.len().div_ceil(g.bases.len().max(1)).min(g.arena.team_size);
    for &u in &order {
        if let Some(&want) = g.wanted_base.get(&u)
            && g.bases.get(want).is_some_and(|b| b.len() < even)
        {
            g.bases[want].push(u);
        }
    }
    for group in mg::party_groups(inst, &order) {
        for &u in &group {
            if g.base_of(u).is_some() {
                continue;
            }
            // The base where friends already are, or else the emptiest.
            let base = (0..g.bases.len())
                .filter(|&b| g.bases[b].len() < even)
                .max_by_key(|&b| {
                    let friends = g.bases[b].iter().filter(|m| group.contains(m)).count();
                    (friends, even - g.bases[b].len(), std::cmp::Reverse(b))
                });
            if let Some(b) = base {
                g.bases[b].push(u);
            }
        }
    }
}

fn start_match(inst: &mut Instance, g: &mut BridgeGame) {
    g.state = BridgeMatchState::Playing;
    g.timer = g.settings.gameplay_time;
    for b in &mut g.bases {
        b.clear();
    }
    assign_bases(inst, g);
    g.match_id = Uuid::new_v4();
    g.started_at_ms = now_ms();
    g.lineup = g
        .bases
        .iter()
        .enumerate()
        .flat_map(|(b, list)| list.iter().map(move |&u| (u, b)))
        .collect();
    // Snapshot cage floor materials and open cages.
    for i in 0..g.cages.len() {
        if let Some(c) = g.cages[i] {
            // The first player of the base with an equipped cage block has it built of that.
            let own = g.bases[i]
                .iter()
                .find_map(|&u| cosmetics::cage_block(inst, u))
                .and_then(|name| inst.block_table().state(&name, &[]));
            g.cage_floors[i] = own.unwrap_or_else(|| inst.block(c.center_block()));
        }
    }
    let players: Vec<(usize, Uuid)> = g
        .bases
        .iter()
        .enumerate()
        .flat_map(|(bi, list)| list.iter().map(move |&u| (bi, u)))
        .collect();
    for (bi, u) in players {
        if let Some(id) = inst.menu_id(u) {
            inst.close_display(u, id);
        }
        let loc = &g.arena.bases[bi].spawn;
        inst.set_game_mode_of(u, 0);
        equip_player(inst, g, u, bi);
        inst.teleport(u, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
        *g.xp.entry(u).or_default() += 10;
        let yours = g.msg("game.your-base", &[("base", g.label(bi))]);
        inst.send_message(u, &yours);
    }
    // The first round begins like every other one: together, when the cages open.
    if g.arena.reset_time > 0 {
        close_all_cages(inst, g);
        g.reset_countdown = g.arena.reset_time;
        g.opening = true;
        round_notices(inst, g);
    } else {
        open_all_cages(inst, g);
    }
    g.broadcast(inst, &g.msg("game.started", &[]));
    tag_teams(inst, g);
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

    // A kit without an armour entry has none (`premium_hardcore`).
    let armor_mode = kit.armor.as_deref().unwrap_or("none");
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

fn score_goal(inst: &mut Instance, scorer: Uuid, own: usize, into: usize) {
    let won = inst.resource_scope(|inst, g: &mut BridgeGame| {
        g.points[own] += 1;
        g.bar_shown = None;
        *g.scored.entry(scorer).or_insert(0) += 1;
        *g.xp.entry(scorer).or_default() += 10;
        let name = inst.player_name(scorer).unwrap_or("Player").to_owned();
        let args = || {
            [
                ("base", g.label(own)),
                ("player", Placeholder::Text(name.clone())),
                ("into", g.label(into)),
                ("points", Placeholder::Text(g.points[own].to_string())),
                ("goal", Placeholder::Text(g.arena.goal.to_string())),
            ]
        };
        let (title, sub) = (g.msg("title.scored", &args()), g.msg("title.scored-sub", &args()));
        g.broadcast(inst, &g.msg("game.scored", &args()));
        for &u in &g.everyone {
            mg::title(inst, u, &title, &sub, (5, 80, 5));
            sound::round_score(inst, u);
        }
        if let Some(fx) = &g.settings.goal_effect {
            let at = g.portals[into].center_block();
            let pos = [
                f64::from(at.x) + 0.5,
                f64::from(at.y) + 3.0,
                f64::from(at.z) + 0.5,
            ];
            inst.spawn_particle(pos, &fx.particle, [2.5, 1.5, 2.5], 0.1, fx.count, true);
            inst.play_sound(pos, &fx.sound, 2, 1.5, fx.pitch);
        }
        g.points[own] >= g.arena.goal
    });
    if won == Some(true) {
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
            g.broadcast(inst, &g.msg("game.blocks-reset", &[]));
        }
        // Arrows in the air belong to the last round.
        inst.clear_all_entities();
        g.last_hit.clear();
        g.bow_cooldown_until_tick.clear();
        g.own_portal.clear();
        if g.reset_countdown > 0 {
            g.broadcast(inst, &g.msg("game.reset", &[]));
        }
        let players: Vec<(usize, Uuid)> = g
            .bases
            .iter()
            .enumerate()
            .flat_map(|(bi, list)| list.iter().map(move |&u| (bi, u)))
            .collect();
        for (bi, u) in players {
            let loc = &g.arena.bases[bi].spawn;
            inst.teleport(u, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
            inst.clear_hazards(u);
            equip_player(inst, g, u, bi);
            set_bow_cooldown(inst, u, 0);
            *g.xp.entry(u).or_default() += 2;
        }
    });
}

fn respawn_player(inst: &mut Instance, player: Uuid) {
    let now = inst.ticks();
    inst.resource_scope(|inst, g: &mut BridgeGame| {
        g.bow_cooldown_until_tick.remove(&player);
        g.own_portal.remove(&player);
        set_bow_cooldown(inst, player, 0);
        *g.deaths.entry(player).or_insert(0) += 1;
        let victim = Placeholder::Text(inst.player_name(player).unwrap_or("Player").to_owned());
        let killer = g
            .last_hit
            .remove(&player)
            .filter(|(_, tick)| now.saturating_sub(*tick) <= KILL_CREDIT_TICKS)
            .map(|(k, _)| k);
        if let Some(killer) = killer {
            *g.kills.entry(killer).or_insert(0) += 1;
            *g.xp.entry(killer).or_default() += 2;
            let by = Placeholder::Text(inst.player_name(killer).unwrap_or("Player").to_owned());
            inst.send_message(killer, &g.msg("game.you-killed", &[("victim", victim.clone())]));
            inst.sound_to(killer, "minecraft:entity.player.levelup", 0.9, 1.4);
            // An equipped kill message replaces the game's own line.
            let line = cosmetics::equipped_kill_message(inst, killer, player)
                .unwrap_or_else(|| g.msg("game.killed", &[("victim", victim), ("killer", by)]));
            g.broadcast(inst, &line);
        } else {
            g.broadcast(inst, &g.msg("game.died", &[("victim", victim)]));
        }
        cosmetics::on_kill(inst, killer, player, cosmetics::KillLine::Silent);
        if let Some(bi) = g.base_of(player) {
            let loc = &g.arena.bases[bi].respawn;
            inst.set_game_mode_of(player, 0);
            inst.teleport(player, [loc.x, loc.y, loc.z], Some((loc.yaw, loc.pitch)));
            inst.clear_hazards(player);
            equip_player(inst, g, player, bi);
            inst.add_effect(player, "minecraft:blindness", 0, 60);
            let hp = g.kit_for(player).max_health.unwrap_or(20) as f32;
            g.pending_heal.insert(player, hp);
        }
    });
}

fn end_match(inst: &mut Instance, winner: Option<usize>) {
    let _ = inst.resource_scope(|inst, g: &mut BridgeGame| {
        if g.state == BridgeMatchState::Ending {
            return;
        }
        g.state = BridgeMatchState::Ending;
        g.winner_base = winner;
        g.timer = g.settings.ending_time.max(1);
        let winners = winner.map(|w| g.bases[w].clone()).unwrap_or_default();
        cosmetics::on_win(inst, &winners);
        g.reset_countdown = 0;
        matchflow::finish(inst, &g.messages);
        let score = g.score_line();
        for (b, members) in g.bases.iter().enumerate() {
            for &u in members {
                let finish = match winner {
                    None => Finish::Draw,
                    Some(w) if w == b => Finish::Victory,
                    Some(_) => Finish::Defeat,
                };
                mg::finish_effect(inst, &g.messages, u, finish, &score);
            }
        }
        result(inst, g).send(inst, &g.messages);
        record_match(inst, g);
    });
}

/// The winning team and score with the players by goals, kills and deaths, in chat.
fn result(inst: &Instance, g: &BridgeGame) -> MatchResult {
    let score = ("score", Placeholder::Text(g.score_line()));
    let result = match g.winner_base {
        Some(w) => {
            let names: Vec<String> = g.bases[w].iter().map(|&u| mg::name_of(inst, u)).collect();
            let names = ("names", Placeholder::Text(names.join(", ")));
            g.msg("game.won", &[("base", g.label(w)), names, score])
        }
        None => g.msg("game.draw", &[score]),
    };
    let standings = g
        .lineup
        .keys()
        .map(|&u| {
            let count = |map: &HashMap<Uuid, i32>| i64::from(map.get(&u).copied().unwrap_or(0));
            let (goals, kills, deaths) = (count(&g.scored), count(&g.kills), count(&g.deaths));
            Standing {
                ids: vec![u],
                name: mg::name_of(inst, u),
                key: vec![goals, kills, -deaths],
                values: vec![
                    format!("{goals}점"),
                    format!("{kills}킬"),
                    format!("{deaths}데스"),
                ],
            }
        })
        .collect();
    let head = vec![g.msg("board.title", &[]), result];
    MatchResult { head, standings }
}

/// One record: the winner 1, the others 2, a draw shares 1; everyone who started counts.
fn record_match(inst: &Instance, g: &BridgeGame) {
    let sides = (0..g.arena.bases.len())
        .map(|b| {
            let base_won = g.winner_base == Some(b);
            let count = |map: &HashMap<Uuid, i32>, u: Uuid| i64::from(map.get(&u).copied().unwrap_or(0));
            SideResult {
                team: g.arena.bases[b].color.clone(),
                placement: if base_won || g.winner_base.is_none() { 1 } else { 2 },
                members: g
                    .lineup
                    .iter()
                    .filter(|&(_, &base)| base == b)
                    .map(|(&uuid, _)| {
                        // Whoever left the match does not win with those who played on, and a
                        // draw is no loss for those who stayed.
                        let stayed = g.everyone.contains(&uuid);
                        let won = base_won && stayed;
                        let lost = !won && !(g.winner_base.is_none() && stayed);
                        MemberResult {
                            uuid,
                            won,
                            coins: 0,
                            counters: vec![
                                ("games", CounterOp::Add, 1),
                                ("wins", CounterOp::Add, i64::from(won)),
                                ("losses", CounterOp::Add, i64::from(lost)),
                                ("kills", CounterOp::Add, count(&g.kills, uuid)),
                                ("deaths", CounterOp::Add, count(&g.deaths, uuid)),
                                ("scored", CounterOp::Add, count(&g.scored, uuid)),
                                ("xp", CounterOp::Add, g.xp.get(&uuid).copied().unwrap_or(0)),
                            ],
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let before: Vec<(Uuid, i32)> = g
        .everyone
        .iter()
        .map(|&u| (u, level(mg::stat(inst, u, "bridge", "xp"))))
        .collect();
    mg::record_outcome(
        inst,
        &Outcome {
            match_id: g.match_id,
            game: "bridge",
            mode: format!("bridge:{}", g.arena.group()),
            map: g.arena.id.clone(),
            started_at_ms: g.started_at_ms,
            data: serde_json::json!({ "arena": g.arena.id, "score": g.score_line() }),
            sides,
        },
    );
    for (u, before) in before {
        let now = level(mg::stat(inst, u, "bridge", "xp"));
        if now > before {
            let msg = g.msg("game.level-up", &[("level", Placeholder::Text(now.to_string()))]);
            inst.send_message(u, &msg);
        }
    }
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<BridgeGame>().map_or_else(
        || Component::text("Bridge"),
        |g| {
            Component::text(format!(
                "[더 브릿지] {} ({}, 점수 {})",
                g.arena.name,
                match g.state {
                    BridgeMatchState::Waiting => "대기 중",
                    BridgeMatchState::Starting => "곧 시작",
                    BridgeMatchState::Playing => "진행 중",
                    BridgeMatchState::Ending => "종료",
                },
                g.score_line()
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

    /// The sidebar in each phase, inside the frame every sidebar has.
    #[test]
    fn golden_sidebars() {
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let game = load_arena(&content, "boo").unwrap();
        let tpl = sim_ctx().maps.template("lobby2").unwrap();
        let s = Setup {
            profile: SimProfile::arena(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(sim_ctx(), "bridge-2v2", tpl, ([0.5, 70.0, 0.5], 0.0), &s);
        inst.insert_resource(game);
        let p = Uuid::from_u128(1);
        attach(&mut inst, p, "Hero");
        let mut board = |change: fn(&mut BridgeGame, Uuid)| {
            inst.resource_scope(|inst, g: &mut BridgeGame| {
                change(g, p);
                refresh_board(inst, g, p);
                let lines = g.boards.written(p);
                println!("{}\n", lines.join("\n"));
                lines
            })
            .unwrap()
        };
        assert_eq!(
            board(|g, _| {
                g.state = BridgeMatchState::Starting;
                g.timer = 9;
            }),
            [
                "더 브릿지",
                "<white> ",
                "<white>시작까지 : <green>9초",
                "",
                "<white>인원 : <green>1<gray>/2명",
                "<white>최소 인원 : <yellow>2",
                "",
                "<white>맵 : <yellow>Big",
                "<white>모드 : <yellow>1v1<white> <gray>(5점 선승)",
                "<white> ",
                "<gray>오늘 <dark_gray>더 브릿지 2v2",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
        assert_eq!(
            board(|g, p| {
                g.state = BridgeMatchState::Playing;
                g.timer = 125;
                g.points[0] = 2;
                g.kills.insert(p, 4);
            }),
            [
                "더 브릿지",
                "<white> ",
                "<white>남은 시간 : <green>2:05",
                "<white>팀 :",
                "<red>빨강<white> <gray>(<white>0<gray>)<white*>  <green>●●<gray>●●●",
                "<blue>파랑<white> <gray>(<white>0<gray>)<white*>  <gray>●●●●●",
                "",
                "<white>처치 : <yellow>4",
                "<white>사망 : <yellow>0",
                "<white>득점 : <yellow>0",
                "",
                "<white>모드 : <yellow>1v1<white> <gray>(5점 선승)",
                "<white>블록 초기화 : <green>10라운드<white> <gray>후",
                "<white> ",
                "<gray>오늘 <dark_gray>더 브릿지 2v2",
                "<gray>meteus.ggm.kr",
            ]
        );
    }

    #[test]
    fn loads_all_12_bridge_arenas_and_10_kits() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/bridge");
        let c = BridgeContent::load_dir(&dir).expect("load bridge content");
        assert_eq!(c.arenas.len(), 12);
        assert_eq!(c.kits.len(), 10);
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
        assert_eq!(inst.resource::<BridgeGame>().unwrap().reset_countdown, 5);
        inst.resource_mut::<BridgeGame>().unwrap().finish_reset_now();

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

    fn game(inst: &Instance) -> &BridgeGame {
        inst.resource::<BridgeGame>().unwrap()
    }

    fn leave(inst: &mut Instance, player: Uuid) {
        inst.push_input(meteus_sim::InMsg::Disconnected { player });
        inst.drain();
    }

    fn run_until(inst: &mut Instance, max_ticks: usize, done: impl Fn(&BridgeGame) -> bool) {
        for _ in 0..max_ticks {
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

    fn jump_into(inst: &mut Instance, player: Uuid, base: usize) {
        let p = game(inst).portals[base].center_block();
        inst.fire(&mut hk::PlayerMove {
            player,
            from: inst.position(player).unwrap(),
            to: [p.x as f64 + 0.5, p.y as f64 + 0.2, p.z as f64 + 0.5],
            cancelled: false,
        });
    }

    #[test]
    fn two_full_matches_with_choices_goals_forfeit_and_records() {
        let (mut inst, hub) = hub_instance("bridge");
        let (a, b) = (Uuid::from_u128(81), Uuid::from_u128(82));
        let mut maps = Vec::new();
        for round in 1..=2i64 {
            maps.push(game(&inst).arena.id.clone());
            attach(&mut inst, a, "Alpha");
            attach(&mut inst, b, "Beta");
            run_until(&mut inst, 40, |g| g.state == BridgeMatchState::Starting);
            leave(&mut inst, b);
            run_until(&mut inst, 40, |g| g.state == BridgeMatchState::Waiting);
            attach(&mut inst, b, "Beta");
            run_until(&mut inst, 40, |g| g.state == BridgeMatchState::Starting);

            // Alpha takes base 1; Beta finds it full. A level kit stays locked for a newcomer.
            inst.execute_command(a, "bridge kit");
            click(&mut inst, a, "kit:naked");
            if round == 1 {
                click(&mut inst, a, "kit:hardcore");
            }
            assert_eq!(game(&inst).kit_for(a).id, "naked");
            open_bases(&mut inst, a);
            click(&mut inst, a, "base:1");
            open_bases(&mut inst, b);
            click(&mut inst, b, "base:1");
            assert_eq!(game(&inst).wanted_base.get(&b), None);

            let cage = game(&inst).cages[0].unwrap();
            let floor = inst.block(cage.center_block());
            assert!(
                !inst.block_table().info(floor).is_air,
                "the cage stands on this map"
            );
            run_until(&mut inst, 15 * 20 + 40, |g| g.state == BridgeMatchState::Playing);
            assert_eq!(
                (game(&inst).base_of(a), game(&inst).base_of(b)),
                (Some(1), Some(0))
            );
            // Everyone waits in the cage until it opens.
            assert_eq!(inst.block(cage.center_block()), floor);
            jump_into(&mut inst, a, 0);
            assert_eq!(game(&inst).points, vec![0, 0]);
            run_until(&mut inst, 6 * 20, |g| g.reset_countdown == 0);
            assert!(inst.block_table().info(inst.block(cage.center_block())).is_air);

            // A goal counts once, however many moves report the portal, and locks the cages again.
            jump_into(&mut inst, a, 0);
            jump_into(&mut inst, a, 0);
            jump_into(&mut inst, b, 1);
            assert_eq!(game(&inst).points, vec![0, 1]);
            assert_eq!(inst.block(cage.center_block()), floor);
            run_until(&mut inst, 6 * 20, |g| g.reset_countdown == 0);
            // Neither their own portal nor a finished match scores.
            jump_into(&mut inst, a, 1);
            assert_eq!(game(&inst).points, vec![0, 1]);

            if round == 1 {
                for goal in 2..=5 {
                    jump_into(&mut inst, a, 0);
                    assert_eq!(game(&inst).points[1], goal);
                    run_until(&mut inst, 6 * 20, |g| g.reset_countdown == 0);
                }
            } else {
                // The opponent gives up: forfeit, and the loss is still theirs.
                leave(&mut inst, b);
            }
            assert_eq!(game(&inst).state, BridgeMatchState::Ending);
            assert_eq!(game(&inst).winner_base, Some(1));
            {
                let h = hub.lock();
                assert_eq!(h.stat_counter(a, "bridge", "wins"), round);
                assert_eq!(h.stat_counter(b, "bridge", "losses"), round);
                assert_eq!(h.stat_counter(a, "bridge", "scored"), [5, 6][round as usize - 1]);
                assert!(h.rating(a, "bridge:1v1") > h.rating(b, "bridge:1v1"));
            }
            run_until(&mut inst, 10 * 20 + 40, |g| g.state == BridgeMatchState::Waiting);
            leave(&mut inst, a);
            if round == 1 {
                leave(&mut inst, b);
            }
            for _ in 0..20 {
                inst.tick();
            }
        }
        assert_ne!(maps[0], maps[1]);
    }

    #[test]
    fn spectators_teammates_and_own_arrows_do_no_damage_and_a_tie_is_a_draw() {
        let (mut inst, hub) = hub_instance("bridge");
        let ids: Vec<Uuid> = (91..94).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["A", "B", "Watcher"]) {
            attach(&mut inst, *u, n);
        }
        assert!(
            matchflow::is_ghost(&inst, ids[2]),
            "the third player only watches a 1v1"
        );
        inst.resource_scope(|inst, g: &mut BridgeGame| g.start_now(inst));
        inst.resource_mut::<BridgeGame>().unwrap().finish_reset_now();
        let hit = |inst: &mut Instance, attacker| {
            let mut ev = hk::EntityDamage {
                victim: ids[0],
                attacker: Some(attacker),
                damage_type: "minecraft:arrow".into(),
                damage: 1.0,
                final_damage: 1.0,
                cancelled: false,
            };
            inst.fire(&mut ev);
            !ev.cancelled
        };
        assert!(!hit(&mut inst, ids[2]));
        assert!(!hit(&mut inst, ids[0]));
        assert!(hit(&mut inst, ids[1]));
        inst.resource_mut::<BridgeGame>().unwrap().timer = 1;
        run_until(&mut inst, 40, |g| g.state == BridgeMatchState::Ending);
        assert_eq!(game(&inst).winner_base, None);
        let h = hub.lock();
        assert_eq!(h.rating(ids[0], "bridge:1v1"), 1000);
        assert_eq!(h.stat_counter(ids[0], "bridge", "wins"), 0);
        assert_eq!(h.stat_counter(ids[2], "bridge", "games"), 0);
    }

    fn seated(name: &str, n: u128) -> (Instance, Arc<meteus_hub::runtime::SharedHub>, Vec<Uuid>) {
        let (mut inst, hub) = hub_instance(name);
        let ids: Vec<Uuid> = (1..=n).map(Uuid::from_u128).collect();
        for (i, u) in ids.iter().enumerate() {
            attach(&mut inst, *u, &format!("Player{i}"));
        }
        (inst, hub, ids)
    }

    #[test]
    fn nobody_dies_of_the_way_out_of_the_cage() {
        for name in ["bridge", "bridge-2v2", "bridge-4v4"] {
            let (mut inst, _hub, ids) = seated(name, 2);
            for arena in game(&inst).arenas.values().cloned().collect::<Vec<_>>() {
                if arena.group() != game(&inst).arena.group() {
                    continue;
                }
                inst.resource_scope(|inst, g: &mut BridgeGame| {
                    g.set_arena(arena.clone());
                    g.start_now(inst);
                });
                inst.resource_mut::<BridgeGame>().unwrap().finish_reset_now();
                for &u in &ids {
                    let from = inst.position(u).unwrap();
                    // A jump at the moment the cage opens.
                    inst.fire(&mut hk::PlayerMove {
                        player: u,
                        from,
                        to: [from[0], from[1] + 1.2, from[2]],
                        cancelled: false,
                    });
                }
                assert!(game(&inst).deaths.is_empty(), "{}", arena.id);
                // The void still counts.
                inst.fire(&mut hk::PlayerMove {
                    player: ids[0],
                    from: [0.0; 3],
                    to: [arena.middle.x, 40.0, arena.middle.z],
                    cancelled: false,
                });
                assert_eq!(game(&inst).deaths.get(&ids[0]), Some(&1), "{}", arena.id);
                inst.resource_mut::<BridgeGame>().unwrap().deaths.clear();
            }
        }
    }

    #[test]
    fn teams_are_even_and_parties_stay_together() {
        let (mut inst, hub, ids) = seated("bridge-2v2", 4);
        // Sorted by id the first two would be split over the bases.
        {
            let mut h = hub.lock();
            h.parties.create(ids[0], Rank::Default).unwrap();
            let (now, rank) = (now_ms(), Rank::Default);
            h.parties
                .invite(ids[0], rank, ids[2], true, false, true, now)
                .unwrap();
            h.parties.accept(ids[2], ids[0], now).unwrap();
        }
        inst.resource_scope(|inst, g: &mut BridgeGame| {
            assign_bases(inst, g);
            assert_eq!(g.base_of(ids[0]), g.base_of(ids[2]));
            assert_eq!(g.base_of(ids[1]), g.base_of(ids[3]));
            assert_ne!(g.base_of(ids[0]), g.base_of(ids[1]));
        });
        // Four of five want the same base in a 4v4.
        let (mut inst, _hub, ids) = seated("bridge-4v4", 5);
        inst.resource_scope(|inst, g: &mut BridgeGame| {
            g.wanted_base = ids[..4].iter().map(|&u| (u, 1)).collect();
            assign_bases(inst, g);
            let sizes: Vec<usize> = g.bases.iter().map(Vec::len).collect();
            assert_eq!(sizes, vec![2, 3]);
        });
    }

    #[test]
    fn draws_old_hits_and_leavers_are_counted_right() {
        let (mut inst, hub, ids) = seated("bridge-2v2", 4);
        inst.resource_scope(|inst, g: &mut BridgeGame| g.start_now(inst));
        inst.resource_mut::<BridgeGame>().unwrap().finish_reset_now();
        let bases = game(&inst).bases.clone();
        let (own, foe) = (bases[0].clone(), bases[1][0]);
        let mut ev = hk::EntityDamage {
            victim: own[0],
            attacker: Some(foe),
            damage_type: "minecraft:player_attack".into(),
            damage: 1.0,
            final_damage: 1.0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        // Half a minute later the fall is their own fault.
        for _ in 0..600 {
            inst.tick();
        }
        respawn_player(&mut inst, own[0]);
        assert_eq!(game(&inst).kills.get(&foe), None);
        inst.fire(&mut ev);
        respawn_player(&mut inst, own[0]);
        assert_eq!(game(&inst).kills.get(&foe), Some(&1));

        leave(&mut inst, own[1]);
        inst.resource_mut::<BridgeGame>().unwrap().timer = 1;
        run_until(&mut inst, 40, |g| g.state == BridgeMatchState::Ending);
        let h = hub.lock();
        let count = |u, stat| h.stat_counter(u, "bridge", stat);
        assert_eq!((count(foe, "wins"), count(foe, "losses")), (0, 0), "a draw");
        assert_eq!(count(own[1], "losses"), 1, "left before the end");
        assert_eq!(count(ids[0], "games"), 1);
    }

    #[test]
    fn the_frost_kit_freezes_enemies_and_a_new_life_thaws() {
        let (mut inst, _hub) = hub_instance("bridge");
        let (a, b) = (Uuid::from_u128(91), Uuid::from_u128(92));
        attach(&mut inst, a, "Frost");
        attach(&mut inst, b, "Warm");
        inst.resource_scope(|inst, g: &mut BridgeGame| {
            let kit = &g.kits["frost"];
            assert!(!kit.is_unlocked(Rank::Default, 14) && kit.is_unlocked(Rank::Default, 15));
            g.chosen_kit.insert(a, "frost".into());
            g.start_now(inst);
            g.finish_reset_now();
        });
        let ball = inst.item_table().get("minecraft:ice_ball").unwrap();
        let held = |inst: &Instance| {
            let inv = inst.inventory(a).unwrap();
            inv.items
                .iter()
                .position(|s| s.item == ball)
                .map(|k| (k, inv.items[k].count))
        };
        assert_eq!(held(&inst), Some((1, 6)));
        inst.inventory_mut(a).unwrap().selected = 1;

        let mid = game(&inst).arena.middle.clone();
        for (u, dz) in [(a, 0.0), (b, 4.0)] {
            inst.set_allow_flight(u, true);
            inst.teleport(u, [mid.x, mid.y + 60.0, mid.z + dz], Some((0.0, 0.0)));
        }
        // Nobody can be hurt in the first three seconds after joining.
        for _ in 0..60 {
            inst.tick();
        }
        for sequence in 1..=2 {
            let pk = mc_proto::packets::inventory::UseItem {
                hand: 0,
                sequence,
                yaw: 0.0,
                pitch: 0.0,
            };
            let body = mc_proto::packets::encode_to_vec(&pk, mc_proto::ProtocolVersion::LATEST).unwrap();
            inst.push_input(meteus_sim::InMsg::Packet { player: a, body });
            inst.drain();
        }
        assert_eq!(held(&inst), Some((1, 5)), "one ball a second");
        for _ in 0..34 {
            inst.tick();
        }
        assert!(
            inst.has_effect(b, "minecraft:freezing"),
            "team leather does not protect"
        );
        assert!(inst.frozen_ticks(b) > 0 && inst.health(b).unwrap() < 20.0);
        assert_eq!(game(&inst).last_hit.get(&b).map(|hit| hit.0), Some(a));

        respawn_player(&mut inst, b);
        assert_eq!(inst.frozen_ticks(b), 0);
        assert_eq!(game(&inst).kills.get(&a), Some(&1));
    }

    #[test]
    fn an_equipped_cage_block_builds_the_cage_of_its_base() {
        let (mut inst, hub) = hub_instance("bridge");
        let (a, b) = (Uuid::from_u128(93), Uuid::from_u128(94));
        let mut profile = platform_db::profiles::PlayerProfile::new(a, "Ice");
        profile.owned_cosmetics.insert("cage_packed_ice_bricks".into());
        profile
            .equipped_cosmetics
            .insert("glass_color".into(), "cage_packed_ice_bricks".into());
        hub.lock().cache_profile(profile);
        attach(&mut inst, a, "Ice");
        attach(&mut inst, b, "Plain");
        inst.resource_scope(|inst, g: &mut BridgeGame| {
            g.wanted_base.insert(a, 0);
            g.wanted_base.insert(b, 1);
            g.start_now(inst);
            g.finish_reset_now();
        });
        let floor = |inst: &Instance, k: usize| {
            let at = game(inst).cages[k].unwrap().center_block();
            inst.block_table().block_of(inst.block(at)).name.clone()
        };
        assert_eq!(floor(&inst, 0), "minecraft:packed_ice_bricks", "the first cage");
        score_goal(&mut inst, a, 0, 1);
        assert_eq!(floor(&inst, 0), "minecraft:packed_ice_bricks");
        assert_ne!(floor(&inst, 1), "minecraft:packed_ice_bricks");
        inst.resource_scope(|inst, g: &mut BridgeGame| g.reset_for_next_match(inst));
        assert_ne!(floor(&inst, 0), "minecraft:packed_ice_bricks");
    }

    #[test]
    fn every_arena_has_its_portals_cages_and_spawns_on_its_map() {
        for name in ["bridge", "bridge-2v2", "bridge-4v4"] {
            let (mut inst, _hub) = hub_instance(name);
            let arenas: Vec<BridgeArena> = game(&inst)
                .arenas
                .values()
                .filter(|a| a.group() == game(&inst).arena.group())
                .cloned()
                .collect();
            assert_eq!(arenas.len(), 4);
            for arena in arenas {
                inst.use_map(&arena.world).unwrap();
                for base in &arena.bases {
                    let cage = BridgeBox::from_corners(base.cage.as_ref().unwrap()).center_block();
                    let air = inst.block_table().info(inst.block(cage)).is_air;
                    assert!(!air, "{}: no cage floor at {cage:?}", arena.id);
                }
            }
        }
    }

    #[test]
    fn the_result_and_the_sidebar_line_up() {
        let (mut inst, _hub) = hub_instance("bridge");
        let ids: Vec<Uuid> = (61..63).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["WWWWWWWWWWWWWWWW", "iIl"]) {
            attach(&mut inst, *u, n);
        }
        inst.resource_scope(|inst, g: &mut BridgeGame| {
            g.start_now(inst);
            g.points = vec![5, 3];
            g.winner_base = Some(0);
            g.scored = HashMap::from([(ids[0], 5), (ids[1], 3)]);
            g.kills = HashMap::from([(ids[0], 12)]);
            g.deaths = HashMap::from([(ids[1], 12)]);
        });
        let g = game(&inst);
        let shown = result(&inst, g).render(&g.messages, ids[1]);
        let lines = mc_text::layout::split_lines(&shown);
        let table: Vec<_> = lines.iter().filter(|l| l.plain().contains('|')).collect();
        for l in &lines {
            assert!(mc_text::layout::width(l) <= 320, "{}", l.plain());
        }
        for l in &table {
            assert_eq!(
                mc_text::layout::stops(l, '|'),
                mc_text::layout::stops(table[0], '|')
            );
        }
        let text: Vec<String> = lines.iter().map(|l| l.plain().trim().to_owned()).collect();
        println!(
            "{}",
            lines.iter().map(Component::plain).collect::<Vec<_>>().join("\n")
        );
        assert_eq!(
            text[1..4],
            ["더 브릿지", "승리 » 빨강 팀 5 - 3", "WWWWWWWWWWWWWWWW"]
        );
        assert_eq!(table.len(), 2);
        assert!(
            text[5].ends_with("데스") && text[5].contains("12킬"),
            "{}",
            text[5]
        );
    }
}
