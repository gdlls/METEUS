//! SkyWars match logic (`Waiting -> Starting -> Playing -> Ending`):
//! cages, 6 vote categories, chest loot tables, kits, PvP grace timer, and timed events
//! (`DisableRegenEvent`, `ShrinkingBorderEvent`, `BreezeSupplyEvent`, `FrostEvent`).

pub mod content;
pub mod votes;

use content::{SwContent, SwKitDef, SwLootTable, SwMapDef, SwSettings};
use mc_data::blocks::BlockState;
use mc_proto::packets::display::SLOT_BELOW_NAME;
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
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
use meteus_sim::item::ItemStack;
use meteus_sim::profile::SimProfile;
use platform_db::economy::CounterOp;
use platform_ui::lang::Messages;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// Match second until which the "한파" snows.
    pub snow_until_s: i32,
    pub border: Option<SwBorder>,
    pub teams: Vec<Vec<Uuid>>,
    pub cages: HashMap<Uuid, [i32; 3]>,
    pub cage_blocks: HashMap<Uuid, Vec<BlockPos>>,
    /// What stood where a cage stands: some touch a tree or a mast.
    under_cages: HashMap<BlockPos, BlockState>,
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
    maps: BTreeMap<String, SwMapDef>,
    rotation: Rotation,
    boards: Boards,
    /// Hearts under the names as each viewer has them (viewer, then player name).
    hearts: HashMap<Uuid, HashMap<String, i32>>,
    match_id: Uuid,
    started_at_ms: i64,
    /// The teams as they started (also those who left since), for the record.
    lineup: Vec<Vec<Uuid>>,
    /// Teams in the order they were knocked out.
    eliminated: Vec<usize>,
    fireworks_left: i32,
    /// Those who left while they were still alive: no share in their team's win.
    quit: HashSet<Uuid>,
}

/// A hit counts for the kill this long.
const KILL_CREDIT_TICKS: u64 = 200;
/// Without a border of its own a map closes in from this second on: a match always ends.
const LAST_BORDER_S: i32 = 600;
/// Seconds without a move or a look around: in a full countdown, waiting for players, playing.
const IDLE_STARTING: i32 = 90;
const IDLE_WAITING: i32 = 300;
const IDLE_PLAYING: i32 = 120;

/// Team colours of team maps in SkyWarsReloaded's order: Korean name, text colour, cage wool.
const TEAMS: [(&str, Named, &str); 12] = [
    ("빨강", Named::Red, "red_wool"),
    ("파랑", Named::Blue, "blue_wool"),
    ("초록", Named::Green, "lime_wool"),
    ("노랑", Named::Yellow, "yellow_wool"),
    ("하늘", Named::Aqua, "light_blue_wool"),
    ("하양", Named::White, "white_wool"),
    ("분홍", Named::LightPurple, "pink_wool"),
    ("회색", Named::Gray, "gray_wool"),
    ("주황", Named::Gold, "orange_wool"),
    ("보라", Named::DarkPurple, "purple_wool"),
    ("청록", Named::DarkAqua, "cyan_wool"),
    ("검정", Named::DarkGray, "black_wool"),
];

fn team_name(team: usize) -> Component {
    let (name, color, _) = TEAMS[team % TEAMS.len()];
    Component::text(name).color(color)
}

