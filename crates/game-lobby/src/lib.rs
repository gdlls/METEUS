//! METEUS Lobby game module (`lobby2`, hotbar, launchpad, double jump, player hider,
//! void recovery, protection hooks, first-join firework, NPCs, holograms, and menus).

pub mod config;
pub mod games;
pub mod parkour;
pub mod visuals;

use config::LobbyConfig;
use mc_nbt::{Compound, Tag};
use mc_proto::packets::inventory::ClickType;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_hub::minigame::{self as mg, Boards};
use meteus_hub::rank_command::RankRefresh;
use meteus_hub::routing::InstanceRole;
use meteus_hub::{CosmeticClickOutcome, HubService};
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Priority, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, FireworkExplosion, FireworkShape, Fireworks, ItemStack};
use meteus_sim::menu::OFFHAND;
use meteus_sim::profile::SimProfile;
use parking_lot::Mutex;
use platform_db::profiles::PlayerProfile;
use platform_db::ranks::Rank;
use platform_ui::cosmetics::{
    CATEGORY_ROWS, CATEGORY_SLOTS, CosmeticCatalog, CosmeticCategory, CosmeticCategoryMenu, CosmeticMenuPage,
    MenuNavAction, SLOT_CATEGORY_CLOSE, SLOT_CLOSE, SLOT_COINS, format_coins,
};
use platform_ui::display::{BoardView, NameTagView, TabListView};
use platform_ui::hologram::{HologramRegistry, RenderedHologram};
use platform_ui::lang::Messages;
use platform_ui::menus::{build_games_menu, build_main_menu};
use platform_ui::npc::{NpcAction, NpcRegistry};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use visuals::LobbyVisuals;

pub const SLOT_MENU: usize = 0;
pub const SLOT_GAMES: usize = 4;
pub const SLOT_HIDER: usize = 8;

const LOBBY_ITEM_TAG: &str = "meteus_lobby_item";
const NPC_ENTITY_BASE: i32 = 200_000;
/// Player counts over the NPCs, sidebars.
const REFRESH_TICKS: u64 = 40;
/// The top-10 holograms of game lobbies.
const BOARDS_TICKS: u64 = 1_200;
/// A click on an NPC arrives as two packets (`InteractAt`, `Interact`).
const NPC_CLICK_TICKS: u64 = 4;
const MAX_TRACKED_FIREWORKS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyMenuKind {
    Main,
    Games,
    CosmeticsCategories,
    CosmeticsCategory(CosmeticCategory, usize),
}

pub struct LobbyState {
    pub config: LobbyConfig,
    pub messages: Arc<Messages>,
    pub hub: Option<Arc<Mutex<HubService>>>,
    pub hiders: HashSet<Uuid>,
    pub hider_cooldown_ms: HashMap<Uuid, i64>,
    pub jump_cooldown_ms: HashMap<Uuid, i64>,
    pub on_launchpad: HashSet<Uuid>,
    pub first_join_pending: HashSet<Uuid>,
    pub fireworks_launched: Vec<(Uuid, i32)>,
    pub holograms: HologramRegistry,
    pub rendered_holograms: HashMap<Uuid, Vec<RenderedHologram>>,
    pub npcs: NpcRegistry,
    pub npc_entities: HashMap<i32, usize>,
    pub boards: HashMap<Uuid, BoardView>,
    pub tabs: HashMap<Uuid, TabListView>,
    pub nametags: NameTagView,
    pub last_opened_menu: HashMap<Uuid, String>,
    pub active_menus: HashMap<Uuid, (i32, LobbyMenuKind)>,
    pub cosmetics: Option<CosmeticCatalog>,
    pub visuals: LobbyVisuals,
    game_boards: Boards,
    npc_clicked: HashMap<Uuid, u64>,
}

impl LobbyState {
    pub fn new(config: LobbyConfig, messages: Arc<Messages>, hub: Option<Arc<Mutex<HubService>>>) -> Self {
        let mut holograms = HologramRegistry::new(100_000);
        for spec in &config.holograms {
            holograms.upsert_spec(&config.world, spec);
        }
        let npcs = NpcRegistry::from_specs(config.npcs.clone());
        let npc_entities = (0..npcs.all().len())
            .map(|idx| (NPC_ENTITY_BASE + idx as i32, idx))
            .collect();
        Self {
            config,
            messages,
            hub,
            hiders: HashSet::new(),
            hider_cooldown_ms: HashMap::new(),
            jump_cooldown_ms: HashMap::new(),
            on_launchpad: HashSet::new(),
            first_join_pending: HashSet::new(),
            fireworks_launched: Vec::new(),
            holograms,
            rendered_holograms: HashMap::new(),
            npcs,
            npc_entities,
            boards: HashMap::new(),
            tabs: HashMap::new(),
            nametags: NameTagView::default(),
            last_opened_menu: HashMap::new(),
            active_menus: HashMap::new(),
            cosmetics: None,
            visuals: LobbyVisuals::default(),
            game_boards: Boards::default(),
            npc_clicked: HashMap::new(),
        }
    }

    pub fn npc_entity_id(&self, id: &str) -> Option<i32> {
        self.npcs
            .all()
            .iter()
            .position(|npc| npc.id == id)
            .map(|idx| NPC_ENTITY_BASE + idx as i32)
    }

    pub fn load_from_content_dir(
        content_dir: &Path,
        hub: Option<Arc<Mutex<HubService>>>,
    ) -> Result<Self, String> {
        let cfg = LobbyConfig::load_file(&content_dir.join("lobby/lobby.json"))?;
        Self::load_with(content_dir, cfg, hub)
    }

    fn load_with(
        content_dir: &Path,
        cfg: LobbyConfig,
        hub: Option<Arc<Mutex<HubService>>>,
    ) -> Result<Self, String> {
        let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang"))?);
        let mut state = Self::new(cfg, msgs, hub);
        state.cosmetics = match CosmeticCatalog::load_file(&content_dir.join("cosmetics.json")) {
            Ok(catalog) => Some(catalog),
            Err(e) => {
                tracing::warn!("failed to load cosmetics catalog: {e}");
                None
            }
        };
        Ok(state)
    }

    pub fn msg(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        self.messages.get_in("lobby", key, args)
    }

    fn is_staff(&self, player: Uuid) -> bool {
        self.hub.as_ref().is_some_and(|h| {
            let now = now_ms();
            h.lock()
                .profile(player)
                .is_some_and(|p| p.active_rank(now).is_staff())
        })
    }

    fn player_rank_coins(&self, player: Uuid) -> (Rank, i64, bool, bool) {
        let now = now_ms();
        if let Some(hub) = &self.hub {
            let h = hub.lock();
            if let Some(p) = h.profile(player) {
                let r = p.active_rank(now);
                return (
                    r,
                    p.coins,
                    p.settings.lobby_fly,
                    p.is_first_join || self.first_join_pending.contains(&player),
                );
            }
        }
        (Rank::Default, 0, true, self.first_join_pending.contains(&player))
    }
}

