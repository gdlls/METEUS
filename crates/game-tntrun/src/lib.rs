//! TNT Run match logic (`Waiting -> Starting -> Pregame -> Playing -> Ending`):
//! - 10-tick delayed decay of stepped `(plate, support, tnt)` floor triples.
//! - 3 feather double-jumps (`y = 0.85`, horizontal `0.55`).
//! - A golden dandelion now and then that is worth one more double jump ([`pickup`]).
//! - Air-stay (10s) and out-of-bounds elimination into Spectator; last survivor wins.

pub mod content;
mod pickup;

use content::{TntArena, TntContent, TntSettings};
use mc_data::blocks::BlockState;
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
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

/// Ticks between two double jumps (`TNTRun` feather): a held button must not burn all three.
const DOUBLE_JUMP_COOLDOWN: i32 = 10;
/// Falling this low while waiting brings a player back (the bottom of the world plus two).
const WAITING_VOID_Y: f64 = -62.0;
/// Boss bar of the lobby countdown.
const BAR_ID: Uuid = Uuid::from_u128(0x7474_7275_6e5f_4000_8000_0000_0000_0001);

/// Seconds without a move or a look around, in a countdown and while waiting for players.
const IDLE_STARTING: i32 = 90;
const IDLE_WAITING: i32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TntMatchState {
    Waiting,
    Starting,
    Pregame,
    Playing,
    Ending,
}

#[derive(Clone, Debug)]
struct DecayingPlate {
    due_tick: u64,
    plate: BlockPos,
    support: BlockPos,
    tnt: BlockPos,
}

pub struct TntRunGame {
    pub settings: TntSettings,
    pub arena: TntArena,
    pub messages: Arc<Messages>,
    pub state: TntMatchState,
    pub timer: i32,
    pub seconds: i32,
    pub everyone: HashSet<Uuid>,
    pub alive: HashSet<Uuid>,
    pub eliminated_order: Vec<Uuid>,
    pub winner: Option<Uuid>,
    air_ticks_seconds: HashMap<Uuid, i32>,
    scheduled_plates: HashSet<BlockPos>,
    decay_queue: VecDeque<DecayingPlate>,
    decayed_blocks: HashMap<BlockPos, BlockState>,
    tick_accum: u64,
    arenas: BTreeMap<String, TntArena>,
    rotation: Rotation,
    boards: Boards,
    match_id: Uuid,
    started_at_ms: i64,
    /// Everyone who was running when the plates went live (also those who left), for the record.
    runners: Vec<Uuid>,
    /// When a runner went out: the tick and the second of the run.
    out_at: HashMap<Uuid, (u64, i32)>,
}

impl TntRunGame {
    pub fn new(settings: TntSettings, arena: TntArena, messages: Arc<Messages>) -> Self {
        Self {
            settings,
            arena,
            messages,
            state: TntMatchState::Waiting,
            timer: 0,
            seconds: 0,
            everyone: HashSet::new(),
            alive: HashSet::new(),
            eliminated_order: Vec::new(),
            winner: None,
            air_ticks_seconds: HashMap::new(),
            scheduled_plates: HashSet::new(),
            decay_queue: VecDeque::new(),
            decayed_blocks: HashMap::new(),
            tick_accum: 0,
            arenas: BTreeMap::new(),
            rotation: Rotation::default(),
            boards: Boards::default(),
            match_id: Uuid::nil(),
            started_at_ms: 0,
            runners: Vec::new(),
            out_at: HashMap::new(),
        }
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("tntrun", key, args)
    }

    pub fn broadcast(&self, inst: &Instance, msg: &Component) {
        for &u in &self.everyone {
            inst.send_message(u, msg);
        }
    }

    /// Forces transition straight into `Playing` for deterministic unit/scenario testing.
    pub fn force_start_for_test(&mut self, inst: &mut Instance) {
        start_play(inst, self);
    }
}