impl SkyWarsGame {
    pub fn new(content: SwContent, map_id: &str, messages: Arc<Messages>) -> Result<Self, String> {
        let map = content
            .maps
            .get(map_id)
            .cloned()
            .ok_or_else(|| format!("unknown skywars map `{map_id}`"))?;
        let teams = vec![Vec::new(); map.teams.len()];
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
            snow_until_s: 0,
            border: None,
            teams,
            cages: HashMap::new(),
            cage_blocks: HashMap::new(),
            under_cages: HashMap::new(),
            modified_blocks: HashMap::new(),
            everyone: HashSet::new(),
            alive: HashSet::new(),
            spectators: HashSet::new(),
            kills: HashMap::new(),
            last_hit: HashMap::new(),
            votes: VoteBox::default(),
            vote_result: HashMap::new(),
            scheduled_events: HashMap::new(),
            fired_events: HashSet::new(),
            winning_team: None,
            pending_heal: HashSet::new(),
            tick_accum: 0,
            rng_state: 0x5EED_CAFE_1234_5678,
            maps: content.maps,
            rotation: Rotation::default(),
            boards: Boards::default(),
            hearts: HashMap::new(),
            match_id: Uuid::nil(),
            started_at_ms: 0,
            lineup: Vec::new(),
            eliminated: Vec::new(),
            fireworks_left: 0,
            quit: HashSet::new(),
        })
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("skywars", key, args)
    }

    /// To everyone in the match and watching it.
    pub fn broadcast(&self, inst: &Instance, msg: &Component) {
        for &u in self.everyone.iter().chain(&self.spectators) {
            inst.send_message(u, msg);
        }
    }

    /// Players a countdown needs. A team map also needs more than one full team, or the first two
    /// (who share a team) would start a match nobody can win or lose.
    pub fn needed_players(&self) -> usize {
        if self.map.team_size > 1 {
            self.map.min_players.max(self.map.team_size + 1)
        } else {
            self.map.min_players
        }
    }

    /// Rolls this match's events: each with its chance, at a random second of its window.
    fn schedule_events(&mut self) {
        self.scheduled_events.clear();
        let events: Vec<(String, i32, i32, i32)> = self
            .map
            .events
            .iter()
            .map(|(n, e)| (n.clone(), e.chance, e.min_start, e.max_start))
            .collect();
        for (name, chance, min, max) in events {
            if ((self.next_rand() >> 8) % 100) as i32 >= chance {
                continue;
            }
            let span = (max - min).max(0) as u64 + 1;
            let at = min + ((self.next_rand() >> 8) % span) as i32;
            self.scheduled_events.insert(name, at);
        }
        if let Some((chance, min, max)) = self
            .settings
            .frost_event
            .as_ref()
            .map(|e| (e.chance, e.min_start, e.max_start))
            && ((self.next_rand() >> 8) % 100) < chance.max(0) as u64
        {
            let span = (max - min).max(0) as u64 + 1;
            let at = min + ((self.next_rand() >> 8) % span) as i32;
            self.scheduled_events.insert("FrostEvent".to_owned(), at);
        }
        self.scheduled_events
            .entry("BreezeSupplyEvent".to_owned())
            .or_insert(270);
        self.scheduled_events
            .entry("ShrinkingBorderEvent".to_owned())
            .or_insert(LAST_BORDER_S);
    }

    /// Wide enough for every island: the border of maps that do not name a size.
    fn island_span(&self) -> f64 {
        let [cx, _, cz] = self.map.spectate;
        let far = self
            .map
            .teams
            .iter()
            .flatten()
            .map(|p| (p[0] - cx).abs().max((p[2] - cz).abs()))
            .max()
            .unwrap_or(140);
        f64::from(2 * far + 20)
    }

    /// The next event of the running match and the seconds until it.
    fn next_event(&self) -> Option<(&'static str, i32)> {
        self.scheduled_events
            .iter()
            .filter(|(n, _)| !self.fired_events.contains(*n))
            .filter_map(|(n, &at)| Some((event_key(n)?, (at - self.elapsed_s).max(0))))
            .min_by_key(|&(key, left)| (left, key))
    }

    pub fn frost_rules(&self) -> meteus_sim::instance::frost::FrostRules {
        let f = &self.settings.frost;
        meteus_sim::instance::frost::FrostRules {
            ice_ball_damage: f.ice_ball_damage,
            ice_ball_freeze: f.ice_ball_freeze_seconds * 20,
            crack_ticks: f.brittle_ice_crack_ticks,
            keep_cracking: true,
            leather_protects: true,
        }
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

    /// Whoever hit the victim last, if that was not long ago, gets the kill.
    fn credit_kill(&mut self, victim: Uuid, now: u64) -> Option<Uuid> {
        let (killer, _) = self.last_hit.remove(&victim).filter(|&(k, tick)| {
            k != victim && self.everyone.contains(&k) && now.saturating_sub(tick) <= KILL_CREDIT_TICKS
        })?;
        *self.kills.entry(killer).or_insert(0) += 1;
        Some(killer)
    }

    /// Notes a team as knocked out once its last player is.
    fn team_lost_player(&mut self, team: usize) {
        if !self.teams[team].iter().any(|u| self.alive.contains(u)) && !self.eliminated.contains(&team) {
            self.eliminated.push(team);
        }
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
        if self.rotation.active() {
            // Everything players, fluids and explosions left behind.
            inst.reset_sections_to_template();
        }
        for (pos, state) in self.modified_blocks.drain() {
            inst.place(pos, state);
        }
        inst.clear_all_entities();
        inst.set_natural_regeneration(true);
        inst.set_weather(false, false);
        inst.set_day_time(6_000);
        self.state = SwMatchState::Waiting;
        self.timer = self.settings.wait_timer;
        self.elapsed_s = 0;
        self.pvp_remaining_s = 0;
        self.damage_off = true;
        self.regen_off = false;
        self.snow_biome_applied = false;
        self.snow_until_s = 0;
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
        self.lineup.clear();
        self.eliminated.clear();
        self.scheduled_events.clear();
        self.hearts.clear();
        self.quit.clear();
        self.rotation.match_over();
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

/// `skywars` plays the solo maps in turn, `skywars-team` the team maps.
pub fn init_default(inst: &mut Instance) {
    inst.insert_resource(cosmetics::Policy {
        taunts: |inst, p| {
            inst.resource::<SkyWarsGame>()
                .is_some_and(|g| g.state == SwMatchState::Playing && g.alive.contains(&p))
        },
        ..Default::default()
    });
    let dir = find_content_dir();
    let mode = mg::instance_mode(inst.name()).unwrap_or("solo").to_owned();
    let loaded = SwContent::load_dir(&dir.join("skywars")).and_then(|c| {
        let ids: Vec<String> = c
            .maps
            .iter()
            .filter(|(_, m)| m.mode() == mode)
            .map(|(id, _)| id.clone())
            .collect();
        let first = ids
            .first()
            .ok_or_else(|| format!("no skywars maps for `{mode}`"))?;
        let msgs = Arc::new(Messages::load_dir(&dir.join("lang"))?);
        let mut g = SkyWarsGame::new(c, first, msgs)?;
        inst.use_map(first)?;
        inst.set_frost_rules(g.frost_rules());
        g.rotation = Rotation::new(ids);
        g.rng_state = Uuid::new_v4().as_u64_pair().0 | 1;
        Ok(g)
    });
    match loaded {
        Ok(g) => inst.insert_resource(g),
        Err(e) => tracing::error!("skywars init failed: {e}"),
    }
}

/// The instances of a full server: one per mode.
pub fn setups() -> Vec<(String, Setup)> {
    ["skywars", "skywars-team"]
        .into_iter()
        .map(|n| (n.to_owned(), setup()))
        .collect()
}

pub fn load_map(content_dir: &Path, map_id: &str) -> Result<SkyWarsGame, String> {
    let c = SwContent::load_dir(&content_dir.join("skywars"))?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    SkyWarsGame::new(c, map_id, msgs)
}

pub fn install(reg: &mut Registry) {
    matchflow::install(reg);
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
    reg.hooks.interact.on(on_interact);
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.item_drop.on(|inst, ev| {
        if !in_play(inst, ev.player) {
            ev.cancelled = true;
        }
    });
    reg.hooks.chat.on(on_chat);
    reg.hooks.command.on(|inst, ev| {
        if !in_play(inst, ev.player) {
            return;
        }
        let Some((allowed, blocked)) = inst.resource::<SkyWarsGame>().map(|g| {
            (
                g.settings.commands_allowed_in_game.clone(),
                g.msg("game.command-blocked", &[]),
            )
        }) else {
            return;
        };
        if !mg::command_allowed(inst, ev.player, &ev.line, &allowed, &["sw", "skywars"]) {
            ev.cancelled = true;
            inst.send_message(ev.player, &blocked);
        }
    });

    let t = &mut reg.commands;
    for cmd in ["sw", "skywars"] {
        let node = t.literal(ROOT, cmd);
        t.executes(node, CommandFn(cmd_status));
        for leave in ["leave", "quit"] {
            let sub = t.literal(node, leave);
            t.executes(sub, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
        }
        let vote = t.literal(node, "vote");
        t.executes(vote, CommandFn(|inst, u, _| open_votes(inst, u)));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(|inst, u, _| mg::send_to_lobby(inst, u)));
}

/// Alive in a running match: the only players who may touch the world, chests and items.
fn in_play(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<SkyWarsGame>()
        .is_some_and(|g| g.state == SwMatchState::Playing && g.alive.contains(&player))
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    if let Some(action) = mg::tool_action(inst, ev) {
        ev.cancelled = true;
        match action.as_str() {
            "vote" => open_votes(inst, player),
            "kit" => open_vote_options(inst, player, VoteKind::Kit),
            "leave" => mg::send_to_lobby(inst, player),
            _ => {}
        }
        return;
    }
    if !in_play(inst, player) {
        ev.cancelled = true;
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let player = ev.player;
    if let Some(action) = mg::clicked_button(inst, ev) {
        ev.cancelled = true;
        let mut parts = action.splitn(3, ':');
        match (
            parts.next(),
            parts.next().and_then(VoteKind::from_key),
            parts.next(),
        ) {
            (Some("options"), Some(kind), _) => open_vote_options(inst, player, kind),
            (Some("cast"), Some(kind), Some(option)) => cast_vote(inst, player, kind, option),
            (Some("votes"), ..) => open_votes(inst, player),
            _ => inst.close_display(player, ev.container),
        }
        return;
    }
    if !in_play(inst, player) {
        ev.cancelled = true;
    }
}

// ---- votes ----------------------------------------------------------------------------------------

fn may_vote(g: &SkyWarsGame, player: Uuid) -> bool {
    matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting)
        && g.everyone.contains(&player)
        && !(g.state == SwMatchState::Starting && g.timer <= 0)
}

fn option_name(g: &SkyWarsGame, kind: VoteKind, option: &str) -> Component {
    if option == "random" {
        g.msg("vote.random", &[])
    } else if kind == VoteKind::Kit {
        Component::text(g.kits.get(option).map_or(option, |k| k.name.as_str()))
    } else {
        g.msg(&format!("vote.{}.{option}", kind.key()), &[])
    }
}

fn open_votes(inst: &mut Instance, player: Uuid) {
    let Some((title, buttons)) = inst
        .resource::<SkyWarsGame>()
        .filter(|g| may_vote(g, player))
        .map(|g| {
            let mut buttons: Vec<Button> = VoteKind::ALL
                .into_iter()
                .filter(|k| *k != VoteKind::Kit || g.settings.kit_voting)
                .map(|kind| {
                    let icon = match kind {
                        VoteKind::Chest => "chest",
                        VoteKind::Health => "golden_apple",
                        VoteKind::Time => "clock",
                        VoteKind::Weather => "water_bucket",
                        VoteKind::Modifier => "potion",
                        VoteKind::Kit => "ender_eye",
                    };
                    let mine = match g.votes.choice(player, kind) {
                        Some(o) => option_name(g, kind, o),
                        None => g.msg("vote.none", &[]),
                    };
                    let label = g.msg(
                        "vote.category",
                        &[
                            (
                                "vote",
                                Placeholder::Component(g.msg(&format!("vote.{}", kind.key()), &[])),
                            ),
                            ("mine", Placeholder::Component(mine)),
                        ],
                    );
                    Button::new(icon, label, format!("options:{}", kind.key())).lore(g.msg("vote.body", &[]))
                })
                .collect();
            buttons.push(Button::new("barrier", g.msg("menu.close", &[]), "close"));
            (g.msg("vote.title", &[]), buttons)
        })
    else {
        return;
    };
    mg::open_buttons(inst, player, title, buttons);
}

fn open_vote_options(inst: &mut Instance, player: Uuid, kind: VoteKind) {
    let Some((title, buttons)) = inst
        .resource::<SkyWarsGame>()
        .filter(|g| may_vote(g, player))
        .map(|g| {
            let mut kits: Vec<&str> = g.kits.keys().map(String::as_str).collect();
            kits.sort_unstable();
            let options: Vec<&str> = if kind == VoteKind::Kit {
                kits
            } else {
                kind.options().to_vec()
            };
            let mut buttons: Vec<Button> = options
                .into_iter()
                .chain(["random"])
                .map(|option| {
                    let icon = match g.kits.get(option) {
                        Some(k) if kind == VoteKind::Kit => k.icon.clone(),
                        _ if g.votes.choice(player, kind) == Some(option) => "lime_dye".to_owned(),
                        _ => "paper".to_owned(),
                    };
                    let label = g.msg(
                        "vote.option",
                        &[
                            ("option", Placeholder::Component(option_name(g, kind, option))),
                            (
                                "count",
                                Placeholder::Text(g.votes.count(kind, option).to_string()),
                            ),
                        ],
                    );
                    Button::new(&icon, label, format!("cast:{}:{option}", kind.key()))
                })
                .collect();
            buttons.push(Button::new("arrow", g.msg("menu.back", &[]), "votes"));
            let vote = Placeholder::Component(g.msg(&format!("vote.{}", kind.key()), &[]));
            (g.msg("vote.options.title", &[("vote", vote)]), buttons)
        })
    else {
        return;
    };
    mg::open_buttons(inst, player, title, buttons);
}

fn cast_vote(inst: &mut Instance, player: Uuid, kind: VoteKind, option: &str) {
    let Some(msg) = inst.resource_mut::<SkyWarsGame>().and_then(|g| {
        if !may_vote(g, player) {
            return None;
        }
        g.votes.cast(player, kind, option);
        Some(g.msg(
            "vote.cast",
            &[
                (
                    "vote",
                    Placeholder::Component(g.msg(&format!("vote.{}", kind.key()), &[])),
                ),
                ("option", Placeholder::Component(option_name(g, kind, option))),
            ],
        ))
    }) else {
        return;
    };
    inst.send_message(player, &msg);
    sound::click(inst, player);
    open_votes(inst, player);
}

// ---- chat -----------------------------------------------------------------------------------------

/// Spectators talk among themselves; on team maps the living talk to their team, `!` reaches the
/// whole match.
fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    if ev.cancelled || !mg::in_local_chat(inst, player) {
        return;
    }
    let Some((scope, to, line)) = inst.resource::<SkyWarsGame>().and_then(|g| {
        if g.state != SwMatchState::Playing {
            return None;
        }
        if g.spectators.contains(&player) {
            return Some((
                g.msg("chat.spectator", &[]),
                g.spectators.iter().copied().collect::<Vec<_>>(),
                ev.message.clone(),
            ));
        }
        if g.map.team_size < 2 {
            return None;
        }
        if let Some(rest) = ev.message.strip_prefix('!') {
            let all = g.everyone.iter().chain(&g.spectators).copied().collect();
            return Some((g.msg("chat.all", &[]), all, rest.trim().to_owned()));
        }
        let team = g.team_of(player)?;
        Some((g.msg("chat.team", &[]), g.teams[team].clone(), ev.message.clone()))
    }) else {
        return;
    };
    if mg::scoped_chat(inst, player, &line, &scope, &to) {
        ev.cancelled = true;
    }
}

// ---- joining and leaving --------------------------------------------------------------------------

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    if let Some(messages) = inst
        .resource::<SkyWarsGame>()
        .filter(|g| g.map.team_size == 1)
        .map(|g| g.messages.clone())
    {
        mg::show_list_name(inst, &messages, ev.player);
    }
    admit(inst, ev.player);
}

/// Seats a player in a cage, or lets them watch when the match runs or is full.
fn admit(inst: &mut Instance, player: Uuid) {
    let party = mg::party_members(inst, player);
    enum JoinMode {
        Play([i32; 3]),
        Spectate([f64; 3]),
    }
    // Between two matches the next map is not there yet: they take their seat with it.
    if let Some(messages) = inst
        .resource::<SkyWarsGame>()
        .filter(|g| g.rotation.due())
        .map(|g| g.messages.clone())
    {
        matchflow::keep(inst, &messages, player);
        matchflow::make_ghost(inst, &messages, player);
        return;
    }
    let Some(mode) = inst.resource_mut::<SkyWarsGame>().map(|g| {
        if matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting)
            && let Some(team_idx) = {
                // Spawns fill in order, but a party member's team with room comes first.
                let open: Vec<usize> = (0..g.teams.len())
                    .filter(|&i| g.teams[i].len() < g.map.team_size)
                    .collect();
                open.iter()
                    .copied()
                    .find(|&i| g.teams[i].iter().any(|u| party.contains(u)))
                    .or(open.first().copied())
            }
        {
            g.spectators.remove(&player);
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
            matchflow::seat(inst, player);
            prepare(inst, player, 20.0);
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
            give_waiting_items(inst, player);
            announce_count(inst, player, "game.joined");
            mg::join_sound(inst, player);
        }
        JoinMode::Spectate(spec_pos) => {
            inst.teleport(player, spec_pos, None);
            if let Some((messages, over, watching)) = inst.resource::<SkyWarsGame>().map(|g| {
                let over = g.state == SwMatchState::Ending;
                (g.messages.clone(), over, g.msg("game.spectating", &[]))
            }) {
                matchflow::arrive_late(inst, &messages, player, over, &watching);
            }
        }
    }
    let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
        refresh_board(inst, g, player);
        tag_teams(inst, g);
    });
}