fn find_content_dir() -> PathBuf {
    if let Ok(p) = std::env::var("METEUS_CONTENT") {
        let pb = PathBuf::from(p);
        if pb.join("lobby/lobby.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("lobby/lobby.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

/// Default `Setup` for production / lobby shards.
pub fn setup() -> Setup {
    Setup {
        profile: SimProfile::lobby(),
        install,
        init: init_default,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

/// The lobbies of a full server: `main` main lobbies and one per game that has its own.
pub fn setups(main: usize) -> Vec<(String, Setup)> {
    (1..=main)
        .map(|n| format!("lobby-{n}"))
        .chain(games::GAME_LOBBIES.iter().map(|g| format!("{g}-lobby")))
        .map(|name| (name, setup()))
        .collect()
}

/// A main lobby, or the lobby of the game the instance is named after (`skywars-lobby`).
pub fn init_default(inst: &mut Instance) {
    inst.insert_resource(cosmetics::Policy {
        wearables: |_, _| true,
        ..Default::default()
    });
    inst.insert_resource(RankRefresh(refresh_rank));
    let dir = find_content_dir();
    let loaded = match games::lobby_game(inst.name()) {
        Some(game) => LobbyConfig::load_game(&dir, game).and_then(|cfg| {
            inst.use_map(&cfg.world)?;
            Ok(cfg)
        }),
        None => LobbyConfig::load_file(&dir.join("lobby/lobby.json")),
    }
    .and_then(|cfg| LobbyState::load_with(&dir, cfg, inst.service::<Mutex<HubService>>()));
    match loaded {
        Ok(mut state) => {
            let world = state.config.world.clone();
            match parkour::ParkourRuntime::load(&dir, &world) {
                Ok(rt) => {
                    rt.service
                        .decorate_world(&world, &mut state.holograms, &state.messages);
                    inst.insert_resource(rt);
                }
                Err(e) => tracing::warn!("failed to load parkour configs: {e}"),
            }
            update_labels(inst, &mut state, true);
            inst.insert_resource(state);
            meteus_hub::decor::furnish(inst, &world);
        }
        Err(e) => tracing::error!("failed to initialize LobbyState from {}: {e}", dir.display()),
    }
}

/// The names over the NPCs and, with `boards`, the top-10 holograms.
fn update_labels(inst: &Instance, state: &mut LobbyState, boards: bool) {
    let world = state.config.world.clone();
    for (id, top, lines) in games::npc_lines(inst, state) {
        state.holograms.upsert(id, world.clone(), top, lines, false);
    }
    if boards {
        let boards = games::board_lines(inst, &state.config, state);
        for (spec, lines) in state.config.boards.clone().into_iter().zip(boards) {
            let id = format!("board:{}", spec.id);
            state
                .holograms
                .upsert_lines(id, world.clone(), [spec.x, spec.y, spec.z], lines);
        }
    }
}

/// Registers every lobby hook and command into `reg`.
pub fn install(reg: &mut Registry) {
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.player_move.on(on_move);
    reg.hooks.toggle_flight.on(on_toggle_flight);
    reg.hooks.interact.add(Priority::High, false, on_interact);
    reg.hooks.entity_interact.on(on_entity_interact);
    reg.hooks.tick.on(on_tick);

    // Protection (DeluxeHub world settings).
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
        if inst.resource::<LobbyState>().is_some() {
            ev.cancelled = true;
        }
    });
    reg.hooks.item_drop.on(|inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.inventory_close.on(|inst, ev| {
        if let Some(state) = inst.resource_mut::<LobbyState>() {
            state.active_menus.remove(&ev.player);
        }
    });

    // Parkour (`Parkours.java` / `Endless.java`).
    reg.hooks.player_move.on(parkour::on_move);
    reg.hooks
        .interact
        .add(Priority::Normal, false, parkour::on_interact);
    reg.hooks.inventory_click.on(parkour::on_inventory_click);
    reg.hooks.leave.on(parkour::on_leave);
    reg.hooks.toggle_flight.on(parkour::on_toggle_flight);
    reg.hooks.tick.on(parkour::on_tick);

    // Commands.
    let t = &mut reg.commands;
    for (name, f) in [
        (
            "menu",
            CommandFn(cmd_menu as fn(&mut Instance, Uuid, &Parsed<CommandFn>)),
        ),
        ("games", CommandFn(cmd_games)),
        ("spawn", CommandFn(cmd_spawn)),
        ("help", CommandFn(cmd_help)),
        ("lobbies", CommandFn(cmd_lobbies)),
        ("pvp", CommandFn(|inst, p, _| inst.transfer(p, "pvp_lobby"))),
        ("피브이피", CommandFn(|inst, p, _| inst.transfer(p, "pvp_lobby"))),
        ("settings", CommandFn(|inst, p, _| games::open_settings(inst, p))),
        ("설정", CommandFn(|inst, p, _| games::open_settings(inst, p))),
        ("options", CommandFn(|inst, p, _| games::open_settings(inst, p))),
        ("cosmetics", CommandFn(cmd_cosmetics)),
        ("치장", CommandFn(cmd_cosmetics)),
        ("cosmetic", CommandFn(cmd_cosmetics)),
    ] {
        let node = t.literal(ROOT, name);
        t.executes(node, f);
    }

    // `/parkour` (alias `파쿠르`) — course checkpoint/reset/leave, endless parkour, leaderboard.
    for name in ["parkour", "파쿠르"] {
        let root = t.literal(ROOT, name);
        t.executes(root, CommandFn(parkour::cmd_help));
        for (sub, f) in [
            (
                "checkpoint",
                CommandFn(parkour::cmd_checkpoint as fn(&mut Instance, Uuid, &Parsed<CommandFn>)),
            ),
            ("reset", CommandFn(parkour::cmd_reset)),
            ("leave", CommandFn(parkour::cmd_leave)),
            ("leaderboard", CommandFn(parkour::cmd_leaderboard)),
        ] {
            let node = t.literal(root, sub);
            t.executes(node, f);
        }
        let endless = t.literal(root, "endless");
        t.executes(endless, CommandFn(parkour::cmd_endless));
        let area = t.argument(endless, "area", meteus_sim::commands::Parser::Word);
        t.executes(area, CommandFn(parkour::cmd_endless_area));
    }
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    let Some(spawn_pos) = inst.resource::<LobbyState>().map(|s| {
        (
            [s.config.spawn.x, s.config.spawn.y, s.config.spawn.z],
            s.config.spawn.yaw,
            s.config.spawn.pitch,
        )
    }) else {
        return;
    };

    inst.teleport(player, spawn_pos.0, Some((spawn_pos.1, spawn_pos.2)));
    let game_lobby = in_game_lobby(inst);
    // Everyone can double-jump (`allow_flight = true`); only eligible titles with `lobby_fly` stay flying.
    inst.set_allow_flight(player, !game_lobby);

    let Some((rank, coins, lobby_fly, should_firework, saved_hide)) =
        inst.resource::<LobbyState>().map(|state| {
            let (r, c, fly, first) = state.player_rank_coins(player);
            let hide = state
                .hub
                .as_ref()
                .is_some_and(|h| h.lock().profile(player).is_some_and(|p| p.settings.hide_players));
            (r, c, fly, first && state.config.first_join_firework, hide)
        })
    else {
        return;
    };
    if let Some(state) = inst.resource_mut::<LobbyState>() {
        if saved_hide {
            state.hiders.insert(player);
        } else {
            state.hiders.remove(&player);
        }
    }
    give_hotbar(inst, player);
    if (game_lobby || !(rank.can_fly() && lobby_fly)) && inst.is_flying(player) {
        inst.set_flying(player, false);
    }

    refresh_visibility(inst, player);
    refresh_hud(inst, player, rank, coins);
    if !game_lobby {
        welcome(inst, player, rank);
    }

    if should_firework {
        spawn_first_join_firework(inst, player, spawn_pos.0);
    }
    if let Some(state) = inst.resource_mut::<LobbyState>() {
        state.first_join_pending.remove(&player);
    }
}

fn in_game_lobby(inst: &Instance) -> bool {
    inst.resource::<LobbyState>()
        .is_some_and(|s| s.config.game.is_some())
}

/// The greeting of the main lobby; players with a title are announced to the others.
fn welcome(inst: &mut Instance, player: Uuid, rank: Rank) {
    let name = inst.player_name(player).unwrap_or("Player").to_owned();
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let args = [("player", Placeholder::Text(name))];
    let greeting = state.msg("join.welcome", &args);
    let (title, sub) = (state.msg("join.title", &[]), state.msg("join.subtitle", &args));
    let announce = (rank != Rank::Default).then(|| {
        let color = rank.name_color();
        let line = state
            .messages
            .raw_in("lobby", "join.announce")
            .unwrap_or("")
            .replace("<namecolor>", color)
            .replace("</namecolor>", &color.replace('<', "</"));
        let prefix = Placeholder::Component(state.messages.parse(rank.prefix(), &[]));
        let [who] = args;
        state.messages.parse(&line, &[("prefix", prefix), who])
    });
    inst.send_message(player, &greeting);
    mg::title(inst, player, &title, &sub, (10, 40, 10));
    inst.sound_to(player, "minecraft:entity.player.levelup", 1.0, 1.0);
    if let Some(line) = announce {
        inst.broadcast_message(&line);
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let _ = inst.resource_scope(|inst, state: &mut LobbyState| {
        state.hiders.remove(&player);
        state.hider_cooldown_ms.remove(&player);
        state.jump_cooldown_ms.remove(&player);
        state.on_launchpad.remove(&player);
        state.first_join_pending.remove(&player);
        state.fireworks_launched.retain(|(u, _)| *u != player);
        state.boards.remove(&player);
        state.game_boards.forget(player);
        state.npc_clicked.remove(&player);
        state.tabs.remove(&player);
        state.last_opened_menu.remove(&player);
        state.active_menus.remove(&player);
        state.visuals.despawn_for(inst, player);
        state.rendered_holograms.remove(&player);
        state.holograms.remove_player(player);
    });
}

fn on_tick(inst: &mut Instance, _: &mut hk::Tick) {
    let _ = inst.resource_scope(|inst, state: &mut LobbyState| {
        state.visuals.tick(inst);
    });
    if !inst.ticks().is_multiple_of(REFRESH_TICKS) || inst.players().is_empty() {
        return;
    }
    let boards = inst.ticks().is_multiple_of(BOARDS_TICKS);
    let _ = inst.resource_scope(|inst, state: &mut LobbyState| update_labels(inst, state, boards));
    for player in inst.players() {
        return_swapped(inst, player);
        if let Some((rank, coins, ..)) = inst.resource::<LobbyState>().map(|s| s.player_rank_coins(player)) {
            refresh_hud(inst, player, rank, coins);
        }
    }
}

/// The swap key puts a hotbar tool into the off hand, where it does nothing: back with it.
fn return_swapped(inst: &mut Instance, player: Uuid) {
    if inst.game_mode(player) == Some(1) {
        return;
    }
    let Some(inv) = inst.inventory_mut(player) else {
        return;
    };
    let tool = std::mem::replace(&mut inv.items[OFFHAND], ItemStack::EMPTY);
    if tool.is_empty() {
        return;
    }
    // Parkour items work from any slot.
    if let Some(slot) = inv.items[..9].iter_mut().find(|s| s.is_empty()) {
        *slot = tool;
    }
    if !parkour::active(inst, player) {
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items[..9].fill(ItemStack::EMPTY);
        }
        give_hotbar(inst, player);
    }
}

fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let Some((void_y, spawn_pos, spawn_rot, pad_top, pad_bottom, pad_power, pad_y)) =
        inst.resource::<LobbyState>().map(|s| {
            (
                s.config.void_y,
                [s.config.spawn.x, s.config.spawn.y, s.config.spawn.z],
                (s.config.spawn.yaw, s.config.spawn.pitch),
                s.config.launchpad.top.clone(),
                s.config.launchpad.bottom.clone(),
                s.config.launchpad.power,
                s.config.launchpad.power_y,
            )
        })
    else {
        return;
    };

    if ev.to[1] < void_y {
        inst.teleport(player, spawn_pos, Some(spawn_rot));
        return;
    }

    // Restore double-jump ability when standing on the ground, but not on a parkour course,
    // where flying fails the run.
    if inst.on_ground(player) == Some(true)
        && !inst.allow_flight(player)
        && !in_game_lobby(inst)
        && !parkour::active(inst, player)
    {
        inst.set_allow_flight(player, true);
    }

    // Launchpad detection (pressure plate on quartz block, debounced per press cycle).
    let foot = BlockPos::new(
        ev.to[0].floor() as i32,
        ev.to[1].floor() as i32,
        ev.to[2].floor() as i32,
    );
    let below = BlockPos::new(foot.x, foot.y - 1, foot.z);
    let bt = inst.block_table();
    let top_state = inst.block(foot);
    let bot_state = inst.block(below);
    let top_name = bt.blocks[bt.info(top_state).block as usize].name.as_str();
    let bot_name = bt.blocks[bt.info(bot_state).block as usize].name.as_str();
    let on_plate = matches_material(top_name, &pad_top) && matches_material(bot_name, &pad_bottom);

    let Some(triggered) = inst.resource_mut::<LobbyState>().map(|state| {
        if on_plate {
            state.on_launchpad.insert(player)
        } else {
            state.on_launchpad.remove(&player);
            false
        }
    }) else {
        return;
    };
    if triggered {
        let (yaw, pitch) = inst.rotation(player).unwrap_or((0.0, 0.0));
        let vel = launch_velocity(yaw, pitch, pad_power, pad_y);
        inst.set_velocity(player, vel);
        inst.play_sound(ev.to, "minecraft:entity.bat.takeoff", 7, 1.0, 1.0);
    }
}

fn on_toggle_flight(inst: &mut Instance, ev: &mut hk::ToggleFlight) {
    let player = ev.player;
    // The parkour handles (and fails) flying; game lobbies have no double jump.
    if matches!(inst.game_mode(player), Some(1 | 3)) || parkour::active(inst, player) {
        return;
    }
    if in_game_lobby(inst) {
        ev.cancelled = true;
        return;
    }
    let Some((rank, lobby_fly, power, power_y, cooldown_s)) = inst.resource::<LobbyState>().map(|s| {
        let (r, _, fly, _) = s.player_rank_coins(player);
        (
            r,
            fly,
            s.config.double_jump.power,
            s.config.double_jump.power_y,
            s.config.double_jump.cooldown_seconds,
        )
    }) else {
        return;
    };

    // Eligible titles with lobby_fly use real flight.
    if rank.can_fly() && lobby_fly {
        return;
    }

    ev.cancelled = true;
    inst.set_allow_flight(player, false);
    if !ev.flying {
        return;
    }

    let now = now_ms();
    let allowed = {
        let state = inst.resource_mut::<LobbyState>().unwrap();
        let last = state.jump_cooldown_ms.get(&player).copied();
        if last.is_some_and(|t| now - t < cooldown_s * 1_000) {
            false
        } else {
            state.jump_cooldown_ms.insert(player, now);
            true
        }
    };
    if !allowed {
        return;
    }

    let (yaw, pitch) = inst.rotation(player).unwrap_or((0.0, 0.0));
    let vel = launch_velocity(yaw, pitch, power, power_y);
    inst.set_velocity(player, vel);
    if let Some(pos) = inst.position(player) {
        inst.play_sound(pos, "minecraft:entity.bat.takeoff", 7, 1.0, 1.0);
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    if matches!(
        ev.action,
        hk::InteractAction::LeftClickBlock | hk::InteractAction::RightClickBlock
    ) && inst.game_mode(player) != Some(1)
    {
        ev.cancelled = true;
    }
    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) || ev.hand != 0
    {
        return;
    }
    if let Some(action) = mg::tool_action(inst, ev) {
        ev.cancelled = true;
        match action.as_str() {
            "play" => {
                let game = inst.resource::<LobbyState>().and_then(|s| s.config.game.clone());
                match game.as_deref().and_then(games::find) {
                    Some(g) if g.modes.len() > 1 => games::open_game(inst, player, g),
                    Some(g) => games::join(inst, player, g, Some("play")),
                    None => {}
                }
            }
            "cosmetics" => open_cosmetics_categories(inst, player),
            "lobby" => to_main_lobby(inst, player),
            _ => {}
        }
        return;
    }

    let tag_id = inst.inventory(player).and_then(|inv| {
        let stack = inv.selected_item();
        let Some(Comp::CustomData(nbt)) = stack.get(CompKind::CustomData) else {
            return None;
        };
        nbt.get_str(LOBBY_ITEM_TAG).map(str::to_owned)
    });
    let Some(id) = tag_id else {
        return;
    };
    ev.cancelled = true;
    match id.as_str() {
        "menu" => open_main_menu(inst, player),
        "games" => open_games_menu(inst, player),
        "hider" => toggle_hider(inst, player),
        _ => {}
    }
}

fn to_main_lobby(inst: &mut Instance, player: Uuid) {
    let target = inst
        .service::<Mutex<HubService>>()
        .and_then(|h| h.lock().router.choose_instance(InstanceRole::Lobby, 1, now_ms()));
    inst.transfer(player, target.as_deref().unwrap_or("lobby-1"));
}

fn give_hotbar(inst: &mut Instance, player: Uuid) {
    if let Some(game) = inst.resource::<LobbyState>().and_then(|s| s.config.game.clone()) {
        games::hotbar(inst, player, &game);
        return;
    }
    let Some((menu_item, games_item, hider_item)) = inst.resource::<LobbyState>().map(|state| {
        let hiding = state.hiders.contains(&player);
        let items = inst.item_table();
        let book_id = items.get("minecraft:book").unwrap_or_default();
        let star_id = items.get("minecraft:nether_star").unwrap_or_default();
        let dye_id = items
            .get(if hiding {
                "minecraft:gray_dye"
            } else {
                "minecraft:lime_dye"
            })
            .unwrap_or_default();

        let make = |id, tag_val: &str, name_key: &str, lore_key: &str| {
            let mut nbt = Compound::new();
            nbt.insert(LOBBY_ITEM_TAG, Tag::String(tag_val.to_owned()));
            ItemStack::new(id, 1)
                .with(Comp::ItemName(state.msg(name_key, &[])))
                .with(mg::lore([state.msg(lore_key, &[])]))
                .with(Comp::CustomData(nbt))
        };

        (
            make(book_id, "menu", "item.menu", "item.menu.lore"),
            make(star_id, "games", "item.games", "item.games.lore"),
            make(
                dye_id,
                "hider",
                if hiding {
                    "item.hider.hidden"
                } else {
                    "item.hider.shown"
                },
                if hiding {
                    "item.hider.hidden.lore"
                } else {
                    "item.hider.shown.lore"
                },
            ),
        )
    }) else {
        return;
    };
    // On a course only the hider is there, in an endless run not even that: the other slots
    // hold the parkour's items.
    if parkour::in_endless(inst, player) {
        return;
    }
    let on_course = parkour::active(inst, player);
    if let Some(inv) = inst.inventory_mut(player) {
        if !on_course {
            inv.items[SLOT_MENU] = menu_item;
            inv.items[SLOT_GAMES] = games_item;
        }
        inv.items[SLOT_HIDER] = hider_item;
    }
}

pub fn toggle_hider(inst: &mut Instance, player: Uuid) {
    let now = now_ms();
    enum HiderCheck {
        Cooldown(Component),
        Toggled(Component),
    }
    let Some(check) = inst.resource_mut::<LobbyState>().map(|state| {
        let cooldown_s = state.config.hider_cooldown_seconds;
        if let Some(&last) = state.hider_cooldown_ms.get(&player)
            && now - last < cooldown_s * 1_000
        {
            let secs = (cooldown_s * 1_000 - (now - last) + 999) / 1_000;
            HiderCheck::Cooldown(state.messages.get(
                "common.cooldown",
                &[("seconds", Placeholder::Text(secs.to_string()))],
            ))
        } else {
            state.hider_cooldown_ms.insert(player, now);
            let hiding = if state.hiders.contains(&player) {
                state.hiders.remove(&player);
                false
            } else {
                state.hiders.insert(player);
                true
            };
            let notice = state.msg(if hiding { "hider.hidden" } else { "hider.shown" }, &[]);
            if let Some(hub) = &state.hub {
                let mut h = hub.lock();
                if let Some(prof) = h.profile_mut(player) {
                    prof.settings.hide_players = hiding;
                }
                h.persist_settings(player);
            }
            HiderCheck::Toggled(notice)
        }
    }) else {
        return;
    };
    match check {
        HiderCheck::Cooldown(cd_msg) => inst.send_message(player, &cd_msg),
        HiderCheck::Toggled(notice) => {
            refresh_visibility(inst, player);
            give_hotbar(inst, player);
            inst.send_message(player, &notice);
        }
    }
}

pub fn refresh_visibility(inst: &mut Instance, player: Uuid) {
    let others: Vec<Uuid> = inst.players().into_iter().filter(|&u| u != player).collect();
    let Some(pairs): Option<Vec<(Uuid, bool, bool)>> = inst.resource::<LobbyState>().map(|state| {
        let p_hides = state.hiders.contains(&player);
        let p_is_staff = state.is_staff(player);
        others
            .iter()
            .map(|&other| {
                let o_hides = state.hiders.contains(&other);
                let o_is_staff = state.is_staff(other);
                (other, !(p_hides && !o_is_staff), !(o_hides && !p_is_staff))
            })
            .collect()
    }) else {
        return;
    };
    for (other, p_sees_o, o_sees_p) in pairs {
        inst.set_visible(player, other, p_sees_o);
        inst.set_visible(other, player, o_sees_p);
    }
}

/// `/setrank` on an online player: flight, staff visibility and the sidebar follow at once.
fn refresh_rank(inst: &mut Instance, player: Uuid, rank: Rank) {
    let Some((_, coins, lobby_fly, _)) = inst
        .resource::<LobbyState>()
        .map(|state| state.player_rank_coins(player))
    else {
        return;
    };
    if !(rank.can_fly() && lobby_fly)
        && inst.is_flying(player)
        && !matches!(inst.game_mode(player), Some(1 | 3))
    {
        inst.set_flying(player, false);
    }
    refresh_visibility(inst, player);
    refresh_hud(inst, player, rank, coins);
}

fn refresh_hud(inst: &mut Instance, player: Uuid, rank: Rank, coins: i64) {
    let inst_name = inst.name().to_owned();
    let player_name = inst.player_name(player).unwrap_or("Player").to_owned();
    let online = games::online(inst);
    let now = now_ms();

    let Some((title_msg, lines_holos)) = inst.resource_mut::<LobbyState>().map(|state| {
        let world_name = state.config.world.clone();
        let holos = state
            .holograms
            .resync_player(player, &player_name, &world_name, &state.messages);
        (state.messages.clone(), holos)
    }) else {
        return;
    };
    if let Some(state) = inst.resource_mut::<LobbyState>() {
        state.rendered_holograms.insert(player, lines_holos);
    }

    let game = inst.resource::<LobbyState>().and_then(|s| s.config.game.clone());
    if let Some(game) = &game {
        let _ = inst.resource_scope(|inst, state: &mut LobbyState| {
            let mut boards = std::mem::take(&mut state.game_boards);
            games::show_board(inst, &mut boards, state, player, game, coins);
            state.game_boards = boards;
        });
    }
    let Some(mut board) = inst.resource_mut::<LobbyState>().map(|state| {
        state
            .boards
            .remove(&player)
            .unwrap_or_else(|| BoardView::new("meteus_lobby"))
    }) else {
        return;
    };
    let Some(mut tab) = inst
        .resource_mut::<LobbyState>()
        .map(|state| state.tabs.remove(&player).unwrap_or_default())
    else {
        return;
    };
    if let Some(mut hud) = inst.hud(player) {
        if game.is_none() {
            board.update_default(&mut hud, &title_msg, &inst_name, rank, coins, online, now);
        }
        tab.refresh(&mut hud, &title_msg, online, &inst_name);
    }
    if let Some(state) = inst.resource_mut::<LobbyState>() {
        state.boards.insert(player, board);
        state.tabs.insert(player, tab);
    }
    sync_visuals(inst, player);
}

/// Spawns/updates/removes the lobby's client-visible NPC and hologram entities for `player`.
pub fn sync_visuals(inst: &mut Instance, player: Uuid) {
    let _ = inst.resource_scope(|inst, state: &mut LobbyState| {
        let holograms = state.rendered_holograms.get(&player).cloned().unwrap_or_default();
        state
            .visuals
            .sync_for(inst, player, &state.npcs, &state.npc_entities, &holograms);
    });
}

fn spawn_first_join_firework(inst: &mut Instance, player: Uuid, pos: [f64; 3]) {
    let rocket_id = inst
        .item_table()
        .get("minecraft:firework_rocket")
        .unwrap_or_default();
    if rocket_id.0 == 0 {
        return;
    }
    let Ok(fw) = Fireworks::new(
        1,
        vec![FireworkExplosion {
            shape: FireworkShape::LargeBall,
            colors: vec![0xFFEB84, 0xFFB908, 0x55FFFF],
            fade_colors: vec![0xFFFFFF],
            trail: true,
            twinkle: true,
        }],
    ) else {
        return;
    };
    let fw_item = ItemStack::new(rocket_id, 1).with(Comp::Fireworks(fw));
    if let Some(eid) = inst.spawn_firework(player, [pos[0], pos[1] + 0.5, pos[2]], fw_item)
        && let Some(state) = inst.resource_mut::<LobbyState>()
    {
        state.fireworks_launched.push((player, eid));
        if state.fireworks_launched.len() > MAX_TRACKED_FIREWORKS {
            let excess = state.fireworks_launched.len() - MAX_TRACKED_FIREWORKS;
            state.fireworks_launched.drain(..excess);
        }
    }
}

fn open_main_menu(inst: &mut Instance, player: Uuid) {
    let ver = inst
        .player_version(player)
        .unwrap_or(mc_proto::ProtocolVersion::LATEST);
    let online = games::online(inst);
    let Some(menu) = inst.resource_mut::<LobbyState>().map(|state| {
        state.last_opened_menu.insert(player, "main".into());
        build_main_menu(online, ver, &state.messages)
    }) else {
        return;
    };
    let it = inst.item_table();
    let star_id = it.get("minecraft:nether_star").unwrap_or_default();
    let compass_id = it.get("minecraft:compass").unwrap_or_default();
    let head_id = it.get("minecraft:player_head").unwrap_or_default();
    let banner_id = it.get("minecraft:white_banner").unwrap_or_default();
    let book_id = it.get("minecraft:book").unwrap_or_default();
    let chest_id = it.get("minecraft:ender_chest").unwrap_or_default();
    let emerald_id = it.get("minecraft:emerald").unwrap_or_default();
    let sign_id = it.get("minecraft:oak_sign").unwrap_or_default();
    let mut items = vec![ItemStack::EMPTY; 27];
    let slot_icons = [
        (11, star_id, 0),
        (10, compass_id, 1),
        (12, head_id, 2),
        (13, banner_id, 3),
        (15, book_id, 4),
        (14, chest_id, 5),
        (16, emerald_id, 6),
        (22, sign_id, 7),
    ];
    for (slot, item_id, btn_idx) in slot_icons {
        if let Some(btn) = menu.buttons.get(btn_idx) {
            items[slot] = ItemStack::new(item_id, 1)
                .with(Comp::ItemName(btn.label.clone()))
                .with(mg::lore([btn.tooltip.clone()]));
        }
    }
    if let Some(cid) = inst.open_display_menu(player, 3, menu.title, items)
        && let Some(state) = inst.resource_mut::<LobbyState>()
    {
        state.active_menus.insert(player, (cid, LobbyMenuKind::Main));
    }
}

/// Where each of `games::GAMES` is in the game menu.
const GAME_SLOTS: [usize; 6] = [10, 11, 12, 14, 15, 16];

pub(crate) fn open_games_menu(inst: &mut Instance, player: Uuid) {
    let ver = inst
        .player_version(player)
        .unwrap_or(mc_proto::ProtocolVersion::LATEST);
    let counts: Vec<(String, String, usize)> = games::GAMES
        .iter()
        .map(|g| (g.id.into(), g.title.into(), games::players(inst, g)))
        .collect();
    let Some(menu) = inst.resource_mut::<LobbyState>().map(|state| {
        state.last_opened_menu.insert(player, "games".into());
        build_games_menu(&counts, ver, &state.messages)
    }) else {
        return;
    };
    let it = inst.item_table();
    let mut items = vec![ItemStack::EMPTY; 27];
    for ((slot, game), btn) in GAME_SLOTS.iter().zip(games::GAMES).zip(&menu.buttons) {
        let icon = it.get(&format!("minecraft:{}", game.icon)).unwrap_or_default();
        items[*slot] = ItemStack::new(icon, 1)
            .with(Comp::ItemName(btn.label.clone()))
            .with(mg::lore([btn.tooltip.clone()]));
    }
    if let Some(cid) = inst.open_display_menu(player, 3, menu.title, items)
        && let Some(state) = inst.resource_mut::<LobbyState>()
    {
        state.active_menus.insert(player, (cid, LobbyMenuKind::Games));
    }
}

fn cosmetic_icon(inst: &Instance, material: &str, title: Component, lore: &[Component]) -> ItemStack {
    let items = inst.item_table();
    let key = if material.contains(':') {
        material.to_owned()
    } else {
        format!("minecraft:{}", material.to_ascii_lowercase())
    };
    let id = items
        .get(&key)
        .or_else(|| items.get("minecraft:paper"))
        .expect("paper");
    let mut stack = ItemStack::new(id, 1).with(Comp::ItemName(title.italic(false)));
    if !lore.is_empty() {
        stack.set(mg::lore(lore.iter().cloned()));
    }
    stack
}

fn lobby_profile(state: &LobbyState, player: Uuid) -> PlayerProfile {
    state
        .hub
        .as_ref()
        .and_then(|h| h.lock().profile(player).cloned())
        .unwrap_or_else(|| PlayerProfile::new(player, ""))
}

fn game_levels(state: &LobbyState, player: Uuid) -> HashMap<String, i32> {
    state
        .hub
        .as_ref()
        .map(|h| h.lock().game_levels(player))
        .unwrap_or_default()
}

fn cosmetic_page(
    state: &LobbyState,
    player: Uuid,
    category: CosmeticCategory,
    page: usize,
) -> Option<(CosmeticMenuPage, i64)> {
    let catalog = state.cosmetics.as_ref()?;
    let profile = lobby_profile(state, player);
    let coins = profile.coins;
    let levels = game_levels(state, player);
    let menu = CosmeticMenuPage::build(
        catalog,
        category,
        &profile,
        &levels,
        now_ms(),
        page,
        &state.messages,
    );
    Some((menu, coins))
}

fn open_cosmetics_categories(inst: &mut Instance, player: Uuid) {
    let Some(menu) = inst.resource::<LobbyState>().and_then(|state| {
        let catalog = state.cosmetics.as_ref()?;
        let profile = lobby_profile(state, player);
        let levels = game_levels(state, player);
        Some(CosmeticCategoryMenu::build(
            catalog,
            &profile,
            &levels,
            now_ms(),
            &state.messages,
        ))
    }) else {
        return;
    };
    let mut items = vec![ItemStack::EMPTY; usize::from(CATEGORY_ROWS) * 9];
    for entry in &menu.entries {
        items[entry.slot] = cosmetic_icon(inst, &entry.icon_material, entry.title.clone(), &entry.lore);
    }
    items[menu.close_slot] = cosmetic_icon(inst, "barrier", menu.close_title.clone(), &[]);
    if let Some(cid) = inst.open_display_menu(player, CATEGORY_ROWS, menu.title, items)
        && let Some(state) = inst.resource_mut::<LobbyState>()
    {
        state.last_opened_menu.insert(player, "cosmetics".into());
        state
            .active_menus
            .insert(player, (cid, LobbyMenuKind::CosmeticsCategories));
    }
}

fn open_cosmetics_category(inst: &mut Instance, player: Uuid, category: CosmeticCategory, page: usize) {
    let Some((menu, messages, coins)) = inst.resource::<LobbyState>().and_then(|state| {
        let (menu, coins) = cosmetic_page(state, player, category, page)?;
        Some((menu, state.messages.clone(), coins))
    }) else {
        return;
    };
    let mut items = vec![ItemStack::EMPTY; 54];
    for entry in &menu.entries {
        let mut item = cosmetic_icon(inst, &entry.icon_material, entry.title.clone(), &entry.lore);
        if entry.glint {
            item.set(Comp::GlintOverride(true));
        }
        items[entry.slot] = item;
    }
    for (slot, nav) in &menu.nav_buttons {
        let title = match nav {
            MenuNavAction::PrevPage(_) => messages.get_in("lobby", "control.previous", &[]),
            MenuNavAction::NextPage(_) => messages.get_in("lobby", "control.next", &[]),
            MenuNavAction::BackToCategories => messages.get("cosmetic.menu.back", &[]),
        };
        items[*slot] = cosmetic_icon(inst, "arrow", title, &[]);
    }
    let coins_title = messages.get(
        "cosmetic.menu.coins",
        &[("coins", Placeholder::Text(format_coins(coins)))],
    );
    items[SLOT_COINS] = cosmetic_icon(inst, "gold_nugget", coins_title, &[]);
    items[SLOT_CLOSE] = cosmetic_icon(inst, "barrier", messages.get("cosmetic.menu.close", &[]), &[]);
    if let Some(cid) = inst.open_display_menu(player, 6, menu.title, items)
        && let Some(state) = inst.resource_mut::<LobbyState>()
    {
        state.last_opened_menu.insert(player, "cosmetics".into());
        state.active_menus.insert(
            player,
            (cid, LobbyMenuKind::CosmeticsCategory(category, menu.page)),
        );
    }
}

fn handle_cosmetic_click(
    inst: &mut Instance,
    player: Uuid,
    category: CosmeticCategory,
    page: usize,
    cosmetic_id: &str,
) {
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let messages = state.messages.clone();
    let outcome = match (state.cosmetics.as_ref(), state.hub.as_ref()) {
        (Some(catalog), Some(hub)) => {
            let mut hub = hub.lock();
            let levels = hub.game_levels(player);
            hub.click_cosmetic(player, catalog, cosmetic_id, &levels, now_ms())
        }
        _ => CosmeticClickOutcome::StorageUnavailable,
    };
    cosmetics::refresh_player(inst, player);
    let (message, sound, reopen) = match outcome {
        CosmeticClickOutcome::Unequipped { name } => (
            Some(messages.get("cosmetic.unequipped", &[("name", Placeholder::Text(name))])),
            Some(("minecraft:ui.button.click", 0.7, 1.0)),
            true,
        ),
        CosmeticClickOutcome::Equipped { name } => (
            Some(messages.get("cosmetic.equipped", &[("name", Placeholder::Text(name))])),
            Some(("minecraft:ui.button.click", 0.7, 1.0)),
            true,
        ),
        CosmeticClickOutcome::Bought { name, price } => (
            Some(messages.get(
                "cosmetic.bought",
                &[
                    ("name", Placeholder::Text(name)),
                    ("price", Placeholder::Text(price.to_string())),
                ],
            )),
            Some(("minecraft:entity.player.levelup", 0.9, 1.5)),
            true,
        ),
        CosmeticClickOutcome::AlreadyOwned => (None, None, true),
        CosmeticClickOutcome::NeedLevel { level } => (
            Some(messages.get(
                "cosmetic.need-level",
                &[("level", Placeholder::Text(level.to_string()))],
            )),
            Some(("minecraft:entity.villager.no", 0.8, 1.0)),
            false,
        ),
        CosmeticClickOutcome::NeedRank { rank } => (
            Some(messages.get(
                "cosmetic.need-rank",
                &[("rank", Placeholder::Component(messages.parse(rank.prefix(), &[])))],
            )),
            Some(("minecraft:entity.villager.no", 0.8, 1.0)),
            false,
        ),
        CosmeticClickOutcome::NotEnoughCoins { price } => (
            Some(messages.get(
                "cosmetic.no-coins",
                &[("price", Placeholder::Text(price.to_string()))],
            )),
            Some(("minecraft:entity.villager.no", 0.8, 1.0)),
            false,
        ),
        CosmeticClickOutcome::StorageUnavailable => {
            (Some(messages.get("common.storage-unavailable", &[])), None, false)
        }
    };
    if let Some((sound, volume, pitch)) = sound {
        inst.sound_to(player, sound, volume, pitch);
    }
    if let Some(message) = message {
        inst.send_message(player, &message);
    }
    if reopen {
        open_cosmetics_category(inst, player, category, page);
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let player = ev.player;
    if let Some(action) = mg::clicked_button(inst, ev) {
        ev.cancelled = true;
        games::click(inst, player, &action);
        return;
    }
    let active = inst
        .resource::<LobbyState>()
        .and_then(|s| s.active_menus.get(&player).copied());
    let Some((cid, kind)) = active else {
        if inst.game_mode(player) != Some(1) {
            ev.cancelled = true;
        }
        return;
    };
    if ev.container != cid {
        if inst.game_mode(player) != Some(1) {
            ev.cancelled = true;
        }
        return;
    }
    ev.cancelled = true;
    if !matches!(ev.click, ClickType::Pickup | ClickType::QuickMove) {
        return;
    }
    match kind {
        LobbyMenuKind::Main => match ev.slot {
            11 => open_games_menu(inst, player),
            10 => games::open_lobbies(inst, player),
            14 => open_cosmetics_categories(inst, player),
            22 => send_help(inst, player),
            12 => run_command(inst, player, ev.container, "friend list"),
            13 => run_command(inst, player, ev.container, "party"),
            15 => games::open_settings(inst, player),
            16 => run_command(inst, player, ev.container, "ranking"),
            _ => {}
        },
        LobbyMenuKind::Games => {
            let game = GAME_SLOTS.iter().position(|&s| s as i16 == ev.slot);
            if let Some(game) = game.and_then(|i| games::GAMES.get(i)) {
                games::open_game(inst, player, game);
            }
        }
        LobbyMenuKind::CosmeticsCategories => {
            let slot = ev.slot as usize;
            if slot == SLOT_CATEGORY_CLOSE {
                inst.close_display(player, ev.container);
            } else if let Some(idx) = CATEGORY_SLOTS.iter().position(|&s| s == slot) {
                open_cosmetics_category(inst, player, CosmeticCategory::ALL[idx], 0);
            }
        }
        LobbyMenuKind::CosmeticsCategory(category, page) => {
            let slot = ev.slot as usize;
            let Some(menu) = inst
                .resource::<LobbyState>()
                .and_then(|state| cosmetic_page(state, player, category, page))
                .map(|(menu, _)| menu)
            else {
                return;
            };
            if slot == SLOT_CLOSE {
                inst.close_display(player, ev.container);
                return;
            }
            if let Some((_, nav)) = menu.nav_buttons.iter().find(|(s, _)| *s == slot) {
                match nav {
                    MenuNavAction::PrevPage(next) | MenuNavAction::NextPage(next) => {
                        open_cosmetics_category(inst, player, category, *next);
                    }
                    MenuNavAction::BackToCategories => open_cosmetics_categories(inst, player),
                }
                return;
            }
            if let Some(entry) = menu.entries.iter().find(|e| e.slot == slot) {
                handle_cosmetic_click(inst, player, category, page, &entry.cosmetic_id);
            }
        }
    }
}

/// A menu entry that stands for a command of the hub.
fn run_command(inst: &mut Instance, player: Uuid, container: i32, line: &str) {
    inst.close_display(player, container);
    inst.execute_command(player, line);
}

fn on_entity_interact(inst: &mut Instance, ev: &mut hk::EntityInteract) {
    let player = ev.player;
    if !ev.attack && ev.hand != 0 {
        return;
    }
    let Some((action, at)) = inst.resource::<LobbyState>().and_then(|s| {
        s.npc_entities
            .get(&ev.entity_id)
            .and_then(|&idx| s.npcs.all().get(idx))
            .map(|npc| (npc.action.clone(), [npc.x, npc.y, npc.z]))
    }) else {
        return;
    };
    ev.cancelled = true;
    if !inst.reaches(player, at) {
        return;
    }
    let now = inst.ticks();
    let clicked = inst
        .resource_mut::<LobbyState>()
        .and_then(|s| s.npc_clicked.insert(player, now));
    if clicked.is_some_and(|last| now - last < NPC_CLICK_TICKS) {
        return;
    }
    match action {
        NpcAction::Game { game, mode } => match games::find(&game) {
            // An NPC without a mode leads to the game's lobby.
            Some(def) => games::join(inst, player, def, mode.as_deref()),
            None => {
                if let Some(msg) = inst.resource::<LobbyState>().map(|s| s.msg("game.unknown", &[])) {
                    inst.send_message(player, &msg);
                }
            }
        },
        NpcAction::Menu { menu } => match menu.trim().to_ascii_lowercase().as_str() {
            "games" => open_games_menu(inst, player),
            "help" => send_help(inst, player),
            // Keep the legacy main-menu fallback when the cosmetic catalog is not loaded.
            "cosmetics"
                if inst
                    .resource::<LobbyState>()
                    .is_some_and(|s| s.cosmetics.is_some()) =>
            {
                open_cosmetics_categories(inst, player);
            }
            _ => open_main_menu(inst, player),
        },
        NpcAction::Command { command } => {
            let cmd = command.trim().trim_start_matches('/');
            inst.execute_command(player, cmd);
        }
        NpcAction::Lobby if in_game_lobby(inst) => to_main_lobby(inst, player),
        NpcAction::Lobby => games::open_lobbies(inst, player),
    }
}

fn cmd_menu(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    open_main_menu(inst, player);
}
fn cmd_games(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    open_games_menu(inst, player);
}
fn send_help(inst: &mut Instance, player: Uuid) {
    let msg = inst
        .resource::<LobbyState>()
        .map(|s| s.msg("help.body", &[]))
        .unwrap_or_else(|| Component::text("/menu, /games, /spawn, /discord"));
    inst.send_message(player, &msg);
}

fn teleport_spawn(inst: &mut Instance, player: Uuid) {
    let Some((pos, rot)) = inst.resource::<LobbyState>().map(|s| {
        (
            [s.config.spawn.x, s.config.spawn.y, s.config.spawn.z],
            (s.config.spawn.yaw, s.config.spawn.pitch),
        )
    }) else {
        return;
    };
    inst.teleport(player, pos, Some(rot));
}

fn cmd_spawn(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    teleport_spawn(inst, player);
}
fn cmd_help(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    send_help(inst, player);
}
fn cmd_lobbies(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    games::open_lobbies(inst, player);
}
fn cmd_cosmetics(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    open_cosmetics_categories(inst, player);
}
fn launch_velocity(yaw_deg: f32, pitch_deg: f32, power: f64, power_y: f64) -> [f64; 3] {
    let look = mc_types::mth::view_vector(yaw_deg, pitch_deg);
    [look[0] * power, power_y, look[2] * power]
}

fn matches_material(mc_block_name: &str, bukkit_name: &str) -> bool {
    let stripped = mc_block_name.strip_prefix("minecraft:").unwrap_or(mc_block_name);
    stripped.eq_ignore_ascii_case(bukkit_name)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_proto::ProtocolVersion;
    use mc_proto::ids::PacketKind;
    use mc_proto::packets::play::{
        AddEntity, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities, Sound, SystemChat,
    };
    use meteus_net::{OutMsg, SessionTx};
    use meteus_runtime::Runnable;
    use meteus_sim::hooks::{
        AnvilRename, BlockBreak, EntityDamage, Interact, InteractAction, ItemDrop, PlayerMove, ToggleFlight,
    };
    use meteus_sim::instance::Instance;
    use meteus_sim::maps::MapStore;
    use meteus_sim::{CarryCore, PlayerCarry, SimContext, globals::Globals};
    use platform_db::profiles::PlayerProfile;
    use platform_ui::cosmetics::{PAGE_SLOTS, SLOT_BACK_CATEGORIES};
    use platform_ui::npc::npc_uuid;
    use std::collections::BTreeSet;
    use std::sync::OnceLock;
    use tokio::sync::mpsc::UnboundedReceiver;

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

    fn drain(rx: &mut UnboundedReceiver<OutMsg>) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let OutMsg::Body(body) = m {
                out.push(body.as_ref().clone());
            }
        }
        out
    }

    fn attach_player(inst: &mut Instance, uuid: Uuid, name: &str) -> UnboundedReceiver<OutMsg> {
        attach_player_version(inst, uuid, name, ProtocolVersion::LATEST)
    }

    fn attach_player_version(
        inst: &mut Instance,
        uuid: Uuid,
        name: &str,
        version: ProtocolVersion,
    ) -> UnboundedReceiver<OutMsg> {
        attach_with_skin(inst, uuid, name, version, None)
    }

    fn attach_with_skin(
        inst: &mut Instance,
        uuid: Uuid,
        name: &str,
        version: ProtocolVersion,
        skin: Option<&str>,
    ) -> UnboundedReceiver<OutMsg> {
        let (tx, rx) = SessionTx::channel(version);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: skin
                    .map(|value| mc_proto::packets::login::Property {
                        name: "textures".into(),
                        value: value.into(),
                        signature: Some("own".into()),
                    })
                    .into_iter()
                    .collect(),
            },
            version,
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
        rx
    }

    fn parse_play_packets(
        rx: &mut UnboundedReceiver<OutMsg>,
        version: ProtocolVersion,
    ) -> Vec<(PacketKind, Vec<u8>)> {
        drain(rx)
            .into_iter()
            .filter_map(|body| {
                mc_proto::packets::split(
                    &body,
                    version,
                    mc_proto::State::Play,
                    mc_proto::Direction::Clientbound,
                )
                .ok()
                .map(|(kind, mut reader)| (kind, reader.rest().to_vec()))
            })
            .collect()
    }

    fn decode_all<P: mc_proto::packets::Packet>(
        pkts: &[(PacketKind, Vec<u8>)],
        version: ProtocolVersion,
    ) -> Vec<P> {
        pkts.iter()
            .filter(|(kind, _)| *kind == P::KIND)
            .filter_map(|(_, payload)| {
                mc_proto::packets::decode::<P>(mc_proto::Reader::new(payload), version).ok()
            })
            .collect()
    }

    fn set_entity_data_target(payload: &[u8]) -> Option<i32> {
        mc_proto::Reader::new(payload).varint().ok()
    }

    fn set_entity_data_contains(payload: &[u8], expected_nbt: &[u8]) -> bool {
        expected_nbt.is_empty()
            || payload
                .windows(expected_nbt.len())
                .any(|window| window == expected_nbt)
    }

    fn lobby_fixture() -> LobbyConfig {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        LobbyConfig::load_file(&root.join("content/lobby/lobby.json")).expect("load lobby.json")
    }

    fn lobby_test_state(cfg: &LobbyConfig) -> LobbyState {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let msgs = Arc::new(Messages::load_dir(&root.join("content/lang")).unwrap());
        LobbyState::new(cfg.clone(), msgs, None)
    }

    fn lobby_test_instance(cfg: &LobbyConfig, state: LobbyState) -> Instance {
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-lobby-void".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=1)
                    .flat_map(|x| {
                        (-1..=1).map(move |z| {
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
        let setup = Setup {
            profile: SimProfile::lobby(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(
            sim_ctx(),
            "lobby-1",
            tpl,
            ([cfg.spawn.x, cfg.spawn.y, cfg.spawn.z], cfg.spawn.yaw),
            &setup,
        );
        inst.insert_resource(state);
        inst
    }

    #[test]
    fn the_main_lobby_has_seven_npcs_on_solid_ground_facing_the_middle() {
        let cfg = lobby_fixture();
        assert_eq!(cfg.world, "lobby2");
        assert!((cfg.void_y - 30.0).abs() < 1e-6);
        assert_eq!(cfg.holograms.len(), 6);
        let leads_to: Vec<&str> = cfg
            .npcs
            .iter()
            .map(|npc| match &npc.action {
                NpcAction::Game { game, mode: None } => game,
                NpcAction::Menu { menu } => menu,
                other => panic!("{other:?}"),
            })
            .map(String::as_str)
            .collect();
        assert_eq!(
            leads_to,
            [
                "bedwars",
                "skywars",
                "buildbattle",
                "tntrun",
                "pvp",
                "bridge",
                "cosmetics"
            ]
        );
        let (inst, _) = hub_instance("lobby-1", NETWORK);
        let empty = |x: f64, y: i32, z: f64| {
            let pos = BlockPos::new(x.floor() as i32, y, z.floor() as i32);
            inst.block_table().info(inst.block(pos)).is_air
        };
        for (i, npc) in cfg.npcs.iter().enumerate() {
            let y = npc.y as i32;
            assert_eq!(npc.y, f64::from(y));
            assert!(!empty(npc.x, y - 1, npc.z), "{} stands on nothing", npc.id);
            assert!(
                empty(npc.x, y, npc.z) && empty(npc.x, y + 1, npc.z),
                "{} is stuck",
                npc.id
            );
            // Its look goes through x = 0, z = 0.
            let look = mc_types::mth::view_vector(npc.yaw, npc.pitch);
            let away = npc.x.hypot(npc.z);
            assert!(
                (npc.x + look[0] * away).hypot(npc.z + look[2] * away) < 0.05 && look[1].abs() < 1e-6,
                "{} looks at {look:?}",
                npc.id
            );
            // Left and right of the middle one are alike.
            let twin = &cfg.npcs[cfg.npcs.len() - 1 - i];
            assert_eq!((npc.x + twin.x, npc.z), (1.0, twin.z));
        }
        // The spawn looks at them.
        let look = mc_types::mth::view_vector(cfg.spawn.yaw, 0.0);
        assert!(look[2] < -0.99);
    }

    #[test]
    fn lobby_protection_hider_void_launchpad_and_first_join() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let content_dir = root.join("content");
        let cfg = LobbyConfig::load_file(&content_dir.join("lobby/lobby.json")).unwrap();
        let msgs = Arc::new(Messages::load_dir(&content_dir.join("lang")).unwrap());
        let hub = Arc::new(Mutex::new(HubService::new(msgs.clone())));

        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-lobby-void".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=1)
                    .flat_map(|x| {
                        (-1..=1).map(move |z| {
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
        let setup = Setup {
            profile: SimProfile::lobby(),
            install,
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new(
            sim_ctx(),
            "lobby-1",
            tpl,
            ([cfg.spawn.x, cfg.spawn.y, cfg.spawn.z], cfg.spawn.yaw),
            &setup,
        );

        let p1 = Uuid::from_u128(101);
        let p2 = Uuid::from_u128(102);

        // p1 is a genuine first-join player; p2 is returning.
        let mut prof1 = PlayerProfile::new(p1, "FirstJoiner");
        prof1.is_first_join = true;
        let mut prof2 = PlayerProfile::new(p2, "Returning");
        prof2.is_first_join = false;

        {
            let mut h = hub.lock();
            h.upsert_online_player(prof1, "lobby-1", meteus_hub::routing::InstanceRole::Lobby, 1_000);
            h.upsert_online_player(prof2, "lobby-1", meteus_hub::routing::InstanceRole::Lobby, 1_000);
        }

        let lobby_state = LobbyState::new(cfg.clone(), msgs, Some(hub));
        inst.insert_resource(lobby_state);

        let mut rx1 = attach_player(&mut inst, p1, "FirstJoiner");
        let mut rx2 = attach_player(&mut inst, p2, "Returning");
        let _ = drain(&mut rx1);
        let _ = drain(&mut rx2);

        // Hotbar check
        let inv1 = inst.inventory(p1).unwrap();
        assert_eq!(
            inst.item_table().info(inv1.items[SLOT_MENU].item).name,
            "minecraft:book"
        );
        assert_eq!(
            inst.item_table().info(inv1.items[SLOT_GAMES].item).name,
            "minecraft:nether_star"
        );
        assert_eq!(
            inst.item_table().info(inv1.items[SLOT_HIDER].item).name,
            "minecraft:lime_dye"
        );

        // First-join firework spawned ONLY for p1 (`is_first_join == true`), not for p2.
        let fw = &inst.resource::<LobbyState>().unwrap().fireworks_launched;
        assert_eq!(fw.len(), 1);
        assert_eq!(fw[0].0, p1);

        // Protection hooks cancel damage, block break, and drop.
        let mut dmg = EntityDamage {
            victim: p1,
            attacker: None,
            damage_type: "minecraft:generic".into(),
            damage: 4.0,
            final_damage: 4.0,
            cancelled: false,
        };
        inst.fire(&mut dmg);
        assert!(dmg.cancelled);

        let mut brk = BlockBreak {
            player: p1,
            pos: BlockPos::new(0, 63, 0),
            state: mc_data::blocks::BlockState(0),
            drop_items: true,
            cancelled: false,
        };
        inst.fire(&mut brk);
        assert!(brk.cancelled);

        let mut drop_ev = ItemDrop {
            player: p1,
            stack: ItemStack::EMPTY,
            cancelled: false,
        };
        inst.fire(&mut drop_ev);
        assert!(drop_ev.cancelled);

        // Void recovery: below voidY teleports back to spawn.
        let mut void_move = PlayerMove {
            player: p1,
            from: [cfg.spawn.x, 31.0, cfg.spawn.z],
            to: [cfg.spawn.x, 29.0, cfg.spawn.z],
            cancelled: false,
        };
        inst.fire(&mut void_move);
        let pos = inst.position(p1).unwrap();
        assert!((pos[1] - cfg.spawn.y).abs() < 1e-6);

        // Launchpad: place quartz + light weighted pressure plate at (5, 64, 5).
        let quartz = inst.block_table().state("minecraft:quartz_block", &[]).unwrap();
        let plate = inst
            .block_table()
            .state("minecraft:light_weighted_pressure_plate", &[])
            .unwrap();
        inst.place(BlockPos::new(5, 63, 5), quartz);
        inst.place(BlockPos::new(5, 64, 5), plate);
        let mut pad_move = PlayerMove {
            player: p1,
            from: [5.5, 64.0, 4.5],
            to: [5.5, 64.0, 5.5],
            cancelled: false,
        };
        inst.fire(&mut pad_move);
        assert!((inst.velocity(p1).unwrap()[1] - cfg.launchpad.power_y).abs() < 1e-6);

        // Double jump on ToggleFlight applies upward velocity and revokes allow_flight until landing.
        let mut flight = ToggleFlight {
            player: p1,
            flying: true,
            cancelled: false,
        };
        inst.fire(&mut flight);
        assert!(flight.cancelled);
        assert!(!inst.allow_flight(p1));
        assert!((inst.velocity(p1).unwrap()[1] - cfg.double_jump.power_y).abs() < 1e-6);

        // Toggle hider hides p2 from p1, switches dye to gray_dye, and enforces cooldown.
        assert!(inst.can_see(p1, p2));
        if let Some(inv) = inst.inventory_mut(p1) {
            inv.selected = SLOT_HIDER;
        }
        let mut interact = Interact {
            player: p1,
            action: InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut interact);
        assert!(!inst.can_see(p1, p2));
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p1).unwrap().items[SLOT_HIDER].item)
                .name,
            "minecraft:gray_dye"
        );
        // Immediate second click hits cooldown and keeps hidden.
        inst.fire(&mut interact);
        assert!(!inst.can_see(p1, p2));

        // Offhand interact (`hand: 1`) does not toggle or trigger menu items.
        let mut offhand_click = Interact {
            player: p2,
            action: InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 1,
            cancelled: false,
        };
        if let Some(inv) = inst.inventory_mut(p2) {
            inv.selected = SLOT_HIDER;
        }
        inst.fire(&mut offhand_click);
        assert!(inst.can_see(p2, p1));

        // Saved `hide_players = true` is restored on join, and menus + NPCs work safely.
        let p3 = Uuid::from_u128(103);
        let mut prof3 = PlayerProfile::new(p3, "SavedHider");
        prof3.settings.hide_players = true;
        {
            let state = inst.resource::<LobbyState>().unwrap();
            let hub = state.hub.as_ref().unwrap();
            hub.lock().upsert_online_player(
                prof3,
                "lobby-1",
                meteus_hub::routing::InstanceRole::Lobby,
                2_000,
            );
        }
        let mut rx3 = attach_player(&mut inst, p3, "SavedHider");
        let _ = drain(&mut rx3);
        assert!(!inst.can_see(p3, p2));
        assert_eq!(
            inst.resource::<LobbyState>()
                .unwrap()
                .rendered_holograms
                .get(&p3)
                .map(|v| v.len()),
            Some(6)
        );
        open_games_menu(&mut inst, p3);
        let (cid, kind) = inst.resource::<LobbyState>().unwrap().active_menus[&p3];
        assert_eq!(kind, LobbyMenuKind::Games);
        let mut click = hk::InventoryClick {
            player: p3,
            container: cid,
            slot: 11,
            button: 0,
            click: ClickType::Pickup,
            cancelled: false,
        };
        inst.fire(&mut click);
        assert!(click.cancelled);
        assert_eq!(inst.resource::<LobbyState>().unwrap().npc_entities.len(), 7);
    }

    #[test]
    fn lobby_join_spawns_npcs_and_holograms_and_syncs_changes() {
        let cfg = lobby_fixture();
        let state = lobby_test_state(&cfg);
        let mut inst = lobby_test_instance(&cfg, state);
        let p = Uuid::from_u128(301);
        let mut rx = attach_player(&mut inst, p, "LobbySpawnViewer");
        let initial = parse_play_packets(&mut rx, ProtocolVersion::LATEST);

        let (npc_entities, holo_entities) = {
            let st = inst.resource::<LobbyState>().unwrap();
            let mut npc_entities: Vec<(i32, Uuid)> = st
                .npc_entities
                .iter()
                .map(|(&eid, &idx)| (eid, npc_uuid(&st.npcs.all()[idx].id)))
                .collect();
            npc_entities.sort_by_key(|(eid, _)| *eid);
            let holo_entities: Vec<(i32, Component)> = st
                .rendered_holograms
                .get(&p)
                .expect("rendered holograms tracked on join")
                .iter()
                .map(|h| (h.entity_id, h.text.clone()))
                .collect();
            (npc_entities, holo_entities)
        };
        assert_eq!(npc_entities.len(), 7);
        assert_eq!(holo_entities.len(), 6);

        let adds: Vec<AddEntity> = decode_all(&initial, ProtocolVersion::LATEST);
        assert_eq!(adds.len(), npc_entities.len() + holo_entities.len());
        let mannequin = inst.entity_type_id_for(p, "minecraft:mannequin").unwrap();
        let text_display = inst.entity_type_id_for(p, "minecraft:text_display").unwrap();
        for (id, expected_uuid) in &npc_entities {
            let add = adds.iter().find(|a| a.id == *id).expect("NPC body spawned");
            assert_eq!(add.entity_type, mannequin, "NPC {id} must be a mannequin");
            assert_eq!(add.uuid, *expected_uuid, "NPC {id} keeps the D79 UUID");
        }
        for (hid, _) in &holo_entities {
            let add = adds.iter().find(|a| a.id == *hid).expect("hologram spawned");
            assert_eq!(
                add.entity_type, text_display,
                "hologram {hid} must be a text display"
            );
        }

        let sed: Vec<&(PacketKind, Vec<u8>)> = initial
            .iter()
            .filter(|(kind, _)| *kind == PacketKind::PlayClientboundSetEntityData)
            .collect();
        for id in npc_entities
            .iter()
            .map(|(id, _)| id)
            .chain(holo_entities.iter().map(|(id, _)| id))
        {
            assert!(
                sed.iter()
                    .any(|(_, payload)| set_entity_data_target(payload) == Some(*id)),
                "SetEntityData missing for entity {id}"
            );
        }
        for (hid, text) in &holo_entities {
            let mut expected = Vec::new();
            mc_proto::buf::put_nbt(&mut expected, Some(&text.to_nbt(774)));
            assert!(
                sed.iter().any(|(_, payload)| {
                    set_entity_data_target(payload) == Some(*hid)
                        && set_entity_data_contains(payload, &expected)
                }),
                "hologram text missing for entity {hid}"
            );
        }

        // An unchanged sync must not re-spawn or remove anything.
        sync_visuals(&mut inst, p);
        let unchanged = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(decode_all::<AddEntity>(&unchanged, ProtocolVersion::LATEST).is_empty());
        assert!(decode_all::<RemoveEntities>(&unchanged, ProtocolVersion::LATEST).is_empty());

        // Changing a hologram's text updates it in place with SetEntityData.
        let sel_id = inst
            .resource::<LobbyState>()
            .unwrap()
            .rendered_holograms
            .get(&p)
            .unwrap()
            .iter()
            .find(|h| h.id.0 == "sel")
            .unwrap()
            .entity_id;
        {
            let st = inst.resource_mut::<LobbyState>().unwrap();
            let world = st.config.world.clone();
            st.holograms.upsert(
                "sel",
                world,
                [-0.028, 65.865, -26.263],
                vec!["<green>updated</green>".to_owned()],
                false,
            );
        }
        refresh_hud(&mut inst, p, Rank::Default, 0);
        let updated = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(decode_all::<AddEntity>(&updated, ProtocolVersion::LATEST).is_empty());
        let updated_text = inst
            .resource::<LobbyState>()
            .unwrap()
            .rendered_holograms
            .get(&p)
            .unwrap()
            .iter()
            .find(|h| h.id.0 == "sel")
            .unwrap()
            .text
            .clone();
        let mut expected = Vec::new();
        mc_proto::buf::put_nbt(&mut expected, Some(&updated_text.to_nbt(774)));
        assert!(updated.iter().any(|(kind, payload)| {
            *kind == PacketKind::PlayClientboundSetEntityData
                && set_entity_data_target(payload) == Some(sel_id)
                && set_entity_data_contains(payload, &expected)
        }));

        // Removing a hologram from the registry despawns it with RemoveEntities.
        let cmd_id = inst
            .resource::<LobbyState>()
            .unwrap()
            .rendered_holograms
            .get(&p)
            .unwrap()
            .iter()
            .find(|h| h.id.0 == "cmd")
            .unwrap()
            .entity_id;
        inst.resource_mut::<LobbyState>().unwrap().holograms.remove("cmd");
        refresh_hud(&mut inst, p, Rank::Default, 0);
        let removed = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let removes: Vec<RemoveEntities> = decode_all(&removed, ProtocolVersion::LATEST);
        assert!(removes.iter().any(|r| r.0.contains(&cmd_id)));

        // Clicking the spawned NPC body reaches `on_entity_interact` and runs its action.
        let npc_184 = inst
            .resource::<LobbyState>()
            .unwrap()
            .npc_entity_id("184")
            .unwrap();
        assert!(npc_entities.iter().any(|(id, _)| *id == npc_184));
        let mut click = hk::EntityInteract {
            player: p,
            entity_id: npc_184,
            attack: false,
            hand: 0,
            cancelled: false,
        };
        let menu_open = |inst: &Instance| {
            let state = inst.resource::<LobbyState>().unwrap();
            state.active_menus.contains_key(&p)
        };
        inst.fire(&mut click);
        assert!(click.cancelled, "NPC interaction must be handled");
        assert!(!menu_open(&inst), "out of reach");
        let state = inst.resource::<LobbyState>().unwrap();
        let npc = &state.npcs.all()[state.npc_entities[&npc_184]];
        let beside = [npc.x + 2.0, npc.y, npc.z];
        inst.teleport(p, beside, None);
        inst.fire(&mut click);
        assert!(menu_open(&inst), "NPC 184 opens the main menu");

        // Removing an NPC entry from D79 tracking despawns only that NPC on the next sync.
        let removed_npc = npc_entities
            .iter()
            .map(|(id, _)| *id)
            .find(|id| *id != npc_184)
            .unwrap();
        inst.resource_mut::<LobbyState>()
            .unwrap()
            .npc_entities
            .remove(&removed_npc);
        sync_visuals(&mut inst, p);
        let npc_removed = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let removes: Vec<RemoveEntities> = decode_all(&npc_removed, ProtocolVersion::LATEST);
        assert!(removes.iter().any(|r| r.0.contains(&removed_npc)));
    }

    #[test]
    fn lobby_leave_removes_spawned_visuals_and_clears_viewer_tracking() {
        let cfg = lobby_fixture();
        let state = lobby_test_state(&cfg);
        let mut inst = lobby_test_instance(&cfg, state);
        let p = Uuid::from_u128(302);
        let mut rx = attach_player(&mut inst, p, "LobbyLeaveViewer");
        let initial = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let adds: Vec<AddEntity> = decode_all(&initial, ProtocolVersion::LATEST);
        let spawned: HashSet<i32> = adds.iter().map(|a| a.id).collect();
        assert_eq!(spawned.len(), 13);

        inst.push_input(meteus_sim::InMsg::Disconnected { player: p });
        inst.drain();
        let leaving = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let removes: Vec<RemoveEntities> = decode_all(&leaving, ProtocolVersion::LATEST);
        let removed: HashSet<i32> = removes.iter().flat_map(|r| r.0.iter().copied()).collect();
        assert_eq!(
            removed, spawned,
            "leave must remove every spawned NPC and hologram"
        );

        let st = inst.resource::<LobbyState>().unwrap();
        assert!(st.visuals.viewers.is_empty(), "viewer visuals state dropped");
        assert!(st.visuals.unlisting.is_empty());
        assert!(!st.rendered_holograms.contains_key(&p));
    }

    #[test]
    fn lobby_legacy_clients_spawn_fake_player_npcs_and_clean_tab_entries() {
        let cfg = lobby_fixture();
        let state = lobby_test_state(&cfg);
        let mut inst = lobby_test_instance(&cfg, state);
        let p = Uuid::from_u128(303);
        let version = ProtocolVersion::V765;
        let mut rx = attach_player_version(&mut inst, p, "LegacyViewer", version);
        let initial = parse_play_packets(&mut rx, version);

        let (npc_entities, holo_ids) = {
            let st = inst.resource::<LobbyState>().unwrap();
            let mut npc_entities: Vec<(i32, Uuid)> = st
                .npc_entities
                .iter()
                .map(|(&eid, &idx)| (eid, npc_uuid(&st.npcs.all()[idx].id)))
                .collect();
            npc_entities.sort_by_key(|(eid, _)| *eid);
            let holo_ids: Vec<i32> = st
                .rendered_holograms
                .get(&p)
                .unwrap()
                .iter()
                .map(|h| h.entity_id)
                .collect();
            (npc_entities, holo_ids)
        };
        let adds: Vec<AddEntity> = decode_all(&initial, version);
        assert_eq!(adds.len(), npc_entities.len() + holo_ids.len());
        let player_type = inst.entity_type_id_for(p, "minecraft:player").unwrap();
        for (eid, uuid) in &npc_entities {
            let add = adds
                .iter()
                .find(|a| a.id == *eid)
                .expect("fake-player NPC spawned");
            assert_eq!(add.entity_type, player_type);
            assert_eq!(add.uuid, *uuid);
        }

        let updates: Vec<PlayerInfoUpdate> = decode_all(&initial, version);
        let listed: HashSet<Uuid> = updates
            .iter()
            .flat_map(|u| u.entries.iter())
            .filter_map(|e| e.profile.as_ref().map(|profile| profile.id))
            .collect();
        let npc_uuids: HashSet<Uuid> = npc_entities.iter().map(|(_, uuid)| *uuid).collect();
        assert!(npc_uuids.is_subset(&listed));

        assert_eq!(
            inst.resource::<LobbyState>().unwrap().visuals.unlisting.len(),
            npc_entities.len()
        );
        // Their names would hang over their heads without a team that hides them.
        let teams: Vec<mc_proto::packets::display::SetPlayerTeam> = decode_all(&initial, version);
        let nameless: HashSet<String> = teams
            .into_iter()
            .filter_map(|team| match team.action {
                mc_proto::packets::display::TeamAction::Add(params, members)
                    if params.nametag == mc_proto::packets::display::TeamRule::Never =>
                {
                    Some(members)
                }
                _ => None,
            })
            .flatten()
            .collect();
        for entry in updates.iter().flat_map(|u| &u.entries) {
            if let Some(profile) = entry.profile.as_ref().filter(|p| npc_uuids.contains(&p.id)) {
                assert!(nameless.contains(&profile.name), "{}", profile.name);
            }
        }

        for _ in 0..platform_ui::npc::UNLIST_DELAY_TICKS {
            inst.tick();
        }
        let later = parse_play_packets(&mut rx, version);
        let unlisted: HashSet<Uuid> = decode_all::<PlayerInfoRemove>(&later, version)
            .iter()
            .flat_map(|r| r.0.iter().copied())
            .collect();
        assert_eq!(unlisted, npc_uuids, "pending tab entries are removed");
        let st = inst.resource::<LobbyState>().unwrap();
        assert!(st.visuals.unlisting.is_empty(), "nothing is left to remove");
        assert!(
            !st.visuals.viewers.is_empty(),
            "NPC/hologram spawn state stays registered"
        );
    }

    /// The skins each NPC was sent with, by entity id, in the order of sending.
    fn sent_skins(
        pkts: &[(PacketKind, Vec<u8>)],
        version: ProtocolVersion,
        known: &[&str],
    ) -> HashMap<i32, Vec<Option<String>>> {
        let find = |payload: &[u8]| {
            known
                .iter()
                .find(|value| payload.windows(value.len()).any(|w| w == value.as_bytes()))
                .map(|value| (*value).to_owned())
        };
        let mut by_uuid: HashMap<Uuid, Option<String>> = HashMap::new();
        let mut out: HashMap<i32, Vec<Option<String>>> = HashMap::new();
        for pkt in pkts {
            let one = std::slice::from_ref(pkt);
            for update in decode_all::<PlayerInfoUpdate>(one, version) {
                for profile in update.entries.into_iter().filter_map(|e| e.profile) {
                    let skin = profile.properties.first().map(|p| p.value.clone());
                    by_uuid.insert(profile.id, skin);
                }
            }
            if version < ProtocolVersion::V773 {
                for add in decode_all::<AddEntity>(one, version) {
                    if let Some(skin) = by_uuid.get(&add.uuid) {
                        out.entry(add.id).or_default().push(skin.clone());
                    }
                }
            } else if pkt.0 == PacketKind::PlayClientboundSetEntityData
                && let Some(id) = set_entity_data_target(&pkt.1).filter(|id| *id >= NPC_ENTITY_BASE)
            {
                out.entry(id).or_default().push(find(&pkt.1));
            }
        }
        out
    }

    #[test]
    fn npcs_wear_the_six_skins_in_order_and_cosmetics_the_viewer_s_own() {
        use platform_ui::npc::SkinTexture;
        use platform_ui::skins::Skins;
        // `{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc"}}}`
        const NEW: &str = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjIn19fQ==";
        const OWN: &str = "the viewer's own textures";
        for (n, version) in [
            ProtocolVersion::V765,
            ProtocolVersion::V772,
            ProtocolVersion::LATEST,
        ]
        .into_iter()
        .enumerate()
        {
            let skins = Arc::new(Skins::default());
            let (mut inst, _) = hub_instance_with("lobby-1", NETWORK, |s| s.insert(skins.clone()));
            let cast: Vec<_> = (0..6).map(|i| skins.cast(i).map(|s| s.value.clone())).collect();
            assert_eq!(cast.iter().flatten().count(), 4, "two need a lookup");
            let mut known: Vec<&str> = cast.iter().flatten().map(String::as_str).collect();
            known.extend([OWN, NEW]);

            let p = Uuid::from_u128(0x5100 + n as u128);
            let mut rx = attach_with_skin(&mut inst, p, "Dressed", version, Some(OWN));
            let sent = sent_skins(&parse_play_packets(&mut rx, version), version, &known);
            for (i, skin) in cast.iter().enumerate() {
                assert_eq!(
                    sent[&(NPC_ENTITY_BASE + i as i32)],
                    std::slice::from_ref(skin),
                    "{version:?} NPC {i}"
                );
            }
            assert_eq!(sent[&(NPC_ENTITY_BASE + 6)], [Some(OWN.to_owned())]);

            // The skin of the fourth (uteus) arrives: that NPC alone appears again, with it.
            assert!(skins.put(
                "uteus",
                SkinTexture {
                    value: NEW.into(),
                    signature: Some("s".into())
                }
            ));
            for _ in 0..REFRESH_TICKS {
                inst.tick();
            }
            let pkts = parse_play_packets(&mut rx, version);
            let sent = sent_skins(&pkts, version, &known);
            let bodies = NPC_ENTITY_BASE..NPC_ENTITY_BASE + 7;
            let again: Vec<_> = sent.iter().filter(|(id, _)| bodies.contains(id)).collect();
            assert_eq!(again, [(&(NPC_ENTITY_BASE + 3), &vec![Some(NEW.to_owned())])]);
            let removed: Vec<RemoveEntities> = decode_all(&pkts, version);
            assert!(
                removed.iter().any(|r| r.0 == [NPC_ENTITY_BASE + 3]),
                "{version:?}"
            );

            // Offline there is no skin of one's own; the account of that name is looked up.
            let q = Uuid::from_u128(0x5200 + n as u128);
            let mut rx = attach_player_version(&mut inst, q, "Plain", version);
            let sent = sent_skins(&parse_play_packets(&mut rx, version), version, &known);
            assert_eq!(sent[&(NPC_ENTITY_BASE + 6)], [None]);
            assert_eq!(skins.take_wanted(), ["Plain"]);
        }
    }

    fn lobby_cosmetics(coins: i64) -> (Instance, Uuid, UnboundedReceiver<OutMsg>) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cfg = LobbyConfig::load_file(&root.join("content/lobby/lobby.json")).unwrap();
        let msgs = Arc::new(Messages::load_dir(&root.join("content/lang")).unwrap());
        let hub = Arc::new(Mutex::new(HubService::new(msgs.clone())));
        let p = Uuid::from_u128(701);
        let mut prof = PlayerProfile::new(p, "LobbyCosmetic");
        prof.coins = coins;
        {
            let mut h = hub.lock();
            h.cache_profile(prof);
            h.attach(p, "LobbyCosmetic", "lobby-1");
        }
        let mut state = LobbyState::new(cfg.clone(), msgs, Some(hub));
        state.cosmetics =
            Some(CosmeticCatalog::load_file(&root.join("content/cosmetics.json")).expect("load cosmetics"));
        let mut inst = lobby_test_instance(&cfg, state);
        let mut rx = attach_player(&mut inst, p, "LobbyCosmetic");
        let _ = drain(&mut rx);
        (inst, p, rx)
    }

    fn lobby_click(inst: &mut Instance, p: Uuid, slot: usize) -> bool {
        let (cid, _) = inst
            .resource::<LobbyState>()
            .unwrap()
            .active_menus
            .get(&p)
            .copied()
            .expect("active lobby menu");
        let mut ev = hk::InventoryClick {
            player: p,
            container: cid,
            slot: slot as i16,
            button: 0,
            click: ClickType::Pickup,
            cancelled: false,
        };
        inst.fire(&mut ev);
        ev.cancelled
    }

    fn lobby_chat(pkts: &[(PacketKind, Vec<u8>)]) -> String {
        decode_all::<SystemChat>(pkts, ProtocolVersion::LATEST)
            .iter()
            .map(|c| mc_text::tag_to_json(&c.content))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn lobby_sounds(pkts: &[(PacketKind, Vec<u8>)]) -> Vec<(f32, f32)> {
        decode_all::<Sound>(pkts, ProtocolVersion::LATEST)
            .iter()
            .map(|s| (s.volume, s.pitch))
            .collect()
    }

    fn has_sound(events: &[(f32, f32)], volume: f32, pitch: f32) -> bool {
        events
            .iter()
            .any(|&(v, pi)| (v - volume).abs() < 1e-4 && (pi - pitch).abs() < 1e-4)
    }

    fn lobby_cosmetic_slot(catalog: &CosmeticCatalog, category: CosmeticCategory, id: &str) -> usize {
        let idx = catalog
            .of(category)
            .iter()
            .position(|c| c.id == id)
            .unwrap_or_else(|| panic!("`{id}` missing from {}", category.key()));
        assert!(idx < PAGE_SLOTS.len(), "test cosmetic must sit on page 0");
        PAGE_SLOTS[idx]
    }

    #[test]
    fn lobby_menu_slot_14_and_cosmetics_command_open_the_category_selector() {
        let (mut inst, p, _rx) = lobby_cosmetics(500);
        inst.execute_command(p, "menu");
        assert_eq!(
            inst.resource::<LobbyState>().unwrap().active_menus[&p].1,
            LobbyMenuKind::Main
        );

        // Slot 14 of the lobby main menu opens the shared 4-row category selector.
        assert!(lobby_click(&mut inst, p, 14));
        {
            let state = inst.resource::<LobbyState>().unwrap();
            assert_eq!(state.active_menus[&p].1, LobbyMenuKind::CosmeticsCategories);
            assert_eq!(
                state.last_opened_menu.get(&p).map(String::as_str),
                Some("cosmetics")
            );
        }
        let items = inst.menu_items(p).expect("category selector open").to_vec();
        assert_eq!(items.len(), usize::from(CATEGORY_ROWS) * 9);
        for &slot in &CATEGORY_SLOTS {
            assert!(!items[slot].is_empty(), "category slot {slot} is filled");
        }
        assert_eq!(
            inst.item_table().info(items[SLOT_CATEGORY_CLOSE].item).name,
            "minecraft:barrier"
        );

        // The close button tears the selector down again.
        assert!(lobby_click(&mut inst, p, SLOT_CATEGORY_CLOSE));
        assert!(inst.menu_id(p).is_none());
        assert!(
            !inst
                .resource::<LobbyState>()
                .unwrap()
                .active_menus
                .contains_key(&p),
            "closing clears the active menu"
        );

        // `/cosmetics` and the Korean alias open the same selector.
        for command in ["cosmetics", "치장"] {
            inst.execute_command(p, command);
            {
                let state = inst.resource::<LobbyState>().unwrap();
                assert_eq!(
                    state.active_menus[&p].1,
                    LobbyMenuKind::CosmeticsCategories,
                    "{command}"
                );
            }
            assert_eq!(inst.menu_items(p).map(|m| m.len()), Some(36), "{command}");
        }
    }

    #[test]
    fn lobby_cosmetic_menu_buys_equips_and_unequips_without_database() {
        let (mut inst, p, mut rx) = lobby_cosmetics(500);
        let catalog = inst.resource::<LobbyState>().unwrap().cosmetics.clone().unwrap();
        let def = catalog.get("trail_hearts").expect("trail_hearts").clone();
        assert_eq!(def.discounted_price(Rank::Default), 100);
        let slot = lobby_cosmetic_slot(&catalog, CosmeticCategory::Trail, &def.id);

        inst.execute_command(p, "cosmetics");
        assert!(lobby_click(&mut inst, p, CATEGORY_SLOTS[0]));
        {
            let state = inst.resource::<LobbyState>().unwrap();
            assert_eq!(
                state.active_menus[&p].1,
                LobbyMenuKind::CosmeticsCategory(CosmeticCategory::Trail, 0)
            );
        }
        let items = inst.menu_items(p).expect("category page open").to_vec();
        assert_eq!(items.len(), 54);
        assert_eq!(
            inst.item_table().info(items[SLOT_BACK_CATEGORIES].item).name,
            "minecraft:arrow"
        );
        assert_eq!(
            inst.item_table().info(items[SLOT_COINS].item).name,
            "minecraft:gold_nugget"
        );
        assert_eq!(
            inst.item_table().info(items[SLOT_CLOSE].item).name,
            "minecraft:barrier"
        );
        let Some(Comp::ItemName(coin_label)) = items[SLOT_COINS].get(CompKind::ItemName) else {
            panic!("coin display item name");
        };
        assert!(coin_label.plain().contains("500"), "{}", coin_label.plain());
        let Some(Comp::ItemName(entry_label)) = items[slot].get(CompKind::ItemName) else {
            panic!("cosmetic entry item name");
        };
        assert!(entry_label.plain().contains(&def.name), "{}", entry_label.plain());

        // A single click buys, charges, equips, and reopens the page with the new state.
        let _ = drain(&mut rx);
        assert!(lobby_click(&mut inst, p, slot));
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        {
            let hub = inst.resource::<LobbyState>().unwrap().hub.clone().expect("hub");
            let h = hub.lock();
            let profile = h.profile(p).expect("profile");
            assert_eq!(profile.coins, 400);
            assert!(profile.owned_cosmetics.contains(&def.id));
            assert_eq!(
                profile.equipped_cosmetics.get("trail").map(String::as_str),
                Some(def.id.as_str())
            );
        }
        let chat = lobby_chat(&pkts);
        assert!(chat.contains(&def.name), "{chat}");
        assert!(chat.contains("구매하고 장착했습니다"), "{chat}");
        let events = lobby_sounds(&pkts);
        assert!(
            has_sound(&events, 0.9, 1.5),
            "purchase plays the success sound: {events:?}"
        );
        {
            let state = inst.resource::<LobbyState>().unwrap();
            assert_eq!(
                state.active_menus[&p].1,
                LobbyMenuKind::CosmeticsCategory(CosmeticCategory::Trail, 0)
            );
        }
        let items = inst.menu_items(p).expect("page reopened").to_vec();
        let Some(Comp::ItemName(label)) = items[slot].get(CompKind::ItemName) else {
            panic!("cosmetic entry item name");
        };
        assert!(label.plain().contains("장착중"), "{}", label.plain());
        let Some(Comp::ItemName(coin_label)) = items[SLOT_COINS].get(CompKind::ItemName) else {
            panic!("coin display item name");
        };
        assert!(coin_label.plain().contains("400"), "{}", coin_label.plain());
        assert!(matches!(
            items[slot].get(CompKind::GlintOverride),
            Some(Comp::GlintOverride(true))
        ));

        // Second click unequips without touching coins or ownership.
        let _ = drain(&mut rx);
        assert!(lobby_click(&mut inst, p, slot));
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        {
            let hub = inst.resource::<LobbyState>().unwrap().hub.clone().expect("hub");
            let h = hub.lock();
            let profile = h.profile(p).expect("profile");
            assert_eq!(profile.coins, 400);
            assert!(profile.owned_cosmetics.contains(&def.id));
            assert!(!profile.equipped_cosmetics.contains_key("trail"));
        }
        assert!(
            lobby_chat(&pkts).contains("해제했습니다"),
            "{:?}",
            lobby_chat(&pkts)
        );
        assert!(has_sound(&lobby_sounds(&pkts), 0.7, 1.0));
        let items = inst.menu_items(p).expect("page reopened").to_vec();
        let Some(Comp::ItemName(label)) = items[slot].get(CompKind::ItemName) else {
            panic!("cosmetic entry item name");
        };
        assert!(label.plain().contains("보유중"), "{}", label.plain());
        assert!(!matches!(
            items[slot].get(CompKind::GlintOverride),
            Some(Comp::GlintOverride(true))
        ));

        // Third click equips the owned cosmetic again for free.
        let _ = drain(&mut rx);
        assert!(lobby_click(&mut inst, p, slot));
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        {
            let hub = inst.resource::<LobbyState>().unwrap().hub.clone().expect("hub");
            let h = hub.lock();
            let profile = h.profile(p).expect("profile");
            assert_eq!(profile.coins, 400, "an owned cosmetic is never charged twice");
            assert_eq!(
                profile.equipped_cosmetics.get("trail").map(String::as_str),
                Some(def.id.as_str())
            );
        }
        assert!(
            lobby_chat(&pkts).contains("장착했습니다"),
            "{:?}",
            lobby_chat(&pkts)
        );
        assert!(has_sound(&lobby_sounds(&pkts), 0.7, 1.0));
    }

    #[test]
    fn lobby_cosmetic_click_reports_insufficient_coins_without_charging() {
        let (mut inst, p, mut rx) = lobby_cosmetics(50);
        let catalog = inst.resource::<LobbyState>().unwrap().cosmetics.clone().unwrap();
        let def = catalog.get("trail_hearts").expect("trail_hearts").clone();
        let price = def.discounted_price(Rank::Default);
        let slot = lobby_cosmetic_slot(&catalog, CosmeticCategory::Trail, &def.id);

        inst.execute_command(p, "cosmetics");
        assert!(lobby_click(&mut inst, p, CATEGORY_SLOTS[0]));
        let menu_before = inst.menu_id(p);
        let _ = drain(&mut rx);
        assert!(lobby_click(&mut inst, p, slot));
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let profile = {
            let hub = inst.resource::<LobbyState>().unwrap().hub.clone().expect("hub");
            let h = hub.lock();
            h.profile(p).expect("profile").clone()
        };
        assert_eq!(profile.coins, 50);
        assert!(!profile.owned_cosmetics.contains(&def.id));
        assert!(!profile.equipped_cosmetics.contains_key("trail"));
        assert_eq!(
            inst.menu_id(p),
            menu_before,
            "a failed purchase keeps the page open"
        );
        let chat = lobby_chat(&pkts);
        assert!(chat.contains("코인이 부족"), "{chat}");
        assert!(chat.contains(&price.to_string()), "{chat}");
        let events = lobby_sounds(&pkts);
        assert!(
            has_sound(&events, 0.8, 1.0),
            "denied purchase plays the deny sound: {events:?}"
        );
    }

    #[test]
    fn lobby_cosmetics_degrade_gracefully_without_catalog_or_hub() {
        // Catalog missing: `/cosmetics` and the main-menu slot stay inert without panicking.
        let (mut inst, p, mut rx) = lobby_cosmetics(500);
        inst.resource_mut::<LobbyState>().unwrap().cosmetics = None;
        let _ = drain(&mut rx);
        inst.execute_command(p, "cosmetics");
        assert!(inst.menu_id(p).is_none(), "no catalog means no cosmetic menu");
        inst.execute_command(p, "menu");
        assert!(lobby_click(&mut inst, p, 14));
        assert_eq!(
            inst.resource::<LobbyState>().unwrap().active_menus[&p].1,
            LobbyMenuKind::Main,
            "the main menu stays open when cosmetics are unavailable"
        );

        // Hub missing (even with a catalog): the click resolves to storage-unavailable.
        let (mut inst, p, mut rx) = lobby_cosmetics(500);
        inst.resource_mut::<LobbyState>().unwrap().hub = None;
        let _ = drain(&mut rx);
        handle_cosmetic_click(&mut inst, p, CosmeticCategory::Trail, 0, "trail_hearts");
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let chat = lobby_chat(&pkts);
        assert!(chat.contains("데이터 저장소"), "{chat}");
    }

    // ------------------------------------------------------------ Parkour / ranking

    use meteus_hub::ranking::{
        ENTRY_SLOTS as RANK_ENTRIES, RankingUi, SLOT_CLOSE as RANK_CLOSE, SLOT_FIND as RANK_FIND,
        SLOT_FOUND as RANK_FOUND, SLOT_HEADER as RANK_HEADER, SLOT_MINE as RANK_MINE, SLOT_NEXT as RANK_NEXT,
        SLOT_PREV as RANK_PREV,
    };
    use platform_ui::parkour::{
        EndlessArea, EndlessConfig, EndlessFallPoint, EndlessPalette, ParkourCourse, ParkourPoint,
        format_seconds,
    };

    /// Plain text of the chat components in `pkts`: every `"text"` string of `lobby_chat`'s JSON
    /// concatenated in order.
    fn plain_chat(pkts: &[(PacketKind, Vec<u8>)]) -> String {
        let json = lobby_chat(pkts);
        let mut out = String::new();
        let mut rest = json.as_str();
        while let Some(at) = rest.find("\"text\":\"") {
            rest = &rest[at + "\"text\":\"".len()..];
            let mut chars = rest.chars();
            loop {
                match chars.next() {
                    Some('\\') => match chars.next() {
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some(c) => out.push(c),
                        None => break,
                    },
                    Some('"') | None => break,
                    Some(c) => out.push(c),
                }
            }
            rest = chars.as_str();
        }
        out
    }

    fn block_name_at(inst: &Instance, pos: [i32; 3]) -> String {
        inst.block_table()
            .block_of(inst.block(BlockPos::new(pos[0], pos[1], pos[2])))
            .name
            .clone()
    }

    fn item_name_plain(stack: &ItemStack) -> String {
        match stack.get(CompKind::ItemName) {
            Some(Comp::ItemName(name)) => name.plain(),
            _ => String::new(),
        }
    }

    fn parkour_move(inst: &mut Instance, player: Uuid, from: [i32; 3], to: [i32; 3]) {
        let mut ev = PlayerMove {
            player,
            from: [from[0] as f64 + 0.5, from[1] as f64, from[2] as f64 + 0.5],
            to: [to[0] as f64 + 0.5, to[1] as f64, to[2] as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut ev);
    }

    fn parkour_interact(inst: &mut Instance, player: Uuid) -> bool {
        let mut ev = Interact {
            player,
            action: InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        ev.cancelled
    }

    fn parkour_click(inst: &mut Instance, player: Uuid, container: i32, slot: usize) -> bool {
        let mut ev = hk::InventoryClick {
            player,
            container,
            slot: slot as i16,
            button: 0,
            click: ClickType::Pickup,
            cancelled: false,
        };
        inst.fire(&mut ev);
        ev.cancelled
    }

    /// The lobby wiring of `init_default`, pinned to the workspace `content` directory.
    fn lobby_parkour_init(inst: &mut Instance) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let mut state = LobbyState::load_from_content_dir(&dir, inst.service::<Mutex<HubService>>())
            .expect("load lobby state");
        let world = state.config.world.clone();
        let rt = parkour::ParkourRuntime::load(&dir, &world).expect("load parkour content");
        rt.service
            .decorate_world(&world, &mut state.holograms, &state.messages);
        inst.insert_resource(rt);
        inst.insert_resource(state);
    }

    fn lobby_parkour_instance(
        players: &[(Uuid, &str)],
    ) -> (Instance, Arc<Mutex<HubService>>, Uuid, UnboundedReceiver<OutMsg>) {
        let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let msgs = Arc::new(Messages::load_dir(&content.join("lang")).unwrap());
        let mut hub = HubService::new(msgs);
        hub.progress = meteus_hub::progress::ProgressStore::load(&content);
        for &(uuid, name) in players {
            let mut profile = PlayerProfile::new(uuid, name);
            profile.is_first_join = false;
            hub.cache_profile(profile);
        }
        let hub = Arc::new(Mutex::new(hub));
        let mut services = meteus_sim::Services::default();
        services.insert::<Mutex<HubService>>(hub.clone());
        services.install(meteus_hub::runtime::install);
        let cfg = LobbyConfig::load_file(&content.join("lobby/lobby.json")).unwrap();
        let tpl = Arc::new(mc_world::chunk::Template {
            name: "unit-lobby-parkour".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=1)
                    .flat_map(|x| {
                        (-1..=1).map(move |z| {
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
        let setup = Setup {
            profile: SimProfile::lobby(),
            install,
            init: lobby_parkour_init,
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let mut inst = Instance::new_with_services(
            sim_ctx(),
            "lobby-1",
            tpl,
            ([cfg.spawn.x, cfg.spawn.y, cfg.spawn.z], cfg.spawn.yaw),
            &setup,
            Arc::new(services),
        );
        let (p, name) = players[0];
        let rx = attach_player(&mut inst, p, name);
        (inst, hub, p, rx)
    }

    fn synthetic_course() -> ParkourCourse {
        ParkourCourse {
            id: "hub".into(),
            name: "테스트 코스".into(),
            world: "lobby2".into(),
            start: ParkourPoint {
                x: 4,
                y: 64,
                z: 4,
                yaw: 0.0,
                pitch: 0.0,
            },
            end: ParkourPoint {
                x: 20,
                y: 66,
                z: 20,
                yaw: 0.0,
                pitch: 0.0,
            },
            restart: ParkourPoint {
                x: 4,
                y: 64,
                z: 4,
                yaw: 10.0,
                pitch: 5.0,
            },
            checkpoints: vec![
                ParkourPoint {
                    x: 8,
                    y: 64,
                    z: 8,
                    yaw: 0.0,
                    pitch: 0.0,
                },
                ParkourPoint {
                    x: 12,
                    y: 65,
                    z: 12,
                    yaw: 0.0,
                    pitch: 0.0,
                },
                ParkourPoint {
                    x: 16,
                    y: 66,
                    z: 16,
                    yaw: 0.0,
                    pitch: 0.0,
                },
            ],
        }
    }

    fn synthetic_endless() -> EndlessConfig {
        let mut jumps = HashMap::new();
        jumps.insert("easy".to_owned(), [2, 2]);
        EndlessConfig {
            areas: vec![EndlessArea {
                id: "lobby".into(),
                name: "로비".into(),
                world: "lobby2".into(),
                difficulty: "easy".into(),
                max: 10,
                from: [2, 62, 2],
                to: [18, 72, 18],
                fall: EndlessFallPoint {
                    x: 0.0,
                    y: 64.0,
                    z: 0.0,
                    yaw: 0.0,
                    pitch: 0.0,
                },
            }],
            balanced_start: HashMap::new(),
            jumps,
            palette: vec![
                EndlessPalette {
                    id: "mossy_cobblestone".into(),
                    blocks: vec!["MOSSY_COBBLESTONE".into()],
                },
                EndlessPalette {
                    id: "nether_brick".into(),
                    blocks: vec!["NETHER_BRICK".into()],
                },
            ],
            reward_every: 10,
            kick_time: 60,
            jumps_ahead: 1,
            jump_sound: "entity.chicken.egg".into(),
            particle: "CLOUD".into(),
            particle_count: 5,
        }
    }

    #[test]
    fn lobby_parkour_course_starts_checks_falls_and_records_best() {
        let p = Uuid::from_u128(911);
        let (mut inst, hub, _, mut rx) = lobby_parkour_instance(&[(p, "Runner")]);
        let _ = drain(&mut rx);
        inst.resource_mut::<parkour::ParkourRuntime>()
            .expect("parkour runtime")
            .service
            .courses = vec![synthetic_course()];
        let plate = inst
            .block_table()
            .state("minecraft:light_weighted_pressure_plate", &[])
            .expect("pressure plate");
        for [x, y, z] in [[4, 64, 4], [8, 64, 8], [12, 65, 12], [16, 66, 16], [20, 66, 20]] {
            inst.place(BlockPos::new(x, y, z), plate);
        }

        // Stepping onto the start plate begins the run and swaps in the parkour items.
        parkour_move(&mut inst, p, [0, 64, 0], [4, 64, 4]);
        {
            let rt = inst.resource::<parkour::ParkourRuntime>().unwrap();
            assert_eq!(rt.runs[&p].course_id, "hub");
            assert_eq!(rt.runs[&p].checkpoint, 0);
        }
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[parkour::SLOT_CHECKPOINT].item)
                .name,
            "minecraft:light_weighted_pressure_plate"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[parkour::SLOT_RESET].item)
                .name,
            "minecraft:oak_door"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[parkour::SLOT_QUIT].item)
                .name,
            "minecraft:red_bed"
        );
        assert!(!inst.allow_flight(p));
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let chat = plain_chat(&pkts);
        assert!(chat.contains("테스트 코스"), "{chat}");
        assert!(chat.contains("파쿠르를 시작했습니다"), "{chat}");
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.9, 1.5), "{sounds:?}");

        // Skipping ahead to checkpoint 2 is refused.
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [4, 64, 4], [12, 65, 12]);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("체크포인트는 순서대로 밟아야 합니다"),
            "{}",
            plain_chat(&pkts)
        );
        assert_eq!(
            inst.resource::<parkour::ParkourRuntime>().unwrap().runs[&p].checkpoint,
            0
        );

        // Checkpoint 1.
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [4, 64, 4], [8, 64, 8]);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let chat = plain_chat(&pkts);
        assert!(chat.contains("#1") && chat.contains("도달"), "{chat}");
        assert_eq!(
            inst.resource::<parkour::ParkourRuntime>().unwrap().runs[&p].checkpoint,
            1
        );
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.9, 1.5), "{sounds:?}");

        // Falling more than three blocks below the checkpoint sends the player back to it.
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [8, 64, 8], [8, 60, 8]);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("마지막 체크포인트로 돌아갑니다"),
            "{}",
            plain_chat(&pkts)
        );
        let pos = inst.position(p).unwrap();
        assert!(
            (pos[0] - 8.5).abs() < 1e-6 && (pos[1] - 64.0).abs() < 1e-6 && (pos[2] - 8.5).abs() < 1e-6,
            "{pos:?}"
        );
        assert_eq!(
            inst.resource::<parkour::ParkourRuntime>().unwrap().runs[&p].checkpoint,
            1
        );

        // Reaching the end before every checkpoint fails the run and restores the lobby hotbar.
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [8, 64, 8], [20, 66, 20]);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("체크포인트를 모두 거치지 않아 파쿠르에 실패했습니다"),
            "{}",
            plain_chat(&pkts)
        );
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.8, 1.0), "{sounds:?}");
        assert!(
            !inst
                .resource::<parkour::ParkourRuntime>()
                .unwrap()
                .runs
                .contains_key(&p)
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[SLOT_GAMES].item)
                .name,
            "minecraft:nether_star"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[SLOT_HIDER].item)
                .name,
            "minecraft:lime_dye"
        );

        // A complete run records the best time on the hub board (`parkour:hub`).
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [8, 64, 8], [4, 64, 4]);
        assert!(
            inst.resource::<parkour::ParkourRuntime>()
                .unwrap()
                .runs
                .contains_key(&p)
        );
        parkour_move(&mut inst, p, [4, 64, 4], [8, 64, 8]);
        parkour_move(&mut inst, p, [8, 64, 8], [12, 65, 12]);
        parkour_move(&mut inst, p, [12, 65, 12], [16, 66, 16]);
        assert_eq!(
            inst.resource::<parkour::ParkourRuntime>().unwrap().runs[&p].checkpoint,
            3
        );
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [16, 66, 16], [20, 66, 20]);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let chat = plain_chat(&pkts);
        assert!(chat.contains("처음 완주했습니다"), "{chat}");
        assert!(chat.contains("테스트 코스"), "{chat}");
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.9, 1.0), "{sounds:?}");
        assert!(
            !inst
                .resource::<parkour::ParkourRuntime>()
                .unwrap()
                .runs
                .contains_key(&p)
        );
        let best = hub.lock().parkour_best(p, "hub").expect("best recorded");
        assert!(best >= 1);
        {
            let h = hub.lock();
            let boards = h.leaderboard_by_game("parkour");
            let board = boards.iter().find(|b| b.id == "parkour:hub").expect("hub board");
            let rows = h.leaderboard_rows(board, 10);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].player_name, "Runner");
            assert_eq!(rows[0].value, best as f64);
            assert_eq!(
                h.leaderboard_line(board, &rows[0]).plain(),
                format!(" 1. Runner {}초", format_seconds(best))
            );
        }

        // Flying during a rerun fails the course.
        let _ = drain(&mut rx);
        parkour_move(&mut inst, p, [8, 64, 8], [4, 64, 4]);
        assert!(
            inst.resource::<parkour::ParkourRuntime>()
                .unwrap()
                .runs
                .contains_key(&p)
        );
        let _ = drain(&mut rx);
        let mut flight = ToggleFlight {
            player: p,
            flying: true,
            cancelled: false,
        };
        inst.fire(&mut flight);
        assert!(flight.cancelled);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("파쿠르 중에는 비행할 수 없습니다"),
            "{}",
            plain_chat(&pkts)
        );
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.8, 1.0), "{sounds:?}");
        assert!(
            !inst
                .resource::<parkour::ParkourRuntime>()
                .unwrap()
                .runs
                .contains_key(&p)
        );
    }

    #[test]
    fn lobby_endless_parkour_blocks_menu_jump_and_quit() {
        let p = Uuid::from_u128(912);
        let (mut inst, hub, _, mut rx) = lobby_parkour_instance(&[(p, "Jumper")]);
        let _ = drain(&mut rx);
        {
            let rt = inst.resource_mut::<parkour::ParkourRuntime>().unwrap();
            rt.service.courses.clear();
            rt.service.endless = Some(synthetic_endless());
        }

        inst.execute_command(p, "parkour endless");
        let run = inst
            .resource::<parkour::ParkourRuntime>()
            .unwrap()
            .endless
            .get(&p)
            .cloned()
            .expect("endless run started");
        assert_eq!(run.area_id, "lobby");
        assert_eq!(run.score, 0);
        assert_eq!(run.jumps.len(), 3, "first block + jumps_ahead(1) picks");
        assert_eq!(run.palette, None);
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[parkour::SLOT_ENDLESS_BLOCKS].item)
                .name,
            "minecraft:chest"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[parkour::SLOT_ENDLESS_QUIT].item)
                .name,
            "minecraft:red_bed"
        );
        let first = run.jumps[0];
        let pos = inst.position(p).unwrap();
        assert!(
            (pos[0] - (first[0] as f64 + 0.5)).abs() < 1e-6
                && (pos[1] - (first[1] as f64 + 1.1)).abs() < 1e-6
                && (pos[2] - (first[2] as f64 + 0.5)).abs() < 1e-6,
            "{pos:?} vs {first:?}"
        );
        assert_ne!(block_name_at(&inst, first), "minecraft:air");
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("무한 파쿠르 시작"),
            "{}",
            plain_chat(&pkts)
        );

        // The block selector item opens the 3-row palette menu; picking an entry applies it.
        if let Some(inv) = inst.inventory_mut(p) {
            inv.selected = parkour::SLOT_ENDLESS_BLOCKS;
        }
        assert!(parkour_interact(&mut inst, p));
        let items = inst.menu_items(p).expect("blocks menu").to_vec();
        assert_eq!(items.len(), 27);
        assert_eq!(item_name_plain(&items[0]), "무작위");
        assert_eq!(item_name_plain(&items[1]), "이끼 낀 조약돌");
        assert_eq!(item_name_plain(&items[2]), "네더 벽돌");
        assert_eq!(
            inst.item_table()
                .info(items[parkour::SLOT_BLOCKS_CLOSE].item)
                .name,
            "minecraft:barrier"
        );
        let cid = inst.menu_id(p).expect("blocks container");
        let _ = drain(&mut rx);
        assert!(parkour_click(&mut inst, p, cid, 1));
        assert!(inst.menu_id(p).is_none(), "the blocks menu closes on choose");
        {
            let rt = inst.resource::<parkour::ParkourRuntime>().unwrap();
            assert_eq!(
                rt.chosen_palette.get(&p).map(String::as_str),
                Some("mossy_cobblestone")
            );
            assert_eq!(rt.endless[&p].palette.as_deref(), Some("mossy_cobblestone"));
        }
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("블록을 바꿨습니다"),
            "{}",
            plain_chat(&pkts)
        );

        // After the 5-tick teleport grace, moving onto the next block scores a jump.
        for _ in 0..6 {
            inst.tick();
        }
        let _ = drain(&mut rx);
        let goal = inst.resource::<parkour::ParkourRuntime>().unwrap().endless[&p].jumps[1];
        let from = inst.position(p).unwrap();
        let mut jump = PlayerMove {
            player: p,
            from,
            to: [goal[0] as f64 + 0.5, goal[1] as f64 + 1.0, goal[2] as f64 + 0.5],
            cancelled: false,
        };
        inst.fire(&mut jump);
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        assert!(
            plain_chat(&pkts).contains("첫 점프 성공"),
            "{}",
            plain_chat(&pkts)
        );
        let run = inst
            .resource::<parkour::ParkourRuntime>()
            .unwrap()
            .endless
            .get(&p)
            .cloned()
            .expect("endless run continues");
        assert_eq!(run.score, 1);
        assert_eq!(run.jumps.len(), 3);
        let placed = run.jumps[2];
        assert_eq!(
            block_name_at(&inst, placed),
            "minecraft:mossy_cobblestone",
            "the chosen palette is used for the new jump block"
        );

        // The quit item ends the run: blocks are removed, the score is stored, the inventory is
        // restored and the player returns to the area's fall point.
        if let Some(inv) = inst.inventory_mut(p) {
            inv.selected = parkour::SLOT_ENDLESS_QUIT;
        }
        let _ = drain(&mut rx);
        assert!(parkour_interact(&mut inst, p));
        assert!(
            !inst
                .resource::<parkour::ParkourRuntime>()
                .unwrap()
                .endless
                .contains_key(&p)
        );
        let pkts = parse_play_packets(&mut rx, ProtocolVersion::LATEST);
        let chat = plain_chat(&pkts);
        assert!(chat.contains("떨어졌습니다!"), "{chat}");
        assert!(chat.contains("점수: 1"), "{chat}");
        let sounds = lobby_sounds(&pkts);
        assert!(has_sound(&sounds, 0.9, 1.5), "{sounds:?}");
        for b in [first, run.jumps[0], run.jumps[1], run.jumps[2]] {
            assert_eq!(block_name_at(&inst, b), "minecraft:air", "{b:?}");
        }
        let pos = inst.position(p).unwrap();
        assert!(
            (pos[0] - 0.5).abs() < 1e-6 && (pos[1] - 64.0).abs() < 1e-6 && (pos[2] - 0.5).abs() < 1e-6,
            "{pos:?}"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[SLOT_HIDER].item)
                .name,
            "minecraft:lime_dye"
        );
        assert_eq!(
            inst.item_table()
                .info(inst.inventory(p).unwrap().items[SLOT_GAMES].item)
                .name,
            "minecraft:nether_star"
        );
        let h = hub.lock();
        assert_eq!(h.endless_best(p), 1);
        assert_eq!(h.endless_server_best(), 1);
        let boards = h.leaderboard_by_game("parkour");
        let board = boards
            .iter()
            .find(|b| b.id == "parkour:endless")
            .expect("endless board");
        let rows = h.leaderboard_rows(board, 10);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].player_name, "Jumper");
        assert_eq!(rows[0].value, 1.0);
        assert_eq!(h.leaderboard_line(board, &rows[0]).plain(), " 1. Jumper 1점");
    }

    #[test]
    fn lobby_ranking_and_parkour_leaderboard_commands_open_menus() {
        let viewer = Uuid::from_u128(913);
        let ranker = Uuid::from_u128(914);
        let (mut inst, hub, _, mut rx) = lobby_parkour_instance(&[(viewer, "Viewer"), (ranker, "Ranker")]);
        let _ = drain(&mut rx);
        hub.lock().parkour_submit(ranker, "hub", 12_345);
        let _ = drain(&mut rx);

        // `/parkour leaderboard` opens the parkour boards (5 boards, hub first).
        inst.execute_command(viewer, "parkour leaderboard");
        let items = inst.menu_items(viewer).expect("parkour leaderboard").to_vec();
        assert_eq!(items.len(), 54);
        assert_eq!(item_name_plain(&items[RANK_HEADER]), "로비 파쿠르 기록 (1/5)");
        assert_eq!(item_name_plain(&items[RANK_ENTRIES[0]]), " 1. Ranker 12.345초");
        assert_eq!(item_name_plain(&items[RANK_MINE]), "내 순위: 기록 없음");
        assert!(item_name_plain(&items[RANK_PREV]).contains("무한 파쿠르 최고 점수"));
        assert!(item_name_plain(&items[RANK_NEXT]).contains("빌드 배틀 파쿠르 기록"));
        assert_eq!(
            inst.item_table().info(items[RANK_FIND].item).name,
            "minecraft:compass"
        );
        assert_eq!(
            inst.item_table().info(items[RANK_CLOSE].item).name,
            "minecraft:barrier"
        );

        // Next / prev wrap around the board list.
        let cid = inst.menu_id(viewer).expect("ranking container");
        assert!(parkour_click(&mut inst, viewer, cid, RANK_NEXT));
        let items = inst.menu_items(viewer).expect("next board").to_vec();
        assert_eq!(
            item_name_plain(&items[RANK_HEADER]),
            "빌드 배틀 파쿠르 기록 (2/5)"
        );
        let cid = inst.menu_id(viewer).unwrap();
        assert!(parkour_click(&mut inst, viewer, cid, RANK_PREV));
        let items = inst.menu_items(viewer).expect("prev board").to_vec();
        assert_eq!(item_name_plain(&items[RANK_HEADER]), "로비 파쿠르 기록 (1/5)");

        // Find opens the anvil input; the renamed text searches the board by player name.
        let cid = inst.menu_id(viewer).unwrap();
        assert!(parkour_click(&mut inst, viewer, cid, RANK_FIND));
        let anvil = inst.menu_id(viewer).expect("search anvil input");
        assert_ne!(anvil, cid);
        let mut rename = AnvilRename {
            player: viewer,
            container: anvil,
            name: " ranker ".into(),
        };
        inst.fire(&mut rename);
        let items = inst.menu_items(viewer).expect("search result").to_vec();
        let found = item_name_plain(&items[RANK_FOUND]);
        assert!(
            found.contains("검색:") && found.contains("Ranker") && found.contains("12.345초"),
            "{found}"
        );
        assert_eq!(item_name_plain(&items[RANK_HEADER]), "로비 파쿠르 기록 (1/5)");

        // Close tears the screen and its view state down.
        let cid = inst.menu_id(viewer).unwrap();
        assert!(parkour_click(&mut inst, viewer, cid, RANK_CLOSE));
        assert!(inst.menu_id(viewer).is_none());
        assert_eq!(
            inst.resource::<RankingUi>()
                .and_then(|ui| ui.container_of(viewer)),
            None
        );

        // `/ranking` lists every configured board (41) plus the 5 parkour boards; the lobby has
        // no home game, so the first configured board comes first.
        inst.execute_command(viewer, "ranking");
        let items = inst.menu_items(viewer).expect("ranking menu").to_vec();
        assert_eq!(items.len(), 54);
        assert_eq!(item_name_plain(&items[RANK_HEADER]), "PvP SWORD (1/46)");
    }

    /// The named instance as a server boots it, next to the other instances of the network.
    fn hub_instance(name: &str, network: &[&str]) -> (Instance, Arc<Mutex<HubService>>) {
        hub_instance_with(name, network, |_| {})
    }

    fn hub_instance_with(
        name: &str,
        network: &[&str],
        prepare: impl FnOnce(&mut meteus_sim::Services),
    ) -> (Instance, Arc<Mutex<HubService>>) {
        let messages =
            Messages::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang"))
                .unwrap();
        let hub = meteus_hub::runtime::build(Arc::new(messages), network.iter().copied());
        let mut services = meteus_sim::Services::default();
        services.insert(hub.clone());
        prepare(&mut services);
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

    const NETWORK: &[&str] = &[
        "lobby-1",
        "lobby-2",
        "pvp_lobby",
        "pvp_ffa",
        "bwlobby",
        "skywars",
        "skywars-team",
        "skywars-lobby",
        "bridge",
        "bridge-2v2",
        "bridge-4v4",
        "bridge-lobby",
        "tntrun",
        "tntrun-lobby",
        "buildbattle",
        "buildbattle-team",
        "buildbattle-gtb",
        "buildbattle-lobby",
    ];

    #[test]
    fn every_lobby_npc_leads_to_an_instance_that_exists() {
        for name in [
            "lobby-1",
            "skywars-lobby",
            "bridge-lobby",
            "tntrun-lobby",
            "buildbattle-lobby",
        ] {
            let (inst, _) = hub_instance(name, NETWORK);
            let state = inst.resource::<LobbyState>().unwrap();
            assert_eq!(
                state.config.game.is_some(),
                name != "lobby-1",
                "{name} is the lobby of its game"
            );
            for npc in state.npcs.all() {
                if let NpcAction::Game { game, mode } = &npc.action {
                    let def = games::find(game).unwrap_or_else(|| panic!("{name}: game {game}"));
                    let to = games::target(&inst, def, mode.as_deref()).unwrap();
                    assert!(NETWORK.contains(&to));
                    assert_ne!(to, name, "{name}: NPC {} leads back here", npc.id);
                }
            }
            // Players arrive on ground, not in the void of another map.
            let s = &state.config.spawn;
            let below = (1..=6).any(|d| {
                let pos = BlockPos::new(s.x.floor() as i32, s.y.floor() as i32 - d, s.z.floor() as i32);
                !inst.block_table().info(inst.block(pos)).is_air
            });
            assert!(below, "{name}: the spawn stands on something");
            assert!(state.holograms.count() >= state.npcs.all().len() + state.config.boards.len());
        }
    }

    #[test]
    fn every_lobby_has_cushions_on_the_ground_away_from_npcs_and_a_season() {
        for name in [
            "lobby-1",
            "skywars-lobby",
            "bridge-lobby",
            "tntrun-lobby",
            "buildbattle-lobby",
        ] {
            let (mut inst, hub) = hub_instance_with(name, NETWORK, |s| {
                s.install(meteus_hub::runtime::install);
            });
            let cushions: Vec<(i32, [f64; 3])> = inst.cushions().map(|c| (c.id, c.pos)).collect();
            assert_eq!(cushions.len(), 8, "{name}");
            assert!(inst.cushions().all(|c| c.fixed));
            for (_, at) in &cushions {
                let block = |dy: f64| {
                    let p = BlockPos::new(
                        at[0].floor() as i32,
                        (at[1] + dy).floor() as i32,
                        at[2].floor() as i32,
                    );
                    inst.block_table().info(inst.block(p))
                };
                assert!(block(-0.5).blocks_motion, "{name}: {at:?} floats");
                assert!(
                    block(0.5).is_air && block(1.5).is_air,
                    "{name}: {at:?} is inside something"
                );
                for npc in inst.resource::<LobbyState>().unwrap().npcs.all() {
                    let d = (npc.x - at[0]).hypot(npc.z - at[2]);
                    assert!(d > 2.5, "{name}: {at:?} is in front of {}", npc.id);
                }
            }

            // Right click sits down, on old and new clients alike; nobody takes one away.
            use mc_proto::packets::split;
            use mc_proto::{Direction, State};
            for (n, version) in [ProtocolVersion::V765, ProtocolVersion::LATEST]
                .into_iter()
                .enumerate()
            {
                let u = Uuid::from_u128(0xCC0 + n as u128);
                let mut rx = attach_player_version(&mut inst, u, &format!("Sit{n}"), version);
                let (id, at) = cushions[n];
                inst.teleport(u, [at[0], at[1], at[2] + 1.0], None);
                assert!(inst.sit_down(u, id), "{name} {version:?}");
                drain(&mut rx);
                for _ in 0..21 {
                    inst.tick();
                }
                assert_eq!(inst.seat_of(u), Some(id));
                let particles = |rx: &mut UnboundedReceiver<OutMsg>| {
                    drain(rx)
                        .iter()
                        .filter(|b| {
                            split(b, version, State::Play, Direction::Clientbound)
                                .is_ok_and(|(k, _)| k == PacketKind::PlayClientboundLevelParticles)
                        })
                        .count()
                };
                assert_eq!(particles(&mut rx), 1, "{name} {version:?}: the season");
                if let Some(p) = hub.lock().profile_mut(u) {
                    p.settings.particles = false;
                }
                for _ in 0..20 {
                    inst.tick();
                }
                assert_eq!(particles(&mut rx), 0, "{name} {version:?}: particles are off");
            }
            assert_eq!(inst.cushions().count(), 8);
        }
    }

    #[test]
    fn games_without_an_instance_are_reported_and_modes_go_to_theirs() {
        let (inst, _) = hub_instance("lobby-1", &["lobby-1", "skywars", "bridge-lobby", "bridge"]);
        let to = |game: &str, mode| games::target(&inst, games::find(game).unwrap(), mode);
        assert_eq!(
            to("skywars", None),
            Some("skywars"),
            "no lobby: straight into the game"
        );
        assert_eq!(to("skywars", Some("team")), None);
        assert_eq!(to("bridge", None), Some("bridge-lobby"));
        assert_eq!(to("bridge", Some("1v1")), Some("bridge"));
        assert_eq!(to("tntrun", None), None);
        assert!(games::find("chess").is_none());
    }

    #[test]
    fn a_game_lobby_has_its_tools_boards_and_no_double_jump() {
        let (mut inst, hub) = hub_instance("skywars-lobby", NETWORK);
        let p = Uuid::from_u128(0x7001);
        hub.lock().attach(p, "Lobbyist", "skywars-lobby");
        let _rx = attach_player(&mut inst, p, "Lobbyist");
        let tools: Vec<_> = [0, 4, 8]
            .map(|slot| {
                mg::item_action(&inst.inventory(p).unwrap().items[slot])
                    .unwrap()
                    .to_owned()
            })
            .into();
        assert_eq!(tools, ["play", "cosmetics", "lobby"]);
        // The swap key: the tool comes back from the off hand.
        inst.inventory_mut(p).unwrap().items.swap(4, OFFHAND);
        return_swapped(&mut inst, p);
        let inv = inst.inventory(p).unwrap();
        assert_eq!(mg::item_action(&inv.items[4]), Some("cosmetics"));
        assert!(inv.items[OFFHAND].is_empty());
        assert!(!inst.allow_flight(p));
        inst.fire(&mut PlayerMove {
            player: p,
            from: [292.0, 75.0, 255.0],
            to: [292.4, 75.0, 255.0],
            cancelled: false,
        });
        assert!(!inst.allow_flight(p), "walking does not bring the double jump");

        // The map's top ten follow the records, players over the NPCs the network.
        let lines = |inst: &Instance, id: &str| {
            let mut out = String::new();
            for h in inst
                .resource::<LobbyState>()
                .unwrap()
                .rendered_holograms
                .get(&p)
                .unwrap()
            {
                if h.id.0 == id {
                    out = h.text.plain();
                }
            }
            out
        };
        assert!(
            lines(&inst, "npc:225").starts_with("솔로\n플레이 중 0명\n"),
            "{}",
            lines(&inst, "npc:225")
        );
        {
            let mut hub = hub.lock();
            hub.attach(Uuid::from_u128(0x7002), "Fighter", "skywars");
            let member = |uuid, won| mg::MemberResult {
                uuid,
                won,
                coins: 0,
                counters: vec![(
                    "wins",
                    platform_db::economy::CounterOp::Add,
                    if won { 1 } else { 0 },
                )],
            };
            hub.finish_minigame(
                "skywars",
                &mg::Outcome {
                    match_id: Uuid::from_u128(9),
                    game: "skywars",
                    mode: "skywars:solo".into(),
                    map: "pirate".into(),
                    started_at_ms: 0,
                    data: serde_json::json!({}),
                    sides: vec![
                        mg::SideResult {
                            team: "1".into(),
                            placement: 1,
                            members: vec![member(p, true)],
                        },
                        mg::SideResult {
                            team: "2".into(),
                            placement: 2,
                            members: vec![member(Uuid::from_u128(0x7002), false)],
                        },
                    ],
                },
            )
            .unwrap();
        }
        for _ in 0..BOARDS_TICKS {
            inst.tick();
        }
        assert!(lines(&inst, "npc:225").starts_with("솔로\n플레이 중 1명\n"));
        assert!(
            lines(&inst, "board:Sww").contains("1. | Lobbyist | 1승"),
            "{}",
            lines(&inst, "board:Sww")
        );
    }

    #[test]
    fn parkour_gives_no_double_jump_and_stays_on_its_own_map() {
        let (mut inst, _) = hub_instance("lobby-1", NETWORK);
        let p = Uuid::from_u128(0x7003);
        let _rx = attach_player(&mut inst, p, "Climber");
        // The Bridge lobby's area is on another map.
        inst.execute_command(p, "parkour endless tb");
        assert!(!parkour::active(&inst, p));
        inst.set_flying(p, true);
        inst.execute_command(p, "parkour endless");
        assert!(parkour::active(&inst, p));
        assert!(!inst.is_flying(p) && !inst.allow_flight(p));
        // Hiding players on the way leaves the run's items alone.
        let quit = inst.inventory(p).unwrap().items[parkour::SLOT_ENDLESS_QUIT].clone();
        toggle_hider(&mut inst, p);
        assert_eq!(inst.inventory(p).unwrap().items[parkour::SLOT_ENDLESS_QUIT], quit);
        let before = inst.velocity(p);
        inst.fire(&mut ToggleFlight {
            player: p,
            flying: true,
            cancelled: false,
        });
        assert!(!parkour::active(&inst, p), "flying ends the run");
        assert_eq!(inst.velocity(p), before, "and is no double jump");
    }

    #[test]
    fn settings_and_lobby_menus_work_from_the_main_menu() {
        let (mut inst, hub) = hub_instance("lobby-1", NETWORK);
        let p = Uuid::from_u128(0x7004);
        hub.lock().attach(p, "Setter", "lobby-1");
        let _rx = attach_player(&mut inst, p, "Setter");
        let press = |inst: &mut Instance, action: &str| {
            let slot = inst
                .menu_items(p)
                .expect("an open menu")
                .iter()
                .position(|s| mg::item_action(s) == Some(action))
                .unwrap_or_else(|| panic!("no `{action}`"));
            let container = inst.menu_id(p).unwrap();
            assert!(parkour_click(inst, p, container, slot));
        };
        inst.execute_command(p, "settings");
        press(&mut inst, "set:private_messages");
        press(&mut inst, "set:friend_requests");
        press(&mut inst, "set:hide_players");
        {
            let hub = hub.lock();
            let s = &hub.profile(p).unwrap().settings;
            assert_eq!(s.private_messages, platform_db::profiles::Audience::Friends);
            assert_eq!(s.friend_requests, platform_db::profiles::Audience::None);
            assert!(s.hide_players);
        }
        inst.execute_command(p, "lobbies");
        press(&mut inst, "lobby:lobby-2");
        inst.execute_command(p, "games");
        let container = inst.menu_id(p).unwrap();
        assert!(parkour_click(&mut inst, p, container, 12));
        press(&mut inst, "join:skywars:team");
    }

    /// All texts of an NBT component.
    fn plain_tag(tag: &Tag) -> String {
        fn walk(v: &serde_json::Value, out: &mut String) {
            match v {
                serde_json::Value::String(s) => out.push_str(s),
                serde_json::Value::Array(all) => all.iter().for_each(|v| walk(v, out)),
                serde_json::Value::Object(o) => {
                    for key in ["", "text", "translate", "extra"] {
                        if let Some(v) = o.get(key) {
                            walk(v, out);
                        }
                    }
                }
                _ => {}
            }
        }
        let mut out = String::new();
        walk(
            &serde_json::from_str(&mc_text::tag_to_json(tag)).unwrap(),
            &mut out,
        );
        out
    }

    /// Why a player should not be shown this: a key, an id of ours, a tag or a colour code.
    fn oddity(text: &str) -> Option<String> {
        if text.contains(['§', '{', '}']) || text.contains("null") || text.contains("minecraft:") {
            return Some("code".into());
        }
        // `</menu ...>` has no place, `<닉네임>` in a usage line has.
        let tag = text.split('<').skip(1).any(|t| {
            t.split_once('>')
                .is_some_and(|(t, _)| t.starts_with(['/', '#']) || t.bytes().all(|b| b.is_ascii_graphic()))
        });
        if tag {
            return Some("a tag".into());
        }
        let id = text
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
            .find(|word| {
                word.contains(['.', '-', '_'])
                    && word.starts_with(|c: char| c.is_ascii_lowercase())
                    && !word.contains("meteus.xgs.kr")
                    && !word.contains("discord")
            })?;
        Some(format!("`{id}`"))
    }

    #[test]
    fn no_screen_of_any_lobby_shows_a_key_or_a_tag() {
        use mc_proto::packets::display::{ObjectiveAction, SetObjective, SetScore, TabList};
        use mc_proto::packets::inventory::OpenScreen;
        for lobby in [
            "lobby-1",
            "skywars-lobby",
            "bridge-lobby",
            "tntrun-lobby",
            "buildbattle-lobby",
        ] {
            for (n, version) in [ProtocolVersion::V765, ProtocolVersion::LATEST]
                .into_iter()
                .enumerate()
            {
                let (mut inst, hub) =
                    hub_instance_with(lobby, NETWORK, |s| s.install(meteus_hub::runtime::install));
                let p = Uuid::from_u128(0x7100 + n as u128);
                hub.lock().attach(p, "Reader", lobby);
                let mut rx = attach_player_version(&mut inst, p, "Reader", version);
                let mut shown: Vec<(String, String)> = Vec::new();
                let mut look = |inst: &mut Instance, what: &str| {
                    let pkts = parse_play_packets(&mut rx, version);
                    let mut add = |kind: &str, text: String| {
                        shown.push((format!("{what} {kind}"), text));
                    };
                    for m in decode_all::<SystemChat>(&pkts, version) {
                        add("chat", plain_tag(&m.content));
                    }
                    for m in decode_all::<OpenScreen>(&pkts, version) {
                        add("title", plain_tag(&m.title));
                    }
                    for m in decode_all::<SetScore>(&pkts, version) {
                        m.display.iter().for_each(|d| add("sidebar", plain_tag(d)));
                    }
                    for m in decode_all::<SetObjective>(&pkts, version) {
                        if let ObjectiveAction::Set { title, .. } = &m.action {
                            add("sidebar", plain_tag(title));
                        }
                    }
                    for m in decode_all::<TabList>(&pkts, version) {
                        add("tab", plain_tag(&m.header) + &plain_tag(&m.footer));
                    }
                    let own = inst.inventory(p).unwrap().items.to_vec();
                    let menu = inst.menu_items(p).map(<[_]>::to_vec).unwrap_or_default();
                    for item in own.iter().chain(&menu) {
                        if let Some(Comp::ItemName(name) | Comp::CustomName(name)) =
                            item.get(CompKind::ItemName).or(item.get(CompKind::CustomName))
                        {
                            assert!(!name.plain().is_empty(), "{what}: an item without a name");
                            add("item", name.plain());
                        }
                        if let Some(Comp::Lore(lines)) = item.get(CompKind::Lore) {
                            for line in lines {
                                assert!(!line.plain().contains('\n'), "{what}: {}", line.plain());
                                add("lore", line.plain());
                            }
                        }
                    }
                };
                for _ in 0..REFRESH_TICKS {
                    inst.tick();
                }
                look(&mut inst, "join");
                for command in [
                    "menu",
                    "games",
                    "lobbies",
                    "settings",
                    "cosmetics",
                    "help",
                    "ranking",
                    "parkour",
                    "parkour leaderboard",
                    "discord",
                    "party",
                    "friend",
                    "friend list",
                    "msg Nobody hi",
                ] {
                    inst.execute_command(p, command);
                    for _ in 0..2 {
                        inst.tick();
                    }
                    look(&mut inst, command);
                }
                for game in games::GAMES {
                    games::open_game(&mut inst, p, game);
                    look(&mut inst, game.id);
                }
                for category in CosmeticCategory::ALL {
                    open_cosmetics_category(&mut inst, p, category, 0);
                    look(&mut inst, "cosmetics");
                }
                let state = inst.resource::<LobbyState>().unwrap();
                for h in &state.rendered_holograms[&p] {
                    shown.push((format!("hologram {}", h.id.0), h.text.plain()));
                }
                assert!(shown.len() > 300, "{lobby}: only {} texts", shown.len());
                let odd: BTreeSet<String> = shown
                    .iter()
                    .filter_map(|(what, text)| Some(format!("{what}: {} in {text:?}", oddity(text)?)))
                    .collect();
                assert!(
                    odd.is_empty(),
                    "{lobby} on {version:?}:\n{}",
                    odd.into_iter().collect::<Vec<_>>().join("\n")
                );
            }
        }
    }
}