pub fn setup() -> Setup {
    Setup {
        profile: SimProfile::arcade(),
        install,
        init: init_default,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

fn find_content_dir() -> PathBuf {
    if let Ok(p) = std::env::var("METEUS_CONTENT") {
        let pb = PathBuf::from(p);
        if pb.join("tntrun/tntrun.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("tntrun/tntrun.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

pub fn init_default(inst: &mut Instance) {
    let dir = find_content_dir();
    let loaded = load_first_arena(&dir).and_then(|mut game| {
        inst.use_map(&game.arena.world)?;
        game.rotation = Rotation::new(game.arenas.keys().cloned().collect());
        Ok(game)
    });
    match loaded {
        Ok(game) => inst.insert_resource(game),
        Err(e) => tracing::error!("tntrun init failed: {e}"),
    }
}

pub fn load_first_arena(content_dir: &Path) -> Result<TntRunGame, String> {
    let c = TntContent::load_dir(&content_dir.join("tntrun"))?;
    let arena = c
        .arenas
        .values()
        .next()
        .cloned()
        .ok_or_else(|| "no tntrun arenas defined".to_owned())?;
    let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
    let mut game = TntRunGame::new(c.settings, arena, msgs);
    game.arenas = c.arenas;
    Ok(game)
}

pub fn install(reg: &mut Registry) {
    matchflow::install(reg);
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_move);
    reg.hooks.interact.on(on_interact);
    reg.hooks.tick.on(on_tick);

    reg.hooks.block_break.on(|inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    reg.hooks.block_place.on(|inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    reg.hooks.damage.on(|inst, ev| {
        if inst.resource::<TntRunGame>().is_some() {
            ev.cancelled = true;
        }
    });
    // The tools stay in their slots; nothing else is ever in a runner's inventory.
    reg.hooks.inventory_click.on(|inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    reg.hooks.item_pickup.on(pickup::on_pickup);
    reg.hooks.command.on(|inst, ev| {
        let Some((allowed, blocked)) = inst.resource::<TntRunGame>().and_then(|g| {
            g.everyone.contains(&ev.player).then(|| {
                (
                    g.settings.commands_allowed_in_game.clone(),
                    g.msg("game.command-blocked", &[]),
                )
            })
        }) else {
            return;
        };
        if !mg::command_allowed(inst, ev.player, &ev.line, &allowed, &["tntrun", "tr", "atr"]) {
            ev.cancelled = true;
            inst.send_message(ev.player, &blocked);
        }
    });
    reg.hooks.item_drop.on(|inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });

    let t = &mut reg.commands;
    for name in ["tntrun", "tr", "atr"] {
        let node = t.literal(ROOT, name);
        t.executes(node, CommandFn(cmd_status));
    }
    let leave = t.literal(ROOT, "leave");
    t.executes(leave, CommandFn(cmd_leave));
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    if let Some(messages) = inst.resource::<TntRunGame>().map(|g| g.messages.clone()) {
        mg::show_list_name(inst, &messages, ev.player);
    }
    admit(inst, ev.player);
}

/// Seats a player in the next run, or lets them watch the running one.
fn admit(inst: &mut Instance, player: Uuid) {
    let name = inst.player_name(player).unwrap_or("Player").to_owned();
    // Between two runs the next arena is not there yet: they take their place with it.
    if let Some(messages) = inst
        .resource::<TntRunGame>()
        .filter(|g| g.rotation.due())
        .map(|g| g.messages.clone())
    {
        matchflow::keep(inst, &messages, player);
        matchflow::make_ghost(inst, &messages, player);
        return;
    }
    let Some(join_as_player) = inst.resource_mut::<TntRunGame>().map(|g| {
        let join_as_player = matches!(g.state, TntMatchState::Waiting | TntMatchState::Starting)
            && g.alive.len() < g.arena.max_players;
        g.everyone.insert(player);
        if join_as_player {
            g.alive.insert(player);
        }
        join_as_player
    }) else {
        return;
    };

    inst.set_max_health(player, 20.0);
    inst.set_health(player, 20.0);
    inst.set_food(player, 20, 20.0);
    inst.clear_player_effects(player);
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }

    let _ = inst.resource_scope(|inst, g: &mut TntRunGame| {
        if join_as_player {
            matchflow::seat(inst, player);
            inst.set_game_mode_of(player, 2);
            let w = &g.arena.waiting;
            inst.teleport(player, [w.x, w.y, w.z], Some((w.yaw, w.pitch)));
            let stats = mg::action_item(inst, "minecraft:book", 1, "stats", g.msg("item.stats", &[]));
            let leave = mg::action_item(inst, "minecraft:red_bed", 1, "leave", g.msg("item.leave", &[]));
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[0] = stats;
                inv.items[8] = leave;
            }
            let count = Placeholder::Text(g.alive.len().to_string());
            let max = Placeholder::Text(g.arena.max_players.to_string());
            let joined = g.msg(
                "game.joined",
                &[("name", Placeholder::Text(name)), ("count", count), ("max", max)],
            );
            g.broadcast(inst, &joined);
            let need = g.settings.min_players.saturating_sub(g.alive.len());
            if g.state == TntMatchState::Waiting && need > 0 {
                g.broadcast(
                    inst,
                    &g.msg("game.need-more", &[("n", Placeholder::Text(need.to_string()))]),
                );
            }
        } else {
            let s = &g.arena.start;
            inst.teleport(player, [s.x, s.y, s.z], Some((s.yaw, s.pitch)));
            let over = g.state == TntMatchState::Ending;
            matchflow::arrive_late(inst, &g.messages, player, over, &g.msg("game.spectating", &[]));
        }
        mg::join_sound(inst, player);
        refresh_board(inst, g, player);
    });
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let now = inst.ticks();
    let name = inst.player_name(player).unwrap_or("Player").to_owned();
    let Some((was_alive, state_now, survivor, left_msg, elim_msg)) =
        inst.resource_mut::<TntRunGame>().and_then(|g| {
            if !g.everyone.remove(&player) {
                return None;
            }
            g.boards.forget(player);
            g.air_ticks_seconds.remove(&player);
            let was_alive = g.alive.remove(&player);
            let count = g.alive.len();
            let max_p = g.arena.max_players;
            let state_now = g.state;
            if matches!(state_now, TntMatchState::Playing | TntMatchState::Pregame) && was_alive {
                g.eliminated_order.push(player);
                g.out_at.insert(player, (now, g.seconds));
            }
            let survivor = if g.alive.len() <= 1 {
                g.alive.iter().next().copied()
            } else {
                None
            };
            let left_msg = g.msg(
                "game.left",
                &[
                    ("name", Placeholder::Text(name.clone())),
                    ("count", Placeholder::Text(count.to_string())),
                    ("max", Placeholder::Text(max_p.to_string())),
                ],
            );
            let elim_msg = g.msg(
                "game.eliminated",
                &[
                    ("name", Placeholder::Text(name)),
                    ("left", Placeholder::Text(g.alive.len().to_string())),
                ],
            );
            Some((was_alive, state_now, survivor, left_msg, elim_msg))
        })
    else {
        return;
    };
    if let Some(g) = inst.resource::<TntRunGame>() {
        // Spectators come and go without a word; a runner who leaves is out.
        if was_alive && matches!(state_now, TntMatchState::Playing | TntMatchState::Pregame) {
            g.broadcast(inst, &elim_msg);
        } else if was_alive {
            g.broadcast(inst, &left_msg);
        }
    }
    if was_alive && matches!(state_now, TntMatchState::Playing | TntMatchState::Pregame) {
        let alive_n = inst.resource::<TntRunGame>().map_or(0, |g| g.alive.len());
        if alive_n <= 1 {
            finish_match(inst, survivor);
        }
    }
}

fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let tick = inst.ticks();
    enum Outcome {
        Out,
        Run(u64),
        Back([f64; 3], (f32, f32)),
    }
    let Some(outcome) = inst.resource::<TntRunGame>().and_then(|g| {
        let inside = g.arena.inside(ev.to);
        let start = || {
            let s = &g.arena.start;
            Outcome::Back([s.x, s.y, s.z], (s.yaw, s.pitch))
        };
        match g.state {
            TntMatchState::Playing if g.alive.contains(&player) => Some(if inside {
                Outcome::Run(g.settings.block_fall_delay)
            } else {
                Outcome::Out
            }),
            TntMatchState::Playing | TntMatchState::Pregame | TntMatchState::Ending => (!inside).then(start),
            TntMatchState::Waiting | TntMatchState::Starting => (ev.to[1] < WAITING_VOID_Y).then(|| {
                let w = &g.arena.waiting;
                Outcome::Back([w.x, w.y, w.z], (w.yaw, w.pitch))
            }),
        }
    }) else {
        return;
    };
    match outcome {
        Outcome::Out => eliminate(inst, player, true),
        Outcome::Run(delay) => schedule_plate_under(inst, ev.to, delay, tick),
        Outcome::Back(pos, rot) => inst.teleport(player, pos, Some(rot)),
    }
}

pub fn schedule_plate_under(inst: &mut Instance, pos: [f64; 3], delay_ticks: u64, now_tick: u64) {
    // Sample player hitbox corners (±0.3) and center so standing on block edges decays touched plates.
    let offsets: [(f64, f64); 5] = [(0.0, 0.0), (-0.3, -0.3), (-0.3, 0.3), (0.3, -0.3), (0.3, 0.3)];
    let mut visited = [BlockPos::new(0, 0, 0); 5];
    let mut visited_len = 0usize;
    let fy = pos[1].floor() as i32;
    for (dx, dz) in offsets {
        let foot = BlockPos::new((pos[0] + dx).floor() as i32, fy, (pos[2] + dz).floor() as i32);
        if visited[..visited_len].contains(&foot) {
            continue;
        }
        visited[visited_len] = foot;
        visited_len += 1;

        let support = BlockPos::new(foot.x, foot.y - 1, foot.z);
        let tnt = BlockPos::new(foot.x, foot.y - 2, foot.z);
        let bt = inst.block_table();
        let support_state = inst.block(support);
        let tnt_state = inst.block(tnt);
        let support_air = bt.info(support_state).is_air;
        let tnt_name = bt.blocks[bt.info(tnt_state).block as usize].name.as_str();
        if support_air || tnt_name != "minecraft:tnt" {
            continue;
        }
        if let Some(g) = inst.resource_mut::<TntRunGame>()
            && g.scheduled_plates.insert(foot)
        {
            g.decay_queue.push_back(DecayingPlate {
                due_tick: now_tick + delay_ticks,
                plate: foot,
                support,
                tnt,
            });
        }
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    let Some(action) = mg::tool_action(inst, ev) else {
        return;
    };
    ev.cancelled = true;
    match action.as_str() {
        "double-jump" => double_jump(inst, player),
        "stats" => send_stats(inst, player),
        "leave" => mg::send_to_lobby(inst, player),
        _ => {}
    }
}

fn send_stats(inst: &mut Instance, player: Uuid) {
    let [games, wins, losses] = ["games", "wins", "losses"]
        .map(|s| Placeholder::Text(mg::stat(inst, player, "tntrun", s).to_string()));
    if let Some(msg) = inst.resource::<TntRunGame>().map(|g| {
        let rows = [("games", games), ("wins", wins), ("losses", losses)].map(|(key, n)| {
            (
                g.msg(&format!("stats.{key}"), &[]),
                g.msg("stats.value", &[("n", n)]),
            )
        });
        let mut lines = vec![g.msg("stats", &[])];
        lines.extend(platform_ui::table::pairs(rows.into()));
        mc_text::layout::join_lines(lines)
    }) {
        inst.send_message(player, &msg);
        sound::click(inst, player);
    }
}

fn double_jump(inst: &mut Instance, player: Uuid) {
    let ok = inst
        .resource::<TntRunGame>()
        .is_some_and(|g| g.state == TntMatchState::Playing && g.alive.contains(&player));
    if !ok {
        return;
    }
    let has_feather = inst.inventory(player).is_some_and(|inv| {
        let s = inv.selected_item();
        inst.item_table().info(s.item).name == "minecraft:feather" && s.count > 0
    });
    let Some(feather) = inst.item_table().get("minecraft:feather") else {
        return;
    };
    if !has_feather || inst.has_cooldown(player, feather) {
        return;
    }
    inst.set_cooldown(player, feather, DOUBLE_JUMP_COOLDOWN);
    if let Some(inv) = inst.inventory_mut(player) {
        let slot = inv.selected;
        inv.items[slot].shrink(1);
    }
    if let Some(g) = inst.resource_mut::<TntRunGame>() {
        g.air_ticks_seconds.insert(player, 0);
    }
    let (yaw, pitch) = inst.rotation(player).unwrap_or((0.0, 0.0));
    let look = mc_types::mth::view_vector(yaw, pitch);
    inst.set_velocity(player, [look[0] * 0.55, 0.85, look[2] * 0.55]);
    if let Some(pos) = inst.position(player) {
        inst.play_sound(pos, "minecraft:entity.ender_dragon.flap", 7, 1.0, 1.2);
        inst.spawn_particle(pos, "minecraft:small_gust", [0.3, 0.1, 0.3], 0.0, 4, false);
    }
}

fn on_tick(inst: &mut Instance, ev: &mut hk::Tick) {
    // Drain due floor decays every tick.
    let due: Vec<DecayingPlate> = {
        let Some(g) = inst.resource_mut::<TntRunGame>() else {
            return;
        };
        let mut drained = Vec::new();
        while let Some(front) = g.decay_queue.front() {
            if front.due_tick > ev.tick {
                break;
            }
            if let Some(p) = g.decay_queue.pop_front() {
                drained.push(p);
            }
        }
        drained
    };
    for p in due {
        for pos in [p.plate, p.support, p.tnt] {
            let prev = inst.block(pos);
            if let Some(g) = inst.resource_mut::<TntRunGame>() {
                g.decayed_blocks.entry(pos).or_insert(prev);
            }
            inst.place(pos, BlockState::AIR);
        }
    }

    // Also schedule plates under AFK / stationary alive runners during active play.
    let playing_decay = inst.resource::<TntRunGame>().and_then(|g| {
        (g.state == TntMatchState::Playing).then(|| {
            (
                g.alive.iter().copied().collect::<Vec<_>>(),
                g.settings.block_fall_delay,
            )
        })
    });
    if let Some((runners, fall_delay)) = playing_decay {
        for u in runners {
            let Some(pos) = inst.position(u) else {
                continue;
            };
            let inside = inst.resource::<TntRunGame>().is_some_and(|g| g.arena.inside(pos));
            if inside {
                schedule_plate_under(inst, pos, fall_delay, ev.tick);
            }
        }
    }

    // Run 1-second state machine every 20 ticks.
    let run_second = {
        let Some(g) = inst.resource_mut::<TntRunGame>() else {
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
    if !run_second {
        return;
    }

    let state = inst.resource::<TntRunGame>().map(|g| g.state);
    match state {
        Some(TntMatchState::Waiting) => {
            wait_second(inst);
        }
        Some(TntMatchState::Starting) => {
            enum Action {
                None,
                Cancel(Box<Component>),
                Pregame,
            }
            let act = {
                let g = inst.resource_mut::<TntRunGame>().unwrap();
                if g.alive.len() < g.settings.min_players {
                    g.state = TntMatchState::Waiting;
                    Action::Cancel(Box::new(g.msg("game.countdown-canceled", &[])))
                } else {
                    g.timer -= 1;
                    if g.timer <= 0 {
                        Action::Pregame
                    } else {
                        Action::None
                    }
                }
            };
            match act {
                Action::Cancel(msg) => {
                    if let Some(g) = inst.resource::<TntRunGame>() {
                        g.broadcast(inst, &msg);
                    }
                    hide_bar(inst);
                }
                Action::Pregame => {
                    hide_bar(inst);
                    enter_pregame(inst);
                }
                Action::None => {
                    let _ = inst.resource_scope(|inst, g: &mut TntRunGame| starting_second(inst, g));
                }
            }
        }
        Some(TntMatchState::Pregame) => {
            let (done, solo) = {
                let g = inst.resource_mut::<TntRunGame>().unwrap();
                if g.alive.len() <= 1 {
                    (true, g.alive.iter().next().copied())
                } else {
                    g.timer -= 1;
                    (g.timer <= 0, None)
                }
            };
            if done {
                if solo.is_some() || inst.resource::<TntRunGame>().is_some_and(|g| g.alive.len() <= 1) {
                    finish_match(inst, solo);
                } else {
                    inst.resource_scope(|inst, g: &mut TntRunGame| {
                        start_play(inst, g);
                    });
                }
            } else {
                let _ = inst.resource_scope(|inst, g: &mut TntRunGame| pregame_second(inst, g));
            }
        }
        Some(TntMatchState::Playing) => {
            check_air(inst);
            pickup::second(inst);
        }
        Some(TntMatchState::Ending) => {
            let done = {
                let g = inst.resource_mut::<TntRunGame>().unwrap();
                g.timer -= 1;
                g.timer <= 0
            };
            let (messages, left, winner) = {
                let g = inst.resource::<TntRunGame>().unwrap();
                (g.messages.clone(), g.timer, g.winner)
            };
            matchflow::ending_second(inst, &messages, left);
            if let Some(w) = winner.filter(|_| left > 3) {
                mg::victory_firework(inst, w);
            }
            if done {
                reset_match(inst);
            }
        }
        None => {}
    }
    if let Some((messages, waiting, limit)) = inst.resource::<TntRunGame>().and_then(|g| {
        let limit = match g.state {
            TntMatchState::Waiting => IDLE_WAITING,
            TntMatchState::Starting | TntMatchState::Pregame => IDLE_STARTING,
            _ => return None,
        };
        let waiting: Vec<Uuid> = g.alive.iter().copied().collect();
        Some((g.messages.clone(), waiting, limit))
    }) {
        matchflow::idle_second(inst, &messages, &waiting, limit);
    }
    let _ = inst.resource_scope(|inst, g: &mut TntRunGame| {
        for u in inst.players() {
            refresh_board(inst, g, u);
        }
    });
}

/// Waiting: a new arena once everyone from the last run is gone, then the countdown at the minimum.
fn wait_second(inst: &mut Instance) {
    let (room, unseated) = {
        let players = inst.players();
        let _ = inst.resource_scope(|inst, g: &mut TntRunGame| {
            if let Some(id) = g.rotation.next_arena(inst)
                && let Some(next) = g.arenas.get(&id).cloned()
            {
                match inst.use_map(&next.world) {
                    Ok(()) => g.arena = next,
                    Err(e) => tracing::error!("tntrun arena {id}: {e}"),
                }
            }
        });
        let Some(g) = inst.resource_mut::<TntRunGame>() else {
            return;
        };
        let unseated: Vec<Uuid> = players.into_iter().filter(|u| !g.alive.contains(u)).collect();
        (g.arena.max_players.saturating_sub(g.alive.len()), unseated)
    };
    let ready = inst
        .resource_scope(|inst, g: &mut TntRunGame| g.rotation.strays(inst, &unseated, room))
        .unwrap_or_default();
    for u in ready {
        admit(inst, u);
    }
    if let Some(g) = inst.resource_mut::<TntRunGame>()
        && g.alive.len() >= g.settings.min_players
    {
        g.state = TntMatchState::Starting;
        g.timer = g.settings.lobby_countdown;
    }
}

fn starting_second(inst: &mut Instance, g: &mut TntRunGame) {
    let seconds = || Placeholder::Text(g.timer.to_string());
    let name = g.msg("bar.starting", &[("seconds", seconds())]);
    let progress = (g.timer as f32 / g.settings.lobby_countdown.max(1) as f32).clamp(0.0, 1.0);
    for &u in &g.everyone {
        if let Some(mut hud) = inst.hud(u) {
            hud.boss_bar(BAR_ID, &name, progress, 1, 0);
        }
    }
    if g.timer <= 5 {
        g.broadcast(inst, &g.msg("game.starting", &[("seconds", seconds())]));
        for &u in &g.everyone {
            mg::countdown(inst, &g.messages, u, g.timer, &Component::text(""));
        }
    }
}

fn hide_bar(inst: &mut Instance) {
    for u in inst.players() {
        if let Some(mut hud) = inst.hud(u) {
            hud.remove_boss_bar(BAR_ID);
        }
    }
}

fn pregame_second(inst: &mut Instance, g: &mut TntRunGame) {
    if g.timer > 5 {
        return;
    }
    let seconds = || Placeholder::Text(g.timer.to_string());
    g.broadcast(inst, &g.msg("game.plates-in", &[("seconds", seconds())]));
    let title = g.msg("title.plates", &[("seconds", seconds())]);
    let countdown = &g.settings.countdown_sound;
    for &u in &g.everyone {
        mg::title(inst, u, &title, &Component::text(""), (0, 22, 0));
        inst.sound_to(u, &format!("minecraft:{}", countdown.sound), 1.0, countdown.pitch);
    }
}

/// `TntBoard`.
fn refresh_board(inst: &mut Instance, g: &mut TntRunGame, player: Uuid) {
    let num = |n: usize| Placeholder::Text(n.to_string());
    let seconds = || Placeholder::Text(g.timer.to_string());
    let mut lines = vec![g.msg("board.map", &[("map", Placeholder::Text(g.arena.name.clone()))])];
    match g.state {
        TntMatchState::Waiting | TntMatchState::Starting => {
            lines.push(g.msg(
                "board.players",
                &[("count", num(g.alive.len())), ("max", num(g.arena.max_players))],
            ));
            lines.push(if g.state == TntMatchState::Waiting {
                g.msg("board.waiting", &[])
            } else {
                g.msg("board.starting", &[("seconds", seconds())])
            });
        }
        TntMatchState::Pregame => lines.push(g.msg("board.plates", &[("seconds", seconds())])),
        TntMatchState::Playing | TntMatchState::Ending => {
            lines.push(g.msg("board.alive", &[("n", num(g.alive.len()))]));
            lines.push(g.msg("board.time", &[("time", Placeholder::Text(mg::clock(g.seconds)))]));
            if !g.alive.contains(&player) {
                lines.push(g.msg("board.spectating", &[]));
            }
        }
    }
    let title = g.msg("board.title", &[]);
    g.boards.show(inst, &g.messages, player, &title, lines);
}

fn enter_pregame(inst: &mut Instance) {
    let Some((start_pos, start_rot, msg, alive)) = inst.resource_mut::<TntRunGame>().map(|g| {
        g.state = TntMatchState::Pregame;
        g.timer = g.settings.plate_countdown;
        (
            [g.arena.start.x, g.arena.start.y, g.arena.start.z],
            (g.arena.start.yaw, g.arena.start.pitch),
            g.msg(
                "game.spread-out",
                &[("seconds", Placeholder::Text(g.timer.to_string()))],
            ),
            g.alive.clone(),
        )
    }) else {
        return;
    };
    for u in inst.players() {
        if alive.contains(&u) {
            if let Some(inv) = inst.inventory_mut(u) {
                inv.items.fill(ItemStack::EMPTY);
            }
            inst.set_game_mode_of(u, 2);
        }
        inst.teleport(u, start_pos, Some(start_rot));
    }
    if let Some(g) = inst.resource::<TntRunGame>() {
        g.broadcast(inst, &msg);
    }
}

fn start_play(inst: &mut Instance, g: &mut TntRunGame) {
    g.state = TntMatchState::Playing;
    g.seconds = 0;
    g.match_id = Uuid::new_v4();
    g.started_at_ms = now_ms();
    g.eliminated_order.clear();
    g.runners = g.alive.iter().copied().collect();
    g.out_at.clear();
    let feather = double_jump_item(inst, g, 3);
    let players: Vec<Uuid> = g.alive.iter().copied().collect();
    for u in players {
        if let Some(inv) = inst.inventory_mut(u) {
            inv.items[0] = feather.clone();
        }
        if let Some(mut hud) = inst.hud(u) {
            hud.title(&g.msg("title.go", &[]), &g.msg("title.go-sub", &[]), (5, 30, 10));
        }
        if let Some(pos) = inst.position(u) {
            let sound = format!("minecraft:{}", g.settings.start_sound.sound);
            inst.play_sound(pos, &sound, 7, 1.0, g.settings.start_sound.pitch);
        }
    }
}

fn double_jump_item(inst: &Instance, g: &TntRunGame, count: i32) -> ItemStack {
    let name = g.msg("item.double-jump", &[]);
    mg::action_item(inst, "minecraft:feather", count, "double-jump", name)
}

fn check_air(inst: &mut Instance) {
    let Some((limit, runners)) = inst.resource_mut::<TntRunGame>().map(|g| {
        g.seconds += 1;
        (
            g.settings.air_eliminate_time,
            g.alive.iter().copied().collect::<Vec<_>>(),
        )
    }) else {
        return;
    };
    if limit < 0 {
        return;
    }
    let mut notices: Vec<(Uuid, Component)> = Vec::new();
    let mut out_players: Vec<Uuid> = Vec::new();
    for u in runners {
        inst.set_food(u, 20, 20.0);
        let Some(pos) = inst.position(u) else { continue };
        let b1 = BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32 - 1,
            pos[2].floor() as i32,
        );
        let b2 = BlockPos::new(b1.x, b1.y - 1, b1.z);
        let bt = inst.block_table();
        let over_air = bt.info(inst.block(b1)).is_air && bt.info(inst.block(b2)).is_air;

        let act = {
            let g = inst.resource_mut::<TntRunGame>().unwrap();
            let mut n = g.air_ticks_seconds.get(&u).copied().unwrap_or(-1);
            if over_air {
                n = if n < 0 { 0 } else { n + 1 };
            } else if n >= 0 {
                n = (n - 2).max(0);
            }
            g.air_ticks_seconds.insert(u, n);
            if over_air && n >= limit {
                Some((true, g.msg("game.air-out", &[])))
            } else if over_air && n == limit / 2 {
                Some((false, g.msg("game.air-warn", &[])))
            } else {
                None
            }
        };
        if let Some((out, msg)) = act {
            notices.push((u, msg));
            if out {
                out_players.push(u);
            }
        }
    }
    for (u, msg) in notices {
        inst.send_message(u, &msg);
    }
    if !out_players.is_empty() {
        eliminate_players(inst, &out_players, true);
    }
}

fn eliminate(inst: &mut Instance, player: Uuid, spectate: bool) {
    eliminate_players(inst, &[player], spectate);
}

fn eliminate_players(inst: &mut Instance, players: &[Uuid], spectate: bool) {
    let now = inst.ticks();
    let mut eliminated: Vec<(Uuid, Component)> = Vec::new();
    let mut place = 0;
    let mut start: Option<([f64; 3], (f32, f32))> = None;
    for &player in players {
        let name = inst.player_name(player).unwrap_or("Player").to_owned();
        let msg = inst.resource_mut::<TntRunGame>().and_then(|g| {
            if g.state != TntMatchState::Playing || !g.alive.remove(&player) {
                return None;
            }
            g.eliminated_order.push(player);
            g.out_at.insert(player, (now, g.seconds));
            place = g.alive.len() + 1;
            start = Some((
                [g.arena.start.x, g.arena.start.y, g.arena.start.z],
                (g.arena.start.yaw, g.arena.start.pitch),
            ));
            Some(g.msg(
                "game.eliminated",
                &[
                    ("name", Placeholder::Text(name)),
                    ("left", Placeholder::Text(g.alive.len().to_string())),
                ],
            ))
        });
        if let Some(msg) = msg {
            eliminated.push((player, msg));
        }
    }
    if eliminated.is_empty() {
        return;
    }
    if let Some(g) = inst.resource::<TntRunGame>() {
        for (_, msg) in &eliminated {
            g.broadcast(inst, msg);
        }
    }
    for &(player, _) in &eliminated {
        cosmetics::on_death(inst, player);
        clear_tools(inst, player);
    }
    if spectate
        && let Some((pos, rot)) = start
        && let Some((messages, title, sub)) = inst.resource::<TntRunGame>().map(|g| {
            let sub = g.msg("title.out-sub", &[("place", Placeholder::text(place))]);
            (g.messages.clone(), g.msg("title.out", &[]), sub)
        })
    {
        for &(player, _) in &eliminated {
            inst.teleport(player, pos, Some(rot));
            matchflow::make_ghost(inst, &messages, player);
            mg::title(inst, player, &title, &sub, (5, 50, 15));
            inst.sound_to(player, "minecraft:block.note_block.bass", 0.9, 0.6);
        }
    }
    let survivor = inst.resource::<TntRunGame>().and_then(|g| {
        (g.alive.len() <= 1)
            .then(|| g.alive.iter().next().copied())
            .flatten()
    });
    if inst
        .resource::<TntRunGame>()
        .is_some_and(|g| g.state == TntMatchState::Playing && g.alive.len() <= 1)
    {
        finish_match(inst, survivor);
    }
}

fn finish_match(inst: &mut Instance, winner: Option<Uuid>) {
    let _ = inst.resource_scope(|inst, g: &mut TntRunGame| {
        if g.state == TntMatchState::Ending {
            return;
        }
        g.state = TntMatchState::Ending;
        // A run that never began has no winner, only somebody who is left.
        g.winner = winner.filter(|w| g.runners.contains(w));
        g.timer = g.settings.end_duration.max(1);
        matchflow::finish(inst, &g.messages);
        result(inst, g).send(inst, &g.messages);
        let last = tied_last(g);
        for &u in &g.everyone {
            if g.runners.contains(&u) {
                let finish = if g.winner == Some(u) {
                    Finish::Victory
                } else if last.contains(&u) {
                    Finish::Draw
                } else {
                    Finish::Defeat
                };
                mg::finish_effect(inst, &g.messages, u, finish, &g.arena.name);
            }
        }
        cosmetics::on_win(inst, g.winner.as_slice());
        record_match(inst, g);
    });
}

/// Without a winner: those who went out together at the very end share the first place.
fn tied_last(g: &TntRunGame) -> Vec<Uuid> {
    let out = |u: &Uuid| g.out_at.get(u).map(|(tick, _)| *tick);
    let end = g.runners.iter().filter_map(out).max();
    g.runners
        .iter()
        .copied()
        .filter(|u| g.winner.is_none() && end.is_some() && out(u) == end)
        .collect()
}

/// Feathers are of no use to a player who is out or once the run is over.
fn clear_tools(inst: &mut Instance, player: Uuid) {
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
}

/// The winner and how long everyone lasted, in chat.
fn result(inst: &Instance, g: &TntRunGame) -> MatchResult {
    let result = match g.winner {
        Some(w) => {
            let name = Placeholder::Text(mg::name_of(inst, w));
            g.msg("game.winner", &[("name", name)])
        }
        None => g.msg("game.nobody", &[]),
    };
    let standings = g
        .runners
        .iter()
        .map(|&u| {
            let (tick, seconds) = g.out_at.get(&u).copied().unwrap_or((u64::MAX, g.seconds));
            Standing {
                ids: vec![u],
                name: mg::name_of(inst, u),
                key: vec![i64::from(g.winner == Some(u)), tick.min(i64::MAX as u64) as i64],
                values: vec![mg::clock(seconds)],
            }
        })
        .collect();
    let head = vec![g.msg("board.title", &[]), result];
    MatchResult { head, standings }
}

/// One record: the winner first, then in reverse order of elimination. Runs that never started
/// (`runners` empty) count for nothing.
fn record_match(inst: &Instance, g: &TntRunGame) {
    let mut order: Vec<Uuid> = g.winner.into_iter().collect();
    for &u in g.eliminated_order.iter().rev().chain(&g.runners) {
        if g.runners.contains(&u) && !order.contains(&u) {
            order.push(u);
        }
    }
    if g.runners.is_empty() {
        return;
    }
    let last = tied_last(g);
    let sides = order
        .iter()
        .enumerate()
        .map(|(i, &uuid)| {
            let won = g.winner == Some(uuid);
            SideResult {
                team: "solo".into(),
                placement: if last.contains(&uuid) { 1 } else { i as i32 + 1 },
                members: vec![MemberResult {
                    uuid,
                    won,
                    coins: 0,
                    counters: vec![
                        ("games", CounterOp::Add, 1),
                        ("wins", CounterOp::Add, i64::from(won)),
                        ("losses", CounterOp::Add, i64::from(!won && !last.contains(&uuid))),
                    ],
                }],
            }
        })
        .collect();
    mg::record_outcome(
        inst,
        &Outcome {
            match_id: g.match_id,
            game: "tntrun",
            mode: "tntrun".into(),
            map: g.arena.id.clone(),
            started_at_ms: g.started_at_ms,
            data: serde_json::json!({ "arena": g.arena.id, "seconds": g.seconds }),
            sides,
        },
    );
}

fn reset_match(inst: &mut Instance) {
    matchflow::go_home(inst);
    inst.clear_all_entities();
    pickup::clear(inst);
    let blocks = inst.resource_mut::<TntRunGame>().map(|g| {
        g.state = TntMatchState::Waiting;
        g.timer = 0;
        g.seconds = 0;
        g.everyone.clear();
        g.alive.clear();
        g.eliminated_order.clear();
        g.winner = None;
        g.air_ticks_seconds.clear();
        g.scheduled_plates.clear();
        g.decay_queue.clear();
        g.tick_accum = 0;
        g.runners.clear();
        g.out_at.clear();
        g.rotation.match_over();
        std::mem::take(&mut g.decayed_blocks)
    });
    if let Some(blocks) = blocks {
        for (pos, prev) in blocks {
            inst.place(pos, prev);
        }
    }
}

fn cmd_status(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let text = inst.resource::<TntRunGame>().map_or_else(
        || Component::text("TNTRun"),
        |g| {
            Component::text(format!(
                "[TNT 런] {} ({}, 생존 {}/{})",
                g.arena.name,
                match g.state {
                    TntMatchState::Waiting => "대기 중",
                    TntMatchState::Starting | TntMatchState::Pregame => "곧 시작",
                    TntMatchState::Playing => "진행 중",
                    TntMatchState::Ending => "종료",
                },
                g.alive.len(),
                g.everyone.len()
            ))
        },
    );
    inst.send_message(player, &text);
}

fn cmd_leave(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    mg::send_to_lobby(inst, player);
}

#[cfg(test)]
mod tests {
    use super::*;
    use meteus_net::SessionTx;
    use meteus_runtime::Runnable;
    use meteus_sim::globals::Globals;
    use meteus_sim::hooks::{EntityDamage, Interact, InteractAction, PlayerMove};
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

    /// The sidebar in each phase, inside the frame every sidebar has.
    #[test]
    fn golden_sidebars() {
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let game = load_first_arena(&content).unwrap();
        let tpl = sim_ctx().maps.template("lobby2").unwrap();
        let s = Setup {
            profile: SimProfile::arcade(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(sim_ctx(), "tntrun", tpl, ([0.5, 70.0, 0.5], 0.0), &s);
        inst.insert_resource(game);
        let p = Uuid::from_u128(1);
        attach(&mut inst, p, "Hero");
        let mut board = |change: fn(&mut TntRunGame, Uuid)| {
            inst.resource_scope(|inst, g: &mut TntRunGame| {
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
                "TNT 런",
                "<white> ",
                "<white>맵 : <yellow>TNT 런 1",
                "<white>인원 : <green>1<gray>/16명",
                "<gray>인원을 기다리는 중...",
                "<white> ",
                "<gray>오늘 <dark_gray>TNT 런",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
        assert_eq!(
            board(|g, _| {
                g.state = TntMatchState::Playing;
                g.seconds = 65;
            }),
            [
                "TNT 런",
                "<white> ",
                "<white>맵 : <yellow>TNT 런 1",
                "<white>남은 플레이어 : <green>1명",
                "<white>경과 시간 : <green>1:05",
                "<white> ",
                "<gray>오늘 <dark_gray>TNT 런",
                "<gray>meteus.ggm.kr",
                "<white> ",
            ]
        );
    }

    #[test]
    fn loads_all_3_tntrun_arenas() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/tntrun");
        let c = TntContent::load_dir(&dir).expect("load tntrun");
        assert_eq!(c.arenas.len(), 3);
        assert_eq!(c.settings.block_fall_delay, 10);
        assert_eq!(c.settings.air_eliminate_time, 10);
        assert_eq!(c.settings.plate_countdown, 10);
    }

    #[test]
    fn tntrun_floor_decay_double_jump_and_air_elimination() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let game = load_first_arena(&root.join("content")).unwrap();
        let arena = game.arena.clone();
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-tnt".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-2..=2)
                    .flat_map(|x| {
                        (-2..=2).map(move |z| {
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
            profile: SimProfile::arcade(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(
            sim_ctx(),
            "tntrun-1",
            tpl,
            ([arena.waiting.x, arena.waiting.y, arena.waiting.z], 0.0),
            &s,
        );
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        let p3 = Uuid::from_u128(3);
        attach(&mut inst, p1, "Runner1");
        attach(&mut inst, p2, "Runner2");
        attach(&mut inst, p3, "Runner3");

        // Block damage is cancelled.
        let mut dmg = EntityDamage {
            victim: p1,
            attacker: None,
            damage_type: "minecraft:generic".into(),
            damage: 5.0,
            final_damage: 5.0,
            cancelled: false,
        };
        inst.fire(&mut dmg);
        assert!(dmg.cancelled);

        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));

        // 3 feathers in slot 0.
        assert_eq!(inst.inventory(p1).unwrap().items[0].count, 3);

        // Place (pressure plate + sand + tnt) inside arena bounds.
        let cx = (arena.min_x() + arena.max_x()) / 2;
        let cy = (arena.min_y() + arena.max_y()) / 2;
        let cz = (arena.min_z() + arena.max_z()) / 2;
        let plate = inst
            .block_table()
            .state("minecraft:heavy_weighted_pressure_plate", &[])
            .unwrap();
        let sand = inst.block_table().state("minecraft:sand", &[]).unwrap();
        let tnt = inst.block_table().state("minecraft:tnt", &[]).unwrap();
        inst.place(BlockPos::new(cx, cy, cz), plate);
        inst.place(BlockPos::new(cx, cy - 1, cz), sand);
        inst.place(BlockPos::new(cx, cy - 2, cz), tnt);

        let mut mv = PlayerMove {
            player: p1,
            from: [cx as f64 + 0.5, cy as f64 + 1.0, cz as f64 + 0.5],
            to: [cx as f64 + 0.5, cy as f64, cz as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut mv);
        // Before 10 ticks, sand is still intact.
        for _ in 0..9 {
            inst.tick();
        }
        assert!(
            !inst
                .block_table()
                .info(inst.block(BlockPos::new(cx, cy - 1, cz)))
                .is_air
        );
        // On 10th tick, all three blocks vanish.
        inst.tick();
        inst.tick();
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(cx, cy, cz)))
                .is_air
        );
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(cx, cy - 1, cz)))
                .is_air
        );
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(cx, cy - 2, cz)))
                .is_air
        );

        // Feather double jump consumes 1 feather and boosts upward velocity to 0.85.
        let mut interact = Interact {
            player: p1,
            action: InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut interact);
        assert_eq!(inst.inventory(p1).unwrap().items[0].count, 2);
        assert!((inst.velocity(p1).unwrap()[1] - 0.85).abs() < 1e-6);

        // Moving p2 outside arena box eliminates p2 into Spectator while p1 & p3 keep playing.
        let mut out_move = PlayerMove {
            player: p2,
            from: [cx as f64 + 0.5, cy as f64, cz as f64 + 0.5],
            to: [cx as f64 + 0.5, arena.min_y() as f64 - 5.0, cz as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut out_move);
        assert!(matchflow::is_ghost(&inst, p2));
        assert_eq!(
            inst.resource::<TntRunGame>().unwrap().state,
            TntMatchState::Playing
        );

        // Eliminating p3 declares p1 winner and switches everyone to Adventure+flight ending state.
        let mut out_move_3 = PlayerMove {
            player: p3,
            from: [cx as f64 + 0.5, cy as f64, cz as f64 + 0.5],
            to: [cx as f64 + 0.5, arena.min_y() as f64 - 5.0, cz as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut out_move_3);
        assert_eq!(inst.game_mode(p2), Some(2));
        let g = inst.resource::<TntRunGame>().unwrap();
        assert_eq!(g.state, TntMatchState::Ending);
        assert_eq!(g.winner, Some(p1));
    }

    #[test]
    fn tntrun_corner_afk_decay_max_players_and_ending_reset() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut game = load_first_arena(&root.join("content")).unwrap();
        game.arena.max_players = 2;
        game.settings.end_duration = 1;
        let arena = game.arena.clone();
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-tnt-2".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-2..=2)
                    .flat_map(|x| {
                        (-2..=2).map(move |z| {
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
        let mut inst = Instance::new(
            sim_ctx(),
            "tntrun-2",
            tpl,
            ([arena.waiting.x, arena.waiting.y, arena.waiting.z], 0.0),
            &s,
        );
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(11);
        let p2 = Uuid::from_u128(12);
        let p3 = Uuid::from_u128(13);
        attach(&mut inst, p1, "A");
        attach(&mut inst, p2, "B");
        attach(&mut inst, p3, "ExtraSpec");
        // p3 exceeded max_players (2), so p3 is spectating.
        assert!(matchflow::is_ghost(&inst, p3));
        assert!(!inst.resource::<TntRunGame>().unwrap().alive.contains(&p3));

        let cx = (arena.min_x() + arena.max_x()) / 2;
        let cy = (arena.min_y() + arena.max_y()) / 2;
        let cz = (arena.min_z() + arena.max_z()) / 2;
        let plate = inst
            .block_table()
            .state("minecraft:heavy_weighted_pressure_plate", &[])
            .unwrap();
        let sand = inst.block_table().state("minecraft:sand", &[]).unwrap();
        let tnt = inst.block_table().state("minecraft:tnt", &[]).unwrap();
        // Place column one block to the west (cx - 1) and stand p1 AFK on edge cx + 0.1.
        for x in [cx - 1, cx] {
            inst.place(BlockPos::new(x, cy, cz), plate);
            inst.place(BlockPos::new(x, cy - 1, cz), sand);
            inst.place(BlockPos::new(x, cy - 2, cz), tnt);
        }
        inst.teleport(p1, [cx as f64 + 0.1, cy as f64, cz as f64 + 0.5], None);
        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));

        // Even with zero PlayerMove events, ticking 12 ticks decays both center and edge blocks.
        for _ in 0..12 {
            inst.tick();
        }
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(cx - 1, cy - 1, cz)))
                .is_air
        );
        assert!(
            inst.block_table()
                .info(inst.block(BlockPos::new(cx, cy - 1, cz)))
                .is_air
        );

        // Eliminate p2, then advance 20 ticks for 1-second Ending countdown -> reset restores blocks.
        let mut out_move = PlayerMove {
            player: p2,
            from: [cx as f64 + 0.5, cy as f64, cz as f64 + 0.5],
            to: [cx as f64 + 0.5, arena.min_y() as f64 - 5.0, cz as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut out_move);
        assert_eq!(
            inst.resource::<TntRunGame>().unwrap().state,
            TntMatchState::Ending
        );
        for _ in 0..20 {
            inst.tick();
        }
        let g = inst.resource::<TntRunGame>().unwrap();
        assert_eq!(g.state, TntMatchState::Waiting);
        assert!(g.everyone.is_empty());
        assert_eq!(inst.block(BlockPos::new(cx - 1, cy - 1, cz)), sand);
        assert_eq!(inst.block(BlockPos::new(cx, cy - 2, cz)), tnt);
    }

    #[test]
    fn tntrun_simultaneous_air_timeout_eliminates_everyone_deterministically() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let game = load_first_arena(&root.join("content")).unwrap();
        let arena = game.arena.clone();
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-tnt-simul".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-2..=2)
                    .flat_map(|x| {
                        (-2..=2).map(move |z| {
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
        let mut inst = Instance::new(
            sim_ctx(),
            "tntrun-simul",
            tpl,
            ([arena.waiting.x, arena.waiting.y, arena.waiting.z], 0.0),
            &setup(),
        );
        inst.insert_resource(game);

        let p1 = Uuid::from_u128(21);
        let p2 = Uuid::from_u128(22);
        attach(&mut inst, p1, "AirOne");
        attach(&mut inst, p2, "AirTwo");
        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));

        let cx = (arena.min_x() + arena.max_x()) / 2;
        let cy = (arena.min_y() + arena.max_y()) / 2;
        let cz = (arena.min_z() + arena.max_z()) / 2;
        let high = [cx as f64 + 0.5, cy as f64, cz as f64 + 0.5];
        inst.teleport(p1, high, None);
        inst.teleport(p2, high, None);

        // Both runners stay over air; the same check_air pass eliminates both at once.
        for _ in 0..400 {
            if inst.resource::<TntRunGame>().unwrap().state != TntMatchState::Playing {
                break;
            }
            inst.tick();
        }
        let g = inst.resource::<TntRunGame>().unwrap();
        assert_eq!(g.state, TntMatchState::Ending);
        assert!(g.alive.is_empty());
        assert_eq!(g.winner, None);
        assert_eq!(g.eliminated_order.len(), 2);
        assert_eq!(tied_last(g).len(), 2, "nobody lost to the other");
    }

    #[test]
    fn a_run_nobody_began_has_no_winner() {
        let (mut inst, hub) = hub_instance();
        let (a, b) = (Uuid::from_u128(61), Uuid::from_u128(62));
        attach(&mut inst, a, "Stays");
        attach(&mut inst, b, "Leaves");
        run_until(&mut inst, TntMatchState::Pregame, 40 * 20);
        leave(&mut inst, b);
        let g = inst.resource::<TntRunGame>().unwrap();
        assert_eq!((g.state, g.winner), (TntMatchState::Ending, None));
        assert_eq!(hub.lock().stat_counter(a, "tntrun", "wins"), 0);
    }

    /// An instance on the real first arena with the platform hub, as the server boots it.
    fn hub_instance() -> (Instance, Arc<meteus_hub::runtime::SharedHub>) {
        let messages =
            Messages::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang"))
                .unwrap();
        let hub = meteus_hub::runtime::build(Arc::new(messages), ["tntrun"].into_iter());
        let mut services = meteus_sim::Services::default();
        services.insert(hub.clone());
        let lobby = sim_ctx().maps.template("lobby2").unwrap();
        let inst = Instance::new_with_services(
            sim_ctx(),
            "tntrun",
            lobby,
            ([0.0, 64.0, 0.0], 0.0),
            &setup(),
            Arc::new(services),
        );
        (inst, hub)
    }

    fn leave(inst: &mut Instance, player: Uuid) {
        inst.push_input(meteus_sim::InMsg::Disconnected { player });
        inst.drain();
    }

    fn state(inst: &Instance) -> TntMatchState {
        inst.resource::<TntRunGame>().unwrap().state
    }

    fn run_until(inst: &mut Instance, wanted: TntMatchState, max_ticks: usize) {
        for _ in 0..max_ticks {
            if state(inst) == wanted {
                return;
            }
            inst.tick();
        }
        panic!("{wanted:?} not reached, still {:?}", state(inst));
    }

    fn walk_out(inst: &mut Instance, player: Uuid) {
        let from = inst.position(player).unwrap();
        let mut ev = PlayerMove {
            player,
            from,
            to: [from[0], -40.0, from[2]],
            cancelled: false,
        };
        inst.fire(&mut ev);
    }

    #[test]
    fn two_full_matches_in_one_instance_with_countdown_cancel_and_records() {
        let (mut inst, hub) = hub_instance();
        let ids: Vec<Uuid> = (31..34).map(Uuid::from_u128).collect();
        let mut maps = Vec::new();
        for round in 1..=2i64 {
            let arena = inst.resource::<TntRunGame>().unwrap().arena.clone();
            // The start point stands on this arena's own floor, not on the lobby map.
            let s = &arena.start;
            let near = (-3..=0).any(|dy| {
                (-1..=1).any(|dx| {
                    (-1..=1).any(|dz| {
                        let p = BlockPos::new(
                            s.x.floor() as i32 + dx,
                            s.y.floor() as i32 + dy,
                            s.z.floor() as i32 + dz,
                        );
                        !inst.block_table().info(inst.block(p)).is_air
                    })
                })
            });
            assert!(near, "{} has no floor under its start", arena.id);
            maps.push(arena.id);

            attach(&mut inst, ids[0], "One");
            for _ in 0..40 {
                inst.tick();
            }
            assert_eq!(state(&inst), TntMatchState::Waiting, "one player starts nothing");
            attach(&mut inst, ids[1], "Two");
            run_until(&mut inst, TntMatchState::Starting, 40);
            // Below the minimum the countdown is off, and starts from the top again.
            leave(&mut inst, ids[1]);
            run_until(&mut inst, TntMatchState::Waiting, 40);
            attach(&mut inst, ids[1], "Two");
            attach(&mut inst, ids[2], "Three");
            run_until(&mut inst, TntMatchState::Starting, 40);
            assert_eq!(inst.resource::<TntRunGame>().unwrap().timer, 30);
            run_until(&mut inst, TntMatchState::Pregame, 30 * 20 + 40);
            run_until(&mut inst, TntMatchState::Playing, 10 * 20 + 40);
            for &u in &ids {
                assert_eq!(inst.inventory(u).unwrap().items[0].count, 3);
            }

            walk_out(&mut inst, ids[2]);
            assert_eq!(state(&inst), TntMatchState::Playing);
            // A runner who disconnects is out; the last one wins.
            leave(&mut inst, ids[1]);
            let g = inst.resource::<TntRunGame>().unwrap();
            assert_eq!((g.state, g.winner), (TntMatchState::Ending, Some(ids[0])));
            {
                let h = hub.lock();
                assert_eq!(h.stat_counter(ids[0], "tntrun", "wins"), round);
                assert_eq!(h.stat_counter(ids[1], "tntrun", "losses"), round);
                assert_eq!(h.stat_counter(ids[2], "tntrun", "games"), round);
                assert!(h.rating(ids[0], "tntrun") > 1000);
                // Third out of three loses more than the one who lasted longer.
                assert!(h.rating(ids[2], "tntrun") < h.rating(ids[1], "tntrun"));
            }
            run_until(&mut inst, TntMatchState::Waiting, 10 * 20 + 40);
            for u in [ids[0], ids[2]] {
                leave(&mut inst, u);
            }
            for _ in 0..20 {
                inst.tick();
            }
        }
        assert_ne!(maps[0], maps[1], "the next match moves to the next arena");
    }

    #[test]
    fn a_held_feather_and_the_off_hand_never_burn_extra_jumps() {
        let (mut inst, _hub) = hub_instance();
        let (a, b) = (Uuid::from_u128(41), Uuid::from_u128(42));
        attach(&mut inst, a, "Jumper");
        attach(&mut inst, b, "Other");
        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));
        let click = |inst: &mut Instance, hand| {
            inst.fire(&mut Interact {
                player: a,
                action: InteractAction::RightClickAir,
                pos: None,
                face: 0,
                hand,
                cancelled: false,
            });
        };
        let left = |inst: &Instance| inst.inventory(a).unwrap().items[0].count;
        // One press reaches the server for both hands, and again while the button is held.
        click(&mut inst, 0);
        click(&mut inst, 1);
        click(&mut inst, 0);
        assert_eq!(left(&inst), 2);
        for _ in 0..DOUBLE_JUMP_COOLDOWN {
            inst.tick();
        }
        click(&mut inst, 0);
        assert_eq!(left(&inst), 1);
    }

    #[test]
    fn a_golden_dandelion_is_one_more_jump_and_never_outlives_the_run() {
        let (mut inst, _hub) = hub_instance();
        let (a, b) = (Uuid::from_u128(43), Uuid::from_u128(44));
        attach(&mut inst, a, "Runner");
        attach(&mut inst, b, "Other");
        for v in mc_proto::ProtocolVersion::ALL {
            let ids = &sim_ctx().globals.ids[&v];
            for p in ["minecraft:firefly", "minecraft:small_gust"] {
                assert!(ids.particles.contains_key(p), "{p} {v:?}");
            }
        }
        // Its own patch of floor, high above the map's so that nobody runs into anything.
        let arena = inst.resource::<TntRunGame>().unwrap().arena.clone();
        let y = arena.max_y() - 1;
        let (cx, cz) = (
            (arena.min_x() + arena.max_x()) / 2,
            (arena.min_z() + arena.max_z()) / 2,
        );
        let state = |inst: &Instance, n: &str| inst.block_table().state(n, &[]).unwrap();
        for x in cx - 12..=cx + 12 {
            for z in cz - 12..=cz + 12 {
                for (dy, n) in [
                    (0, "minecraft:heavy_weighted_pressure_plate"),
                    (-1, "minecraft:sand"),
                    (-2, "minecraft:tnt"),
                ] {
                    let s = state(&inst, n);
                    inst.place(BlockPos::new(x, y + dy, z), s);
                }
            }
        }
        inst.resource_scope(|inst, g: &mut TntRunGame| {
            g.settings.pickup.as_mut().unwrap().first_after_seconds = 1;
            g.settings.block_fall_delay = 100_000;
            g.settings.air_eliminate_time = -1;
            g.force_start_for_test(inst);
        });
        let home = [f64::from(cx) + 0.5, f64::from(y), f64::from(cz) + 0.5];
        for u in [a, b] {
            inst.teleport(u, home, None);
        }
        let flower = "minecraft:golden_dandelion";
        for _ in 0..60 {
            inst.tick();
        }
        assert_eq!(inst.count_nearby_items(home, 16.0, flower), 1);
        let id = inst.item_table().get(flower).unwrap();
        // It lies on the floor near the runners: step onto it.
        let spot = (cx - 12..=cx + 12)
            .flat_map(|x| (cz - 12..=cz + 12).map(move |z| [f64::from(x) + 0.5, home[1], f64::from(z) + 0.5]))
            .find(|p| inst.count_nearby_items(*p, 1.0, flower) == 1)
            .unwrap();
        inst.teleport(a, spot, None);
        for _ in 0..12 {
            inst.tick();
        }
        let left = |inst: &Instance, u| inst.inventory(u).unwrap().items[0].count;
        assert_eq!((left(&inst, a), left(&inst, b)), (4, 3));
        let inv = inst.inventory(a).unwrap();
        assert!(
            inv.items.iter().all(|s| s.item != id),
            "the flower itself is not kept"
        );
        assert_eq!(inst.count_nearby_items(home, 30.0, flower), 0);

        // The next one withers when nobody takes it, and a full hand leaves it lying.
        inst.resource_mut::<TntRunGame>().unwrap().seconds += 40;
        for _ in 0..40 {
            inst.tick();
        }
        assert_eq!(inst.count_nearby_items(home, 30.0, flower), 1);
        inst.inventory_mut(b).unwrap().items[0].count = 5;
        let spot = (cx - 12..=cx + 12)
            .flat_map(|x| (cz - 12..=cz + 12).map(move |z| [f64::from(x) + 0.5, home[1], f64::from(z) + 0.5]))
            .chain([spot])
            .find(|p| inst.count_nearby_items(*p, 1.0, flower) == 1);
        if let Some(spot) = spot {
            inst.teleport(a, [home[0] - 11.0, home[1], home[2] - 11.0], None);
            inst.teleport(b, spot, None);
            inst.tick();
            assert_eq!(left(&inst, b), 5);
        }
        inst.resource_mut::<TntRunGame>().unwrap().seconds += 25;
        for _ in 0..21 {
            inst.tick();
        }
        assert_eq!(inst.count_nearby_items(home, 40.0, flower), 0);
    }

    #[test]
    fn players_left_over_after_a_match_are_seated_again() {
        let (mut inst, _hub) = hub_instance();
        let (a, b) = (Uuid::from_u128(51), Uuid::from_u128(52));
        attach(&mut inst, a, "Stays");
        attach(&mut inst, b, "Leaves");
        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));
        leave(&mut inst, b);
        run_until(&mut inst, TntMatchState::Waiting, 300);
        // No lobby took the player in: after a few seconds they are in the next run.
        for _ in 0..140 {
            inst.tick();
        }
        let g = inst.resource::<TntRunGame>().unwrap();
        assert!(g.alive.contains(&a));
        assert_eq!(inst.game_mode(a), Some(2));
    }

    #[test]
    fn who_arrives_after_the_last_fall_plays_the_next_run() {
        let (mut inst, _hub) = hub_instance();
        let (a, b, late) = (Uuid::from_u128(53), Uuid::from_u128(54), Uuid::from_u128(55));
        attach(&mut inst, a, "Stays");
        attach(&mut inst, b, "Leaves");
        inst.resource_scope(|inst, g: &mut TntRunGame| g.force_start_for_test(inst));
        leave(&mut inst, b);
        run_until(&mut inst, TntMatchState::Ending, 100);
        attach(&mut inst, late, "Late");
        assert!(matchflow::is_ghost(&inst, late) && matchflow::wants_again(&inst, late));
        assert!(!matchflow::wants_again(&inst, a));
        run_until(&mut inst, TntMatchState::Waiting, 300);
        leave(&mut inst, a);
        for _ in 0..21 {
            inst.tick();
        }
        let g = inst.resource::<TntRunGame>().unwrap();
        assert!(g.alive.contains(&late));
    }

    #[test]
    fn the_result_lists_how_long_everyone_ran() {
        let (mut inst, _hub) = hub_instance();
        let ids: Vec<Uuid> = (71..75).map(Uuid::from_u128).collect();
        for (u, n) in ids.iter().zip(["terry_taner", "W4PL", "iIl", "uteus"]) {
            attach(&mut inst, *u, n);
        }
        inst.resource_scope(|inst, g: &mut TntRunGame| {
            g.force_start_for_test(inst);
            g.seconds = 83;
            g.winner = Some(ids[2]);
            g.out_at = HashMap::from([(ids[0], (100, 5)), (ids[1], (1_600, 80)), (ids[3], (1_600, 80))]);
        });
        let g = inst.resource::<TntRunGame>().unwrap();
        let shown = result(&inst, g).render(&g.messages, ids[0]);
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
        assert_eq!(text[1..3], ["TNT 런", "승리 » iIl"]);
        let rows = [("1 |", "1:23"), ("2 |", "1:20"), ("2 |", "1:20"), ("4 |", "0:05")];
        assert_eq!(table.len(), 4);
        for (row, (place, time)) in text[4..8].iter().zip(rows) {
            assert!(row.starts_with(place) && row.ends_with(time), "{row}");
        }
        // Who is out keeps no feathers.
        inst.resource_mut::<TntRunGame>().unwrap().winner = None;
        eliminate(&mut inst, ids[0], true);
        let feather = |inst: &Instance, u: Uuid| {
            mg::item_action(&inst.inventory(u).unwrap().items[0]) == Some("double-jump")
        };
        assert!(!feather(&inst, ids[0]));
        assert!(feather(&inst, ids[1]));
    }
}