/// An empty inventory, no effects and full (`health`) hearts and hunger.
fn prepare(inst: &mut Instance, player: Uuid, health: f32) {
    inst.set_max_health(player, health);
    inst.set_health(player, health);
    inst.set_food(player, 20, 5.0);
    inst.clear_player_effects(player);
    inst.clear_hazards(player);
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
}

fn give_waiting_items(inst: &mut Instance, player: Uuid) {
    let Some(g) = inst.resource::<SkyWarsGame>() else {
        return;
    };
    let vote = mg::action_item(inst, "compass", 1, "vote", g.msg("item.vote", &[]));
    let kit = g
        .settings
        .kit_voting
        .then(|| mg::action_item(inst, "ender_eye", 1, "kit", g.msg("item.kit", &[])));
    let leave = mg::action_item(inst, "iron_door", 1, "leave", g.msg("item.leave", &[]));
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items[4] = vote;
        inv.items[8] = leave;
        if let Some(kit) = kit {
            inv.items[0] = kit;
        }
    }
}

/// "name joined/left (count/max)".
fn announce_count(inst: &Instance, player: Uuid, key: &str) {
    if let Some(g) = inst.resource::<SkyWarsGame>() {
        let name = inst.player_name(player).unwrap_or("Player").to_owned();
        let msg = g.msg(
            key,
            &[
                ("name", Placeholder::Text(name)),
                ("count", Placeholder::Text(g.everyone.len().to_string())),
                ("max", Placeholder::Text(g.map.slots().to_string())),
            ],
        );
        g.broadcast(inst, &msg);
    }
}

/// Coloured team tags over the heads on team maps.
fn tag_teams(inst: &mut Instance, g: &SkyWarsGame) {
    if g.map.team_size < 2 {
        return;
    }
    let tags: Vec<TeamTag> = g
        .teams
        .iter()
        .enumerate()
        .map(|(i, members)| {
            let (name, color, _) = TEAMS[i % TEAMS.len()];
            TeamTag {
                id: format!("sw{i:02}"),
                prefix: Component::text(format!("[{name}] ")).color(color),
                color,
                members: members.clone(),
            }
        })
        .collect();
    mg::show_team_tags(inst, &tags);
}

/// SkyWarsReloaded's standard cage: one floor and one roof block and four walls three high, glass
/// on solo maps and the team's wool on team maps.
fn build_cage(inst: &mut Instance, player: Uuid, base: [i32; 3]) {
    let material = inst
        .resource::<SkyWarsGame>()
        .filter(|g| g.map.team_size > 1)
        .and_then(|g| g.team_of(player))
        .map_or("glass", |t| TEAMS[t % TEAMS.len()].2);
    // The equipped glass colour, except on team maps, where the wool shows the team.
    let equipped = (material == "glass")
        .then(|| cosmetics::cage_block(inst, player))
        .flatten()
        .and_then(|name| inst.block_table().state(&name, &[]));
    let block = equipped
        .or_else(|| inst.block_table().state(&format!("minecraft:{material}"), &[]))
        .unwrap_or(BlockState::AIR);
    let mut blocks = vec![
        BlockPos::new(base[0], base[1] - 1, base[2]),
        BlockPos::new(base[0], base[1] + 3, base[2]),
    ];
    for dy in 0..=2 {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            blocks.push(BlockPos::new(base[0] + dx, base[1] + dy, base[2] + dz));
        }
    }
    clear_spawn(inst, base);
    let was: Vec<(BlockPos, BlockState)> = blocks.iter().map(|&p| (p, inst.block(p))).collect();
    for &p in &blocks {
        inst.place(p, block);
    }
    if let Some(g) = inst.resource_mut::<SkyWarsGame>() {
        for (p, state) in was {
            g.under_cages.entry(p).or_insert(state);
        }
        g.cage_blocks.insert(player, blocks);
    }
}

fn remove_all_cages(inst: &mut Instance, g: &mut SkyWarsGame) {
    g.cage_blocks.clear();
    for (pos, was) in g.under_cages.drain() {
        inst.place(pos, was);
    }
}

/// Some maps keep the watchers' spot in a room of barriers. Ghosts fly but do not pass walls.
fn open_watch_room(inst: &mut Instance, [x, y, z]: [i32; 3]) {
    const FAR: i32 = 16;
    for dy in -FAR..=FAR {
        for dz in -FAR..=FAR {
            for dx in -FAR..=FAR {
                let pos = BlockPos::new(x + dx, y + dy, z + dz);
                if inst.block_table().block_of(inst.block(pos)).name == "minecraft:barrier" {
                    inst.place(pos, BlockState::AIR);
                }
            }
        }
    }
}

/// A full inventory loses nothing: what does not fit falls at the player's feet.
fn give_or_drop(inst: &mut Instance, player: Uuid, stack: ItemStack) {
    let rest = inst.give(player, stack);
    if !rest.is_empty()
        && let Some(pos) = inst.position(player)
    {
        inst.spawn_item(pos, [0.0; 3], rest, 0);
    }
}

/// The maps still hold the editor's spawn markers (a diamond block at each spawn): nobody may
/// stand in one, or find nine diamonds on every island.
fn clear_spawn(inst: &mut Instance, spawn: [i32; 3]) {
    for dy in 0..=1 {
        let pos = BlockPos::new(spawn[0], spawn[1] + dy, spawn[2]);
        if !inst.block_table().info(inst.block(pos)).is_air {
            inst.place(pos, BlockState::AIR);
        }
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let mut clear_cage = Vec::new();
    let mut seated = false;
    let mut left_match = None;
    let now = inst.ticks();
    // Leaving a fight is no way out of it: the last attacker gets the kill, the items stay.
    if in_play(inst, player) {
        let killer = inst
            .resource_mut::<SkyWarsGame>()
            .and_then(|g| g.credit_kill(player, now));
        cosmetics::on_kill(inst, killer, player, cosmetics::KillLine::Everyone);
        if killer.is_some() {
            kill_feedback(inst, killer, player);
        }
        drop_inventory(inst, player);
        if let Some(g) = inst.resource_mut::<SkyWarsGame>() {
            g.quit.insert(player);
        }
    }
    let name = mg::name_of(inst, player);
    let check_win = inst.resource_mut::<SkyWarsGame>().and_then(|g| {
        g.boards.forget(player);
        g.hearts.remove(&player);
        g.pending_heal.remove(&player);
        seated = g.everyone.remove(&player);
        let was_alive = g.alive.remove(&player);
        if g.state == SwMatchState::Playing
            && was_alive
            && let Some(team) = g.team_of(player)
        {
            g.team_lost_player(team);
            left_match = Some((name, g.alive.len()));
        }
        g.spectators.remove(&player);
        g.last_hit.remove(&player);
        g.cages.remove(&player);
        g.votes.remove_player(player);
        if matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting)
            && let Some(blocks) = g.cage_blocks.remove(&player)
        {
            // Team cages stand side by side: a wall shared with a teammate stays.
            clear_cage = blocks;
            clear_cage.retain(|p| !g.cage_blocks.values().any(|other| other.contains(p)));
        }
        for t in &mut g.teams {
            t.retain(|&u| u != player);
        }
        (g.state == SwMatchState::Playing && g.alive_teams().len() <= 1)
            .then(|| g.alive_teams().first().copied())
    });
    for pos in clear_cage {
        let was = inst
            .resource_mut::<SkyWarsGame>()
            .and_then(|g| g.under_cages.remove(&pos))
            .unwrap_or(BlockState::AIR);
        inst.place(pos, was);
    }
    if seated
        && inst
            .resource::<SkyWarsGame>()
            .is_some_and(|g| matches!(g.state, SwMatchState::Waiting | SwMatchState::Starting))
    {
        announce_count(inst, player, "game.left");
    }
    if let Some((name, left)) = left_match
        && let Some(g) = inst.resource::<SkyWarsGame>()
    {
        let args = [
            ("name", Placeholder::Text(name)),
            ("left", Placeholder::text(left)),
        ];
        g.broadcast(inst, &g.msg("game.quit", &args));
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
        return;
    }
    // Falling out of the world while waiting, watching or after the end.
    let back = inst.resource::<SkyWarsGame>().and_then(|g| {
        (ev.to[1] < g.settings.quick_death_y as f64).then(|| {
            let p = g.cages.get(&player).unwrap_or(&g.map.spectate);
            [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]
        })
    });
    if let Some(pos) = back {
        inst.teleport(player, pos, None);
    }
}

fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    let now = inst.ticks();
    let Some((cancel, thrown)) = inst.resource::<SkyWarsGame>().map(|g| {
        let cancel = g.state != SwMatchState::Playing
            || g.damage_off
            || !g.alive.contains(&ev.victim)
            || ev.attacker.is_some_and(|att| {
                // A player who is out (or an arrow they left behind) hits nobody; a player may
                // still hurt themselves, but not a teammate.
                !g.alive.contains(&att)
                    || (att != ev.victim
                        && !g.map.friendly_fire
                        && g.team_of(att).is_some()
                        && g.team_of(att) == g.team_of(ev.victim))
            });
        (cancel, g.settings.snowball_damage.max(g.settings.egg_damage))
    }) else {
        return;
    };
    if cancel {
        ev.cancelled = true;
        return;
    }
    // SkyWarsReloaded: snowballs and eggs hurt (vanilla: 0, no knockback on players).
    if ev.damage_type == "minecraft:thrown" && ev.damage == 0.0 {
        ev.damage = thrown;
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
            wait_second(inst);
        }
        Some(SwMatchState::Starting) => {
            let ready = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                if g.everyone.len() < g.needed_players() {
                    g.state = SwMatchState::Waiting;
                    g.broadcast(inst, &g.msg("game.countdown-stopped", &[]));
                    false
                } else {
                    g.timer -= 1;
                    g.timer <= 0
                }
            });
            if ready == Some(true) {
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    start_match(inst, g);
                });
            } else {
                let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| starting_second(inst, g));
            }
        }
        Some(SwMatchState::Playing) => {
            let pvp_on = inst.resource_mut::<SkyWarsGame>().is_some_and(|g| {
                if !g.damage_off {
                    return false;
                }
                g.pvp_remaining_s -= 1;
                g.damage_off = g.pvp_remaining_s > 0;
                !g.damage_off
            });
            if pvp_on {
                let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    announce(inst, g, "", "title.pvp-on", "game.pvp-on");
                });
            }
            let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| warn_second(inst, g));
            snowfall(inst);
            let (events_due, border_spec) = {
                let g = inst.resource_mut::<SkyWarsGame>().unwrap();
                g.elapsed_s += 1;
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
            // The border may have ended the match.
            let still_on = inst
                .resource::<SkyWarsGame>()
                .is_some_and(|g| g.state == SwMatchState::Playing);
            for name in events_due.into_iter().filter(|_| still_on) {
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
            let winners: Vec<Uuid> = inst
                .resource_mut::<SkyWarsGame>()
                .filter(|g| g.settings.fireworks && g.fireworks_left > 0)
                .and_then(|g| {
                    g.fireworks_left -= 1;
                    g.winning_team.map(|t| g.teams[t].clone())
                })
                .unwrap_or_default();
            for u in winners {
                mg::victory_firework(inst, u);
            }
            if let Some((messages, left)) = inst
                .resource::<SkyWarsGame>()
                .map(|g| (g.messages.clone(), g.timer))
            {
                matchflow::ending_second(inst, &messages, left);
            }
            if finish_now {
                matchflow::go_home(inst);
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    g.reset_for_next_match(inst);
                });
            }
        }
        _ => {}
    }
    idle_second(inst);
    let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
        for u in inst.players() {
            refresh_board(inst, g, u);
        }
        refresh_hearts(inst, g);
    });
}

/// Above the hotbar: how long nobody can be hurt, and who stands outside the border.
fn warn_second(inst: &mut Instance, g: &SkyWarsGame) {
    let grace = (g.damage_off && g.pvp_remaining_s > 0).then(|| {
        let seconds = Placeholder::text(g.pvp_remaining_s);
        g.msg("bar.grace", &[("seconds", seconds)])
    });
    for &u in &g.alive {
        if let Some(line) = &grace {
            mg::action_bar(inst, u, line);
            if g.pvp_remaining_s <= 3 {
                mg::countdown_sound(inst, u, g.pvp_remaining_s);
            }
        } else if let (Some(b), Some(pos)) = (&g.border, inst.position(u))
            && (pos[0] - b.center_x).abs().max((pos[2] - b.center_z).abs()) > b.size / 2.0
        {
            mg::action_bar(inst, u, &g.msg("bar.outside", &[]));
            inst.sound_to(u, "minecraft:block.note_block.bass", 0.8, 0.7);
        }
    }
}

/// Seats and matches do not wait for players who are away.
fn idle_second(inst: &mut Instance) {
    let Some((messages, players, limit)) = inst.resource::<SkyWarsGame>().map(|g| {
        let (players, limit) = match g.state {
            SwMatchState::Waiting => (&g.everyone, IDLE_WAITING),
            SwMatchState::Starting => (&g.everyone, IDLE_STARTING),
            SwMatchState::Playing => (&g.alive, IDLE_PLAYING),
            SwMatchState::Ending => return (g.messages.clone(), Vec::new(), 0),
        };
        (
            g.messages.clone(),
            players.iter().copied().collect::<Vec<_>>(),
            limit,
        )
    }) else {
        return;
    };
    matchflow::idle_second(inst, &messages, &players, limit);
}

/// Waiting: the next map once everyone from the last match is gone, then the countdown.
fn wait_second(inst: &mut Instance) {
    let players = inst.players();
    let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
        if let Some(id) = g.rotation.next_arena(inst)
            && let Some(next) = g.maps.get(&id).cloned()
        {
            match inst.use_map(&id) {
                Ok(()) => {
                    g.teams = vec![Vec::new(); next.teams.len()];
                    g.map = next;
                }
                Err(e) => tracing::error!("skywars map {id}: {e}"),
            }
        }
    });
    let Some((room, unseated)) = inst.resource_mut::<SkyWarsGame>().map(|g| {
        let unseated: Vec<Uuid> = players.into_iter().filter(|u| !g.everyone.contains(u)).collect();
        (g.map.slots().saturating_sub(g.everyone.len()), unseated)
    }) else {
        return;
    };
    let ready = inst
        .resource_scope(|inst, g: &mut SkyWarsGame| g.rotation.strays(inst, &unseated, room))
        .unwrap_or_default();
    for u in ready {
        admit(inst, u);
    }
    if let Some(g) = inst.resource_mut::<SkyWarsGame>()
        && g.everyone.len() >= g.needed_players()
    {
        g.state = SwMatchState::Starting;
        g.timer = g.settings.wait_timer;
    }
}

fn starting_second(inst: &mut Instance, g: &mut SkyWarsGame) {
    if g.state != SwMatchState::Starting {
        return;
    }
    let seconds = || Placeholder::Text(g.timer.to_string());
    if g.timer <= 5 {
        let sub = g.msg("title.countdown-sub", &[]);
        for &u in &g.everyone {
            mg::countdown(inst, &g.messages, u, g.timer, &sub);
        }
    }
    if g.timer % 5 == 0 || g.timer <= 5 {
        g.broadcast(inst, &g.msg("game.starting", &[("seconds", seconds())]));
    }
}

/// A title for everyone and a chat line (empty key: no text there).
fn announce(inst: &mut Instance, g: &SkyWarsGame, title: &str, subtitle: &str, message: &str) {
    let text = |key: &str| {
        if key.is_empty() {
            Component::text("")
        } else {
            g.msg(key, &[])
        }
    };
    let (title, subtitle) = (text(title), text(subtitle));
    for &u in g.everyone.iter().chain(&g.spectators) {
        mg::title(inst, u, &title, &subtitle, (10, 70, 20));
    }
    g.broadcast(inst, &g.msg(message, &[]));
}

fn event_key(name: &str) -> Option<&'static str> {
    match name {
        "DisableRegenEvent" => Some("no-regen"),
        "ShrinkingBorderEvent" => Some("border"),
        "BreezeSupplyEvent" => Some("breeze"),
        "FrostEvent" => Some("frost"),
        _ => None,
    }
}

/// `SwBoard`.
fn refresh_board(inst: &mut Instance, g: &mut SkyWarsGame, player: Uuid) {
    let blank = || Component::text("");
    let text = |s: String| Placeholder::Text(s);
    let map = g.msg("board.map", &[("map", text(g.map.display_name.clone()))]);
    let mut lines = Vec::new();
    match g.state {
        SwMatchState::Waiting | SwMatchState::Starting => {
            lines.push(map);
            lines.push(g.msg(
                "board.players",
                &[
                    ("count", text(g.everyone.len().to_string())),
                    ("max", text(g.map.slots().to_string())),
                ],
            ));
            lines.push(blank());
            lines.push(if g.state == SwMatchState::Starting {
                g.msg("board.starting", &[("seconds", text(g.timer.to_string()))])
            } else {
                g.msg("board.waiting", &[])
            });
            lines.push(blank());
            let mode = g.msg(&format!("mode.{}", g.map.mode()), &[]);
            lines.push(g.msg("board.mode", &[("mode", Placeholder::Component(mode))]));
        }
        SwMatchState::Playing | SwMatchState::Ending => {
            lines.push(g.msg("board.alive", &[("n", text(g.alive.len().to_string()))]));
            lines.push(g.msg("board.time", &[("time", text(mg::clock(g.elapsed_s)))]));
            if let Some((key, left)) = g.next_event() {
                let event = g.msg(&format!("event.{key}.name"), &[]);
                lines.push(g.msg(
                    "board.event",
                    &[
                        ("event", Placeholder::Component(event)),
                        ("time", text(mg::clock(left))),
                    ],
                ));
            }
            lines.push(blank());
            let kills = g.kills.get(&player).copied().unwrap_or(0);
            lines.push(g.msg("board.match-kills", &[("n", text(kills.to_string()))]));
            if g.map.team_size > 1
                && let Some(team) = g.team_of(player)
            {
                lines.push(g.msg("board.team", &[("team", Placeholder::Component(team_name(team)))]));
            }
            lines.push(map);
        }
    }
    let title = g.msg("board.title", &[]);
    g.boards.show(inst, &g.messages, player, &title, lines);
}

/// Hearts under the names (SkyWarsReloaded's `showHealth`), sent only when they changed.
fn refresh_hearts(inst: &mut Instance, g: &mut SkyWarsGame) {
    const OBJECTIVE: &str = "meteus_hp";
    if !g.settings.show_health || g.state != SwMatchState::Playing {
        return;
    }
    let now: Vec<(String, i32)> = g
        .alive
        .iter()
        .filter_map(|&u| Some((inst.player_name(u)?.to_owned(), inst.health(u)?.ceil() as i32)))
        .collect();
    let label = Component::text("❤").color(Named::Red);
    for viewer in inst.players() {
        let first = !g.hearts.contains_key(&viewer);
        let shown = g.hearts.entry(viewer).or_default();
        let Some(mut hud) = inst.hud(viewer) else { continue };
        if first {
            hud.objective(OBJECTIVE, &label, None);
            hud.display(SLOT_BELOW_NAME, OBJECTIVE);
        }
        for (name, hp) in &now {
            if shown.get(name) != Some(hp) {
                hud.score(name, OBJECTIVE, *hp, None);
                shown.insert(name.clone(), *hp);
            }
        }
    }
}

fn start_match(inst: &mut Instance, g: &mut SkyWarsGame) {
    g.state = SwMatchState::Playing;
    g.elapsed_s = 0;
    g.pvp_remaining_s = g.settings.pvp_timer;
    g.damage_off = g.settings.pvp_timer > 0;

    g.match_id = Uuid::new_v4();
    g.started_at_ms = now_ms();
    g.lineup = g.teams.clone();
    g.eliminated.clear();
    g.schedule_events();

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
    if g.snow_biome_applied {
        // SkyWarsReloaded made it snow by turning the map's biome cold.
        const ALL: i32 = 1 << 20;
        inst.fill_biome(
            BlockPos::new(-ALL, -ALL, -ALL),
            BlockPos::new(ALL, ALL, ALL),
            "minecraft:snowy_plains",
        );
    }

    let chest_tier = res.get(&VoteKind::Chest).map(String::as_str).unwrap_or("normal");
    fill_all_chests(inst, g, chest_tier);
    remove_all_cages(inst, g);
    g.cages.clear();
    for spawn in g.map.teams.iter().flatten() {
        clear_spawn(inst, *spawn);
    }
    open_watch_room(inst, g.map.spectate);

    let hp_val: f32 = res
        .get(&VoteKind::Health)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(10) as f32
        * 2.0;
    let kit_id = res.get(&VoteKind::Kit).cloned();
    let kit_def = kit_id.as_ref().and_then(|id| g.kits.get(id)).cloned();
    let modifier = res.get(&VoteKind::Modifier).map(String::as_str).unwrap_or("none");

    let map_name = || Placeholder::Text(g.map.display_name.clone());
    let title = g.msg("title.start", &[("map", map_name())]);
    let sub = g.msg("title.start-sub", &[("map", map_name())]);
    let players: Vec<Uuid> = g.alive.iter().copied().collect();
    for u in players {
        if let Some(id) = inst.menu_id(u) {
            inst.close_display(u, id);
        }
        inst.set_game_mode_of(u, 0);
        prepare(inst, u, hp_val);
        mg::title(inst, u, &title, &sub, (10, 70, 20));
        mg::start_sound(inst, u);
        if let Some(kit) = &kit_def {
            give_kit(inst, u, kit);
        }
        apply_modifier(inst, g, u, modifier);
    }
    let named = |kind: VoteKind| {
        Placeholder::Component(
            res.get(&kind)
                .map_or_else(|| Component::text("-"), |option| option_name(g, kind, option)),
        )
    };
    let results = VoteKind::ALL.map(|k| {
        let kind = g.msg(&format!("vote.{}", k.key()), &[]);
        let row = [("vote", Placeholder::Component(kind)), ("option", named(k))];
        (g.msg("game.votes.kind", &row), g.msg("game.votes.option", &row))
    });
    let mut lines = vec![g.msg("game.votes", &[])];
    lines.extend(platform_ui::table::pairs(results.into()));
    g.broadcast(inst, &mc_text::layout::join_lines(lines));
    if g.damage_off {
        let seconds = Placeholder::Text(g.pvp_remaining_s.to_string());
        g.broadcast(inst, &g.msg("game.pvp-timer", &[("seconds", seconds)]));
    }
}

fn fill_all_chests(inst: &mut Instance, g: &mut SkyWarsGame, tier: &str) {
    let basic_table = g.loot.get(tier).cloned();
    let center_key = format!("{tier}_center");
    let center_table = g.loot.get(&center_key).or(basic_table.as_ref()).cloned();
    let mut done = HashSet::new();
    for (table, positions) in [
        (basic_table, g.map.chests.clone()),
        (center_table, g.map.center_chests.clone()),
    ] {
        let Some(table) = table else { continue };
        for pos in positions {
            let pos = BlockPos::new(pos[0], pos[1], pos[2]);
            // Both halves of a large chest may be listed: it is one inventory, filled once.
            let halves = chest_halves(inst, pos);
            if halves.iter().any(|h| !done.insert(*h)) {
                continue;
            }
            let cap = if halves.len() > 1 {
                g.settings.max_double_chest_items
            } else {
                g.settings.max_chest_items
            };
            let mut items = roll_chest_items(inst, g, &table, halves.len() * 27, cap);
            for half in halves {
                let rest = items.split_off(27);
                inst.set_container_items(half, items);
                items = rest;
            }
        }
    }
}

/// The blocks of the chest at `pos`: itself, or both halves of a large chest (upper half first).
fn chest_halves(inst: &Instance, pos: BlockPos) -> Vec<BlockPos> {
    let table = inst.block_table();
    let kind_at = |p: BlockPos| {
        let key = table.state_name(inst.block(p));
        let prop = |name: &str| {
            key.split(['[', ',', ']'])
                .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
                .map(str::to_owned)
        };
        Some((key.split('[').next()?.to_owned(), prop("type")?, prop("facing")?))
    };
    let Some((block, half, facing)) = kind_at(pos) else {
        return vec![pos];
    };
    // `ChestBlock.getConnectedDirection`: a left half continues clockwise of its facing.
    let clockwise = match facing.as_str() {
        "north" => [1, 0],
        "east" => [0, 1],
        "south" => [-1, 0],
        _ => [0, -1],
    };
    let sign = match half.as_str() {
        "left" => 1,
        "right" => -1,
        _ => return vec![pos],
    };
    let other = BlockPos::new(pos.x + clockwise[0] * sign, pos.y, pos.z + clockwise[1] * sign);
    match kind_at(other) {
        Some((b, k, f)) if b == block && f == facing && k != half && k != "single" => {
            if half == "right" {
                vec![pos, other]
            } else {
                vec![other, pos]
            }
        }
        _ => vec![pos],
    }
}

/// SkyWarsReloaded's roll: every item of every chance group lands in a random free slot with that
/// chance, up to the maximum (one slot always stays free).
fn roll_chest_items(
    inst: &Instance,
    g: &mut SkyWarsGame,
    table: &SwLootTable,
    size: usize,
    cap: usize,
) -> Vec<ItemStack> {
    let mut items = vec![ItemStack::EMPTY; size];
    let mut slots: Vec<usize> = (0..size).collect();
    for i in (1..size).rev() {
        slots.swap(i, (g.next_rand() >> 8) as usize % (i + 1));
    }
    let cap = cap.min(size - 1);
    let mut added = 0;
    for roll in &table.rolls {
        for item in &roll.items {
            if ((g.next_rand() >> 8) % 100) as i32 >= roll.chance {
                continue;
            }
            let stack = item.build_stack(inst.item_table());
            if stack.is_empty() {
                continue;
            }
            items[slots[added]] = stack;
            added += 1;
            if added >= cap {
                return items;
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
                // Shields and totems go to the off hand (SkyWarsReloaded kit layout).
                let off_hand = def.item_type.eq_ignore_ascii_case("SHIELD")
                    || def.item_type.eq_ignore_ascii_case("TOTEM_OF_UNDYING");
                if off_hand
                    && let Some(inv) = inst.inventory_mut(player)
                    && inv.items[40].is_empty()
                {
                    inv.items[40] = stack;
                } else if let Some(inv) = inst.inventory_mut(player)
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
            inst.add_effect(player, "minecraft:speed", 0, i32::MAX);
        }
        // "돌풍 & 저중력": wind charges and slow falling for the whole match.
        "wind" => {
            inst.add_effect(player, "minecraft:slow_falling", 0, i32::MAX);
            if let Some(id) = inst.item_table().get("minecraft:wind_charge") {
                inst.give(player, ItemStack::new(id, 8));
            }
        }
        _ => {}
    }
}

fn fire_event(inst: &mut Instance, g: &mut SkyWarsGame, name: &str) {
    if let Some(key) = event_key(name) {
        let part = |p: &str| format!("event.{key}.{p}");
        announce(inst, g, &part("title"), &part("subtitle"), &part("message"));
    }
    match name {
        "DisableRegenEvent" => {
            g.regen_off = true;
            inst.set_natural_regeneration(false);
        }
        "ShrinkingBorderEvent" => {
            let ev = g.map.events.get(name);
            let start = ev
                .and_then(|e| e.starting_border_size)
                .unwrap_or_else(|| g.island_span());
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
        "FrostEvent" => {
            let Some(ev) = g.settings.frost_event.clone() else {
                return;
            };
            g.snow_until_s = g.elapsed_s + ev.snow_seconds;
            for &u in &g.alive {
                for item in &ev.items {
                    let stack = item.build_stack(inst.item_table());
                    inst.give(u, stack);
                }
                inst.sound_to(u, "minecraft:entity.ice_ball.break", 1.0, 0.6);
            }
        }
        "BreezeSupplyEvent" => {
            let wc = inst.item_table().get("minecraft:wind_charge");
            let alive: Vec<Uuid> = g.alive.iter().copied().collect();
            for u in alive {
                if let Some(id) = wc {
                    give_or_drop(inst, u, ItemStack::new(id, 4));
                }
                // A shorter effect never replaces the "wind" modifier's endless one.
                inst.add_effect(u, "minecraft:slow_falling", 0, 15 * 20);
            }
        }
        _ => {}
    }
}

/// The snow of the running "한파": flakes around everyone alive, once a second.
fn snowfall(inst: &Instance) {
    let Some(g) = inst.resource::<SkyWarsGame>() else {
        return;
    };
    if g.elapsed_s >= g.snow_until_s {
        return;
    }
    for &u in &g.alive {
        if let Some([x, y, z]) = inst.position(u) {
            let above = [x, y + 5.0, z];
            inst.spawn_particle(above, "minecraft:snowflake", [6.0, 2.0, 6.0], 0.02, 60, false);
        }
    }
}

fn eliminate(inst: &mut Instance, player: Uuid) {
    let now = inst.ticks();
    let Some((spec_pos, killer, winner_team)) = inst.resource_mut::<SkyWarsGame>().and_then(|g| {
        if !g.alive.remove(&player) {
            return None;
        }
        g.spectators.insert(player);
        if let Some(team) = g.team_of(player) {
            g.team_lost_player(team);
        }
        let killer = g.credit_kill(player, now);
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
    drop_inventory(inst, player);
    kill_feedback(inst, killer, player);
    inst.teleport(player, spec_pos, None);
    let killer_name = killer.map(|k| mg::name_of(inst, k));
    if let Some((messages, title, sub, watching)) = inst.resource::<SkyWarsGame>().map(|g| {
        (
            g.messages.clone(),
            g.msg("title.died", &[]),
            match killer_name {
                Some(name) => g.msg("title.died-by", &[("killer", Placeholder::Text(name))]),
                None => g.msg("title.died-sub", &[]),
            },
            g.msg("game.spectating", &[]),
        )
    }) {
        matchflow::make_ghost(inst, &messages, player);
        mg::title(inst, player, &title, &sub, (10, 70, 20));
        inst.send_message(player, &watching);
    }
    if inst
        .resource::<SkyWarsGame>()
        .is_some_and(|g| g.alive_teams().len() <= 1)
    {
        end_match(inst, winner_team);
    }
}

/// Everything the player carries, the cursor and the crafting grid included, falls where they are.
fn drop_inventory(inst: &mut Instance, player: Uuid) {
    inst.close_inventory(player);
    let Some(pos) = inst.position(player) else { return };
    let stacks: Vec<ItemStack> = inst
        .inventory_mut(player)
        .map(|inv| {
            let held = inv.items.iter().filter(|s| !s.is_empty()).cloned().collect();
            inv.items.fill(ItemStack::EMPTY);
            held
        })
        .unwrap_or_default();
    for st in stacks {
        inst.spawn_item(pos, [0.0; 3], st, 40);
    }
}

/// The killer hears and reads it; a death nobody caused has a line of its own (the kill line of
/// the killer's style is already out).
fn kill_feedback(inst: &mut Instance, killer: Option<Uuid>, victim: Uuid) {
    let name = Placeholder::Text(mg::name_of(inst, victim));
    let key = if killer.is_some() {
        "game.kill-bar"
    } else {
        "game.died"
    };
    let Some(line) = inst
        .resource::<SkyWarsGame>()
        .map(|g| g.msg(key, &[("name", name)]))
    else {
        return;
    };
    match killer {
        Some(k) => {
            inst.sound_to(k, "minecraft:entity.player.levelup", 0.9, 1.4);
            mg::action_bar(inst, k, &line);
        }
        None => {
            if let Some(g) = inst.resource::<SkyWarsGame>() {
                g.broadcast(inst, &line);
            }
        }
    }
}

fn end_match(inst: &mut Instance, winner: Option<usize>) {
    let _ = inst.resource_scope(|inst, g: &mut SkyWarsGame| {
        if g.state == SwMatchState::Ending {
            return;
        }
        g.state = SwMatchState::Ending;
        g.damage_off = true;
        g.winning_team = winner;
        g.timer = g.settings.time_after_match.max(1);
        let winners = winner.map(|w| g.teams[w].clone()).unwrap_or_default();
        cosmetics::on_win(inst, &winners);
        g.fireworks_left = 10;
        matchflow::finish(inst, &g.messages);
        let winners: &[Uuid] = winner.map_or(&[], |t| &g.teams[t]);
        result(inst, g, winners).send(inst, &g.messages);
        for &u in &g.everyone {
            let finish = if winners.contains(&u) {
                Finish::Victory
            } else {
                Finish::Defeat
            };
            mg::finish_effect(inst, &g.messages, u, finish, &g.map.display_name);
        }
        record_match(inst, g);
    });
}

/// The winners and the players with the most kills, in chat.
fn result(inst: &Instance, g: &SkyWarsGame, winners: &[Uuid]) -> MatchResult {
    let names: Vec<String> = winners.iter().map(|&u| mg::name_of(inst, u)).collect();
    let mut head = vec![
        g.msg("board.title", &[]),
        if names.is_empty() {
            g.msg("game.nobody-won", &[])
        } else {
            g.msg("game.won", &[("names", Placeholder::Text(names.join(", ")))])
        },
    ];
    let kills: Vec<Standing> = g
        .kills
        .iter()
        .filter(|(_, kills)| **kills > 0)
        .map(|(&u, &kills)| Standing {
            ids: vec![u],
            name: mg::name_of(inst, u),
            key: vec![i64::from(kills)],
            values: vec![format!("{kills}킬")],
        })
        .collect();
    if !kills.is_empty() {
        head.push(g.msg("game.top-kills", &[]));
    }
    MatchResult {
        head,
        standings: kills,
    }
}

/// One record per match: the winner first, then the teams in reverse order of elimination, with
/// `kills × 1 + win 5` coins and experience.
fn record_match(inst: &Instance, g: &SkyWarsGame) {
    let mut order: Vec<usize> = g.winning_team.into_iter().collect();
    for &t in g.eliminated.iter().rev() {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    for t in 0..g.lineup.len() {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    order.retain(|&t| g.lineup.get(t).is_some_and(|l| !l.is_empty()));
    let s = &g.settings;
    let sides: Vec<SideResult> = order
        .iter()
        .enumerate()
        .map(|(i, &team)| {
            let team_won = g.winning_team == Some(team);
            let members = g.lineup[team]
                .iter()
                .map(|&uuid| {
                    let kills = i64::from(g.kills.get(&uuid).copied().unwrap_or(0));
                    let won = team_won && !g.quit.contains(&uuid);
                    let win = i64::from(won);
                    MemberResult {
                        uuid,
                        won,
                        coins: kills * s.coins_for_kill + win * s.coins_for_win,
                        counters: vec![
                            ("games", CounterOp::Add, 1),
                            (if won { "wins" } else { "losses" }, CounterOp::Add, 1),
                            ("kills", CounterOp::Add, kills),
                            ("deaths", CounterOp::Add, i64::from(!g.alive.contains(&uuid))),
                            ("xp", CounterOp::Add, kills * s.xp_for_kill + win * s.xp_for_win),
                        ],
                    }
                })
                .collect();
            SideResult {
                team: (team + 1).to_string(),
                placement: i as i32 + 1,
                members,
            }
        })
        .collect();
    if sides.len() > 1 {
        for m in sides.iter().flat_map(|s| &s.members).filter(|m| m.coins > 0) {
            let kills = g.kills.get(&m.uuid).copied().unwrap_or(0);
            let msg = g.msg(
                "game.reward",
                &[
                    ("coins", Placeholder::Text(m.coins.to_string())),
                    ("kills", Placeholder::Text(kills.to_string())),
                ],
            );
            inst.send_message(m.uuid, &msg);
        }
    }
    mg::record_outcome(
        inst,
        &Outcome {
            match_id: g.match_id,
            game: "skywars",
            mode: format!("skywars:{}", g.map.mode()),
            map: g.map.id.clone(),
            started_at_ms: g.started_at_ms,
            data: serde_json::json!({ "map": g.map.id, "seconds": g.elapsed_s }),
            sides,
        },
    );
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<SkyWarsGame>().map_or_else(
        || Component::text("SkyWars"),
        |g| {
            Component::text(format!(
                "[스카이워즈] {} ({}, 생존 {}/{})",
                g.map.display_name,
                match g.state {
                    SwMatchState::Waiting => "대기 중",
                    SwMatchState::Starting => "곧 시작",
                    SwMatchState::Playing => "진행 중",
                    SwMatchState::Ending => "종료",
                },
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

    /// The sidebar in each phase, inside the frame every sidebar has.
    #[test]
    fn golden_sidebars() {
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let game = load_map(&content, "mushroom").unwrap();
        let tpl = sim_ctx().maps.template("lobby2").unwrap();
        let s = Setup {
            profile: SimProfile::arena(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(sim_ctx(), "skywars", tpl, ([0.5, 70.0, 0.5], 0.0), &s);
        inst.insert_resource(game);
        let p = Uuid::from_u128(1);
        attach(&mut inst, p, "Hero");
        let mut board = |change: fn(&mut SkyWarsGame, Uuid)| {
            inst.resource_scope(|inst, g: &mut SkyWarsGame| {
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
                "스카이워즈",
                "<white> ",
                "<white>맵 : <yellow>Mushroom",
                "<white>인원 : <green>1<gray>/12명",
                "",
                "<gray>인원을 기다리는 중...",
                "",
                "<white>모드 : <yellow>솔로",
                "<white> ",
                "<gray>오늘 <dark_gray>스카이워즈",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
        assert_eq!(
            board(|g, p| {
                g.state = SwMatchState::Playing;
                g.elapsed_s = 65;
                g.kills.insert(p, 2);
            }),
            [
                "스카이워즈",
                "<white> ",
                "<white>남은 플레이어 : <green>1명",
                "<white>경과 시간 : <green>1:05",
                "",
                "<white>처치 : <yellow>2",
                "<white>맵 : <yellow>Mushroom",
                "<white> ",
                "<gray>오늘 <dark_gray>스카이워즈",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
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
                name: None,
                lore: Vec::new(),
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
        assert!(inst.allow_flight(p1), "out, and the match is over");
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
        assert_eq!(c.kits.len(), 10);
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

    #[test]
    fn the_frost_event_kit_and_loot_hold_real_named_items() {
        let c = SwContent::load_dir(&find_content_dir().join("skywars")).unwrap();
        let items = &sim_ctx().globals.items;
        let kits = c
            .kits
            .values()
            .flat_map(|k| k.armor.iter().chain(&k.items).flatten());
        let loot = c
            .loot
            .values()
            .flat_map(|t| t.rolls.iter().flat_map(|r| &r.items));
        let mut cold = 0;
        for def in kits.chain(loot) {
            let s = def.build_stack(items);
            assert!(!s.is_empty(), "{}", def.item_type);
            if ["ICE_BALL", "BRITTLE_ICE", "ICICLE"].contains(&def.item_type.as_str()) {
                cold += 1;
                assert!(
                    s.get(meteus_sim::item::CompKind::Lore).is_some(),
                    "{}",
                    def.item_type
                );
                assert!(s.count <= s.max_stack_size(items), "{}", def.item_type);
            }
        }
        assert!(cold >= 12, "every table has some of the ice: {cold}");

        let (mut inst, _hub) = hub_instance("skywars");
        let players: Vec<Uuid> = (0..2).map(|k| Uuid::from_u128(0xF0_0000 + k)).collect();
        for (k, &u) in players.iter().enumerate() {
            attach(&mut inst, u, &format!("F{k}"));
        }
        let rules = inst.frost_rules();
        assert!(rules.keep_cracking && rules.ice_ball_freeze == 60, "{rules:?}");
        inst.resource_scope(|inst, g: &mut SkyWarsGame| {
            g.start_now(inst);
            g.trigger_event_now(inst, "FrostEvent");
        });
        let ball = items.get("ice_ball").unwrap();
        for &u in &players {
            let n: i32 = inst
                .inventory(u)
                .unwrap()
                .items
                .iter()
                .filter(|s| s.item == ball)
                .map(|s| s.count)
                .sum();
            assert_eq!(n, 4);
        }
        assert_eq!(game(&inst).snow_until_s, 20);
        inst.resource_scope(|inst, g: &mut SkyWarsGame| g.reset_for_next_match(inst));
        assert_eq!(game(&inst).snow_until_s, 0);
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

    fn game(inst: &Instance) -> &SkyWarsGame {
        inst.resource::<SkyWarsGame>().unwrap()
    }

    fn leave(inst: &mut Instance, player: Uuid) {
        inst.push_input(meteus_sim::InMsg::Disconnected { player });
        inst.drain();
    }

    fn run_until(inst: &mut Instance, wanted: SwMatchState, max_ticks: usize) {
        for _ in 0..max_ticks {
            if game(inst).state == wanted {
                return;
            }
            inst.tick();
        }
        panic!("{wanted:?} not reached, still {:?}", game(inst).state);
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

    fn use_slot(inst: &mut Instance, player: Uuid, slot: usize) {
        inst.inventory_mut(player).unwrap().selected = slot;
        inst.fire(&mut hk::Interact {
            player,
            action: hk::InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        });
    }

    fn drop_into_void(inst: &mut Instance, player: Uuid) {
        let from = inst.position(player).unwrap();
        inst.fire(&mut hk::PlayerMove {
            player,
            from,
            to: [from[0], -20.0, from[2]],
            cancelled: false,
        });
    }

    #[test]
    fn two_full_matches_with_menu_votes_rewards_and_the_next_map() {
        let (mut inst, hub) = hub_instance("skywars");
        let ids: Vec<Uuid> = (61..64).map(Uuid::from_u128).collect();
        let mut maps = Vec::new();
        for round in 1..=2i64 {
            maps.push(game(&inst).map.id.clone());
            attach(&mut inst, ids[0], "One");
            for _ in 0..40 {
                inst.tick();
            }
            assert_eq!(game(&inst).state, SwMatchState::Waiting);
            attach(&mut inst, ids[1], "Two");
            run_until(&mut inst, SwMatchState::Starting, 40);
            leave(&mut inst, ids[1]);
            run_until(&mut inst, SwMatchState::Waiting, 40);
            attach(&mut inst, ids[1], "Two");
            attach(&mut inst, ids[2], "Three");
            run_until(&mut inst, SwMatchState::Starting, 40);

            // The compass opens the votes; two votes beat one, and a leaver's vote is gone.
            for (u, chest) in [(ids[0], "op"), (ids[1], "op"), (ids[2], "basic")] {
                use_slot(&mut inst, u, 4);
                click(&mut inst, u, "options:chest");
                click(&mut inst, u, &format!("cast:chest:{chest}"));
            }
            use_slot(&mut inst, ids[0], 0);
            click(&mut inst, ids[0], "cast:kit:armorer");
            let late = Uuid::from_u128(69);
            attach(&mut inst, late, "Late");
            use_slot(&mut inst, late, 4);
            click(&mut inst, late, "options:time");
            click(&mut inst, late, "cast:time:midnight");
            leave(&mut inst, late);

            // Nobody breaks out of a cage.
            let floor = game(&inst).cage_blocks[&ids[0]][0];
            let mut dig = hk::BlockBreak {
                player: ids[0],
                pos: floor,
                state: inst.block(floor),
                drop_items: true,
                cancelled: false,
            };
            inst.fire(&mut dig);
            assert!(dig.cancelled);

            run_until(&mut inst, SwMatchState::Playing, 15 * 20 + 40);
            assert_eq!(game(&inst).vote_result[&VoteKind::Chest], "op");
            assert_eq!(game(&inst).vote_result[&VoteKind::Kit], "armorer");
            assert_eq!(game(&inst).vote_result[&VoteKind::Time], "noon");
            assert!(inst.block_table().info(inst.block(floor)).is_air);
            assert!(inst.menu_id(ids[0]).is_none(), "vote menus close at the start");
            assert!(
                !inst.inventory(ids[0]).unwrap().items[36..40]
                    .iter()
                    .all(ItemStack::is_empty)
            );

            // PvP grace, then a hit that is worth the kill.
            let hit = |inst: &mut Instance, attacker, victim| {
                let mut ev = hk::EntityDamage {
                    victim,
                    attacker: Some(attacker),
                    damage_type: "minecraft:player_attack".into(),
                    damage: 1.0,
                    final_damage: 1.0,
                    cancelled: false,
                };
                inst.fire(&mut ev);
                !ev.cancelled
            };
            assert!(!hit(&mut inst, ids[0], ids[1]));
            for _ in 0..10 * 20 + 20 {
                inst.tick();
            }
            assert!(hit(&mut inst, ids[0], ids[1]));
            drop_into_void(&mut inst, ids[1]);
            assert!(matchflow::is_ghost(&inst, ids[1]));
            assert_eq!(game(&inst).kills[&ids[0]], 1);
            // Someone who is out hits nobody and touches nothing.
            assert!(!hit(&mut inst, ids[1], ids[0]));
            // The other opponent quits: last one standing.
            leave(&mut inst, ids[2]);
            assert_eq!(game(&inst).state, SwMatchState::Ending);
            {
                let h = hub.lock();
                assert_eq!(h.stat_counter(ids[0], "skywars", "wins"), round);
                assert_eq!(h.stat_counter(ids[0], "skywars", "xp"), round * 6);
                assert_eq!(h.stat_counter(ids[2], "skywars", "losses"), round);
                assert_eq!(h.profile(ids[0]).map_or(round * 6, |p| p.coins), round * 6);
            }
            run_until(&mut inst, SwMatchState::Waiting, 15 * 20 + 40);
            assert_eq!(inst.day_time(), 6_000);
            leave(&mut inst, ids[0]);
            leave(&mut inst, ids[1]);
            for _ in 0..20 {
                inst.tick();
            }
        }
        assert_ne!(maps[0], maps[1]);
    }

    fn hit(inst: &mut Instance, attacker: Uuid, victim: Uuid) {
        inst.resource_mut::<SkyWarsGame>().unwrap().damage_off = false;
        let mut ev = hk::EntityDamage {
            victim,
            attacker: Some(attacker),
            damage_type: "minecraft:player_attack".into(),
            damage: 1.0,
            final_damage: 1.0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert!(!ev.cancelled);
    }

    fn start(inst: &mut Instance) {
        inst.resource_scope(|inst, g: &mut SkyWarsGame| g.start_now(inst));
    }

    #[test]
    fn who_leaves_a_fight_leaves_the_kill_and_the_items() {
        let (mut inst, hub) = hub_instance("skywars");
        let ids: Vec<Uuid> = (31..34).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["Hunter", "Runner", "Other"]) {
            attach(&mut inst, *u, n);
        }
        start(&mut inst);
        let diamond = inst.item_table().get("minecraft:diamond").unwrap();
        inst.give(ids[1], ItemStack::new(diamond, 5));
        let at = inst.position(ids[1]).unwrap();
        hit(&mut inst, ids[0], ids[1]);
        leave(&mut inst, ids[1]);
        assert_eq!(game(&inst).kills.get(&ids[0]), Some(&1));
        assert_eq!(inst.count_nearby_items(at, 3.0, "minecraft:diamond"), 5);
        // Nobody hit the last opponent: they are out, but it is nobody's kill.
        leave(&mut inst, ids[2]);
        assert_eq!(game(&inst).state, SwMatchState::Ending);
        assert_eq!(hub.lock().stat_counter(ids[0], "skywars", "kills"), 1);
    }

    #[test]
    fn supplies_reach_a_player_whose_inventory_is_full() {
        let (mut inst, _hub) = hub_instance("skywars");
        let (a, b) = (Uuid::from_u128(35), Uuid::from_u128(36));
        attach(&mut inst, a, "Full");
        attach(&mut inst, b, "Other");
        start(&mut inst);
        let stone = inst.item_table().get("minecraft:stone").unwrap();
        inst.inventory_mut(a)
            .unwrap()
            .items
            .fill(ItemStack::new(stone, 64));
        let at = inst.position(a).unwrap();
        inst.resource_scope(|inst, g: &mut SkyWarsGame| g.trigger_event_now(inst, "BreezeSupplyEvent"));
        assert_eq!(inst.count_nearby_items(at, 2.0, "minecraft:wind_charge"), 4);
    }

    #[test]
    fn a_player_who_quits_alive_does_not_win_with_the_team() {
        let (mut inst, hub) = hub_instance("skywars-team");
        let ids: Vec<Uuid> = (41..44).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["A1", "A2", "B1"]) {
            attach(&mut inst, *u, n);
        }
        start(&mut inst);
        leave(&mut inst, ids[0]);
        drop_into_void(&mut inst, ids[2]);
        assert_eq!(game(&inst).winning_team, Some(0));
        let h = hub.lock();
        assert_eq!(h.stat_counter(ids[1], "skywars", "wins"), 1);
        assert_eq!(h.stat_counter(ids[0], "skywars", "wins"), 0);
        assert_eq!(h.stat_counter(ids[0], "skywars", "losses"), 1);
    }

    #[test]
    fn every_map_closes_in_at_last() {
        for name in ["skywars", "skywars-team"] {
            let (mut inst, _hub) = hub_instance(name);
            for (id, map) in game(&inst).maps.clone() {
                inst.resource_scope(|inst, g: &mut SkyWarsGame| {
                    g.map = map.clone();
                    g.fired_events.clear();
                    g.schedule_events();
                    assert!(g.scheduled_events["ShrinkingBorderEvent"] <= 600, "{id}");
                    g.trigger_event_now(inst, "ShrinkingBorderEvent");
                });
                let (x, z, size) = inst.world_border().unwrap();
                for p in map.teams.iter().flatten() {
                    let far = (f64::from(p[0]) - x).abs().max((f64::from(p[2]) - z).abs());
                    assert!(far < size / 2.0, "{id}: an island starts outside the border");
                }
            }
        }
    }

    #[test]
    fn ghosts_find_players_and_play_again_on_the_next_map() {
        let (mut inst, _hub) = hub_instance("skywars");
        let ids: Vec<Uuid> = (51..54).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["Ghost", "Alive", "Last"]) {
            attach(&mut inst, *u, n);
        }
        start(&mut inst);
        let first = game(&inst).map.id.clone();
        inst.execute_command(ids[0], "again");
        assert!(!matchflow::wants_again(&inst, ids[0]), "not while playing");
        drop_into_void(&mut inst, ids[0]);
        assert!(matchflow::is_ghost(&inst, ids[0]));
        assert!(inst.allow_flight(ids[0]));
        assert!(!inst.can_see(ids[1], ids[0]) && inst.can_see(ids[0], ids[1]));
        // The compass shows the two who still play and takes the ghost to one of them.
        use_slot(&mut inst, ids[0], 0);
        assert_eq!(
            inst.menu_items(ids[0])
                .unwrap()
                .iter()
                .filter(|s| !s.is_empty())
                .count(),
            2
        );
        inst.teleport(ids[1], [20.0, 90.0, 20.0], None);
        click(&mut inst, ids[0], &format!("watch:{}", ids[1]));
        let at = inst.position(ids[0]).unwrap();
        assert!((at[0] - 20.0).abs() < 0.1 && (at[2] - 20.0).abs() < 0.1, "{at:?}");
        // A ghost picks nothing up.
        let mut pick = hk::ItemPickup {
            player: ids[0],
            item_entity: 1,
            stack: ItemStack::EMPTY,
            cancelled: false,
        };
        inst.fire(&mut pick);
        assert!(pick.cancelled);
        // One click on a block arrives twice and counts once.
        use_slot(&mut inst, ids[0], 4);
        use_slot(&mut inst, ids[0], 4);
        assert!(matchflow::wants_again(&inst, ids[0]));

        drop_into_void(&mut inst, ids[1]);
        assert_eq!(game(&inst).state, SwMatchState::Ending);
        assert!(!matchflow::is_ghost(&inst, ids[0]) && inst.can_see(ids[2], ids[0]));
        inst.execute_command(ids[1], "again");
        run_until(&mut inst, SwMatchState::Waiting, 15 * 20 + 40);
        // The winner is on the way to the lobby; the seats come with the next map.
        inst.tick();
        assert!(game(&inst).everyone.is_empty());
        leave(&mut inst, ids[2]);
        run_until(&mut inst, SwMatchState::Starting, 60);
        assert_ne!(game(&inst).map.id, first);
        for u in &ids[..2] {
            assert!(game(&inst).cages.contains_key(u));
            assert!(!matchflow::is_ghost(&inst, *u) && !inst.allow_flight(*u));
            let (at, cage) = (inst.position(*u).unwrap(), game(&inst).cages[u]);
            assert!((at[0] - f64::from(cage[0]) - 0.5).abs() < 0.01);
            let floor = BlockPos::new(cage[0], cage[1] - 1, cage[2]);
            assert!(!inst.block_table().info(inst.block(floor)).is_air);
        }
    }

    #[test]
    fn no_player_stands_in_a_block_and_cages_leave_the_map_as_it_was() {
        for name in ["skywars", "skywars-team"] {
            for (id, map) in game(&hub_instance(name).0).maps.clone() {
                let (mut inst, _hub) = hub_instance(name);
                if map.mode() != game(&inst).map.mode() {
                    continue;
                }
                inst.use_map(&id).unwrap();
                {
                    let g = inst.resource_mut::<SkyWarsGame>().unwrap();
                    g.teams = vec![Vec::new(); map.teams.len()];
                    g.map = map.clone();
                }
                let around = |sp: &[i32; 3]| {
                    let mut at = Vec::new();
                    for (dx, dz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                        for dy in -1..=3 {
                            at.push(BlockPos::new(sp[0] + dx, sp[1] + dy, sp[2] + dz));
                        }
                    }
                    at
                };
                let inside = |sp: &[i32; 3]| [0, 1].map(|dy| BlockPos::new(sp[0], sp[1] + dy, sp[2]));
                let spawns: Vec<[i32; 3]> = map.teams.iter().flatten().copied().collect();
                let marker = |inst: &Instance, p| {
                    inst.block_table().block_of(inst.block(p)).name == "minecraft:diamond_block"
                };
                let before: Vec<(BlockPos, BlockState)> = spawns
                    .iter()
                    .flat_map(around)
                    .filter(|&p| !marker(&inst, p))
                    .map(|p| (p, inst.block(p)))
                    .collect();
                for n in 0..map.slots() as u128 {
                    let u = Uuid::from_u128(500 + n);
                    attach(&mut inst, u, &format!("P{n}"));
                    let c = game(&inst).cages[&u];
                    for p in inside(&c) {
                        assert!(inst.block_table().info(inst.block(p)).is_air, "{id} {c:?}");
                    }
                }
                // Somebody changes their mind; the match starts with an empty cage spot.
                leave(&mut inst, Uuid::from_u128(500));
                start(&mut inst);
                for (p, was) in before {
                    assert_eq!(inst.block(p), was, "{id} {p:?}");
                }
                // Ghosts can leave the watchers' spot.
                let [x, y, z] = map.spectate;
                for d in 1..=12 {
                    for pos in [BlockPos::new(x + d, y + 1, z), BlockPos::new(x, y + d, z)] {
                        let name = &inst.block_table().block_of(inst.block(pos)).name;
                        assert_ne!(name, "minecraft:barrier", "{id} {pos:?}");
                    }
                }
                for p in spawns.iter().flat_map(around) {
                    assert!(!marker(&inst, p), "{id}: an editor marker is left at {p:?}");
                }
            }
        }
    }

    #[test]
    fn listed_chests_exist_on_every_map_and_hold_loot() {
        for id in game(&hub_instance("skywars").0).maps.keys() {
            let (mut inst, _) = hub_instance("skywars");
            inst.use_map(id).unwrap();
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
            let mut g = load_map(&root, id).unwrap();
            fill_all_chests(&mut inst, &mut g, "normal");
            let chests: Vec<[i32; 3]> = g.map.chests.iter().chain(&g.map.center_chests).copied().collect();
            let missing = chests
                .iter()
                .filter(|p| {
                    let state = inst.block(BlockPos::new(p[0], p[1], p[2]));
                    !inst.block_table().block_of(state).name.contains("chest")
                })
                .count();
            assert_eq!(missing, 0, "{id}: listed chests that are not on the map");
        }
    }

    #[test]
    fn every_item_of_a_chance_group_rolls_and_large_chests_fill_once() {
        use crate::content::{SwItemDef, SwLootRoll};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let mut g = load_map(&root, "mushroom").unwrap();
        let item = |ty: &str| SwItemDef {
            item_type: ty.into(),
            amount: None,
            enchants: None,
            potion: None,
            uses: None,
            name: None,
            lore: Vec::new(),
        };
        g.loot.insert(
            "op".into(),
            SwLootTable {
                rolls: vec![SwLootRoll {
                    chance: 100,
                    items: vec![item("diamond"), item("emerald"), item("stick")],
                }],
            },
        );
        g.map.chests = vec![[4, 90, 4], [5, 90, 4]];
        g.map.center_chests.clear();
        let mut inst = test_instance(g);
        for (x, half) in [(4, "left"), (5, "right")] {
            let props = [("facing", "north"), ("type", half)].map(|(k, v)| (k.to_owned(), v.to_owned()));
            let state = inst.block_table().state("minecraft:chest", &props).unwrap();
            inst.place(BlockPos::new(x, 90, 4), state);
        }
        assert_eq!(chest_halves(&inst, BlockPos::new(4, 90, 4)).len(), 2);
        inst.resource_scope(|inst, g: &mut SkyWarsGame| fill_all_chests(inst, g, "op"));
        for x in [4, 5] {
            inst.place(BlockPos::new(x, 90, 4), BlockState::AIR);
        }
        for name in ["minecraft:diamond", "minecraft:emerald", "minecraft:stick"] {
            assert_eq!(inst.count_nearby_items([5.0, 90.5, 4.5], 4.0, name), 1, "{name}");
        }
    }

    #[test]
    fn a_team_map_never_starts_with_one_team_and_spares_teammates() {
        let (mut inst, _hub) = hub_instance("skywars-team");
        inst.resource_mut::<SkyWarsGame>().unwrap().map.min_players = 2;
        let ids: Vec<Uuid> = (71..74).map(Uuid::from_u128).collect();
        attach(&mut inst, ids[0], "A1");
        attach(&mut inst, ids[1], "A2");
        for _ in 0..60 {
            inst.tick();
        }
        // Both sit in the same team: without an opponent nothing starts.
        assert_eq!(game(&inst).team_of(ids[0]), game(&inst).team_of(ids[1]));
        assert_eq!(game(&inst).state, SwMatchState::Waiting);
        attach(&mut inst, ids[2], "B1");
        run_until(&mut inst, SwMatchState::Starting, 40);
        run_until(&mut inst, SwMatchState::Playing, 15 * 20 + 40);
        inst.resource_mut::<SkyWarsGame>().unwrap().damage_off = false;
        let mut friendly = hk::EntityDamage {
            victim: ids[0],
            attacker: Some(ids[1]),
            damage_type: "minecraft:player_attack".into(),
            damage: 1.0,
            final_damage: 1.0,
            cancelled: false,
        };
        inst.fire(&mut friendly);
        assert!(friendly.cancelled);
        // One of two is out: the team still stands. The team wins when the other team is gone.
        drop_into_void(&mut inst, ids[0]);
        assert_eq!(game(&inst).state, SwMatchState::Playing);
        drop_into_void(&mut inst, ids[2]);
        assert_eq!(game(&inst).state, SwMatchState::Ending);
        assert_eq!(game(&inst).winning_team, Some(0));
    }

    #[test]
    fn a_random_vote_picks_a_real_option() {
        let mut votes = VoteBox::default();
        votes.cast(Uuid::from_u128(1), VoteKind::Health, "random");
        for seed in 0..50u64 {
            let r = votes.resolve(
                &["a".into()],
                &HashMap::new(),
                seed.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            );
            assert!(
                VoteKind::Health
                    .options()
                    .contains(&r[&VoteKind::Health].as_str())
            );
            assert_eq!(r[&VoteKind::Kit], "a");
            assert_eq!(r[&VoteKind::Time], "noon");
        }
    }

    #[test]
    fn the_result_lists_the_most_kills_in_columns() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut inst = test_instance(load_map(&root.join("content"), "mushroom").unwrap());
        let ids: Vec<Uuid> = (1..=5).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["terry_taner", "W4PL", "iIl", "uteus", "venhit"]) {
            attach(&mut inst, *u, n);
        }
        let g = inst.resource_mut::<SkyWarsGame>().unwrap();
        g.kills = ids.iter().copied().zip([2, 10, 2, 1, 0]).collect();
        let g = inst.resource::<SkyWarsGame>().unwrap();
        let shown = result(&inst, g, &ids[1..2]).render(&g.messages, ids[3]);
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
        assert_eq!(text[1..4], ["스카이워즈", "승리 » W4PL", "최다 처치"]);
        let names = ["W4PL", "iIl", "terry_taner", "uteus"];
        let places = ["1 |", "2 |", "2 |", "4 |"];
        assert_eq!(table.len(), 4, "the best three and the viewer");
        for ((row, name), place) in text[5..9].iter().zip(names).zip(places) {
            assert!(row.starts_with(place) && row.contains(name), "{row}");
        }
        // Nobody won and nobody killed.
        inst.resource_mut::<SkyWarsGame>().unwrap().kills.clear();
        let g = inst.resource::<SkyWarsGame>().unwrap();
        let empty = result(&inst, g, &[]).render(&g.messages, ids[0]).plain();
        assert!(
            empty.contains("승자 없이") && !empty.contains("최다 처치"),
            "{empty}"
        );
    }
}
