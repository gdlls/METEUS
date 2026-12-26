//! Getting from a lobby into a game: the games and their modes, the lobby selector, the player
//! counts, and the game lobbies (`skywars-lobby`, `bridge-lobby`, `tntrun-lobby`,
//! `buildbattle-lobby`) with their mode NPCs and top-10 holograms.

use crate::LobbyState;
use crate::config::LobbyConfig;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_hub::minigame::{self as mg, Boards, Button};
use meteus_hub::routing::InstanceRole;
use meteus_hub::runtime::SharedHub;
use meteus_sim::instance::Instance;
use platform_db::profiles::Audience;
use platform_ui::npc::NpcAction;
use uuid::Uuid;

pub struct GameMode {
    pub id: &'static str,
    pub label: &'static str,
    pub instance: &'static str,
}

const fn mode(id: &'static str, label: &'static str, instance: &'static str) -> GameMode {
    GameMode { id, label, instance }
}

pub struct GameDef {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    /// Where the game's NPC leads: its lobby.
    pub hub: &'static str,
    /// First part of its instances' names.
    pub prefix: &'static str,
    pub modes: &'static [GameMode],
}

pub const GAMES: &[GameDef] = &[
    GameDef {
        id: "pvp",
        title: "<red><bold>PvP</bold></red>",
        icon: "diamond_sword",
        hub: "pvp_lobby",
        prefix: "pvp",
        modes: &[],
    },
    GameDef {
        id: "bedwars",
        title: "<gold><bold>배드워즈</bold></gold>",
        icon: "red_bed",
        hub: "bwlobby",
        prefix: "bw",
        modes: &[],
    },
    GameDef {
        id: "skywars",
        title: "<aqua><bold>스카이워즈</bold></aqua>",
        icon: "ender_eye",
        hub: "skywars-lobby",
        prefix: "skywars",
        modes: &[
            mode("solo", "솔로", "skywars"),
            mode("team", "팀 (2인)", "skywars-team"),
        ],
    },
    GameDef {
        id: "bridge",
        title: "<blue><bold>더 브릿지</bold></blue>",
        icon: "blue_terracotta",
        hub: "bridge-lobby",
        prefix: "bridge",
        modes: &[
            mode("1v1", "1v1", "bridge"),
            mode("2v2", "2v2", "bridge-2v2"),
            mode("4v4", "4v4", "bridge-4v4"),
        ],
    },
    GameDef {
        id: "tntrun",
        title: "<red><bold>TNT 런</bold></red>",
        icon: "tnt",
        hub: "tntrun-lobby",
        prefix: "tntrun",
        modes: &[mode("play", "TNT 런", "tntrun")],
    },
    GameDef {
        id: "buildbattle",
        title: "<yellow><bold>빌드 배틀</bold></yellow>",
        icon: "crafting_table",
        hub: "buildbattle-lobby",
        prefix: "buildbattle",
        modes: &[
            mode("solo", "솔로", "buildbattle"),
            mode("team", "듀오", "buildbattle-team"),
            mode("gtb", "Guess The Build", "buildbattle-gtb"),
        ],
    },
];

/// The games with a lobby map of their own in `content/<game>/lobby.json`.
pub const GAME_LOBBIES: [&str; 4] = ["skywars", "bridge", "tntrun", "buildbattle"];

pub fn find(id: &str) -> Option<&'static GameDef> {
    let id = id.trim().to_ascii_lowercase();
    let id = match id.as_str() {
        "bw" => "bedwars",
        "sw" => "skywars",
        "tnt" => "tntrun",
        "bb" => "buildbattle",
        other => other,
    };
    GAMES.iter().find(|g| g.id == id)
}

/// Whether this server runs the instance (always, without a hub to ask).
fn exists(inst: &Instance, id: &str) -> bool {
    inst.service::<SharedHub>()
        .is_none_or(|h| h.lock().router.get(id).is_some())
}

/// The instance for a game, or a mode of it, on this server. A mode without an instance of its
/// own (ranked and unranked duels) is chosen in the game's lobby.
pub fn target(inst: &Instance, game: &GameDef, mode: Option<&str>) -> Option<&'static str> {
    if let Some(mode) = mode {
        if game.id == "pvp" && mode == "ffa" && exists(inst, "pvp_ffa") {
            return Some("pvp_ffa");
        }
        if let Some(m) = game.modes.iter().find(|m| m.id == mode) {
            return Some(m.instance).filter(|id| exists(inst, id));
        }
    }
    // A server without the game's lobby goes straight into the game.
    std::iter::once(game.hub)
        .chain(game.modes.iter().map(|m| m.instance))
        .find(|id| exists(inst, id))
}

/// Sends the player to a game, or says that it is not there.
pub fn join(inst: &mut Instance, player: Uuid, game: &GameDef, mode: Option<&str>) {
    let target = target(inst, game, mode);
    if let Some(state) = inst.resource::<LobbyState>() {
        let title = Placeholder::Component(state.messages.parse(game.title, &[]));
        let key = if target.is_some() {
            "game.sending"
        } else {
            "game.unavailable"
        };
        inst.send_message(player, &state.msg(key, &[("game", title)]));
    }
    if let Some(id) = target {
        inst.transfer(player, id);
    }
}

/// Players in the instances `wanted` accepts.
fn count(inst: &Instance, wanted: impl Fn(&str) -> bool) -> usize {
    inst.service::<SharedHub>().map_or(0, |h| {
        h.lock()
            .snapshot
            .read()
            .instance_counts
            .iter()
            .filter(|(id, _)| wanted(id))
            .map(|(_, n)| n)
            .sum()
    })
}

pub fn players(inst: &Instance, game: &GameDef) -> usize {
    count(inst, |id| {
        id == game.hub || id.split(['-', '_']).next() == Some(game.prefix)
    })
}

fn mode_players(inst: &Instance, game: &GameDef, mode: &str) -> usize {
    match game.modes.iter().find(|m| m.id == mode) {
        Some(m) => count(inst, |id| id == m.instance),
        None => players(inst, game),
    }
}

/// Everyone on the network.
pub fn online(inst: &Instance) -> usize {
    inst.service::<SharedHub>()
        .map_or(0, |h| h.lock().snapshot.read().total_online())
        .max(inst.players().len())
        .max(1)
}

// ---- menus --------------------------------------------------------------------------------------------

fn text(s: impl ToString) -> Placeholder {
    Placeholder::Text(s.to_string())
}

/// A game with several modes offers them next to its lobby; the others start right away.
pub fn open_game(inst: &mut Instance, player: Uuid, game: &'static GameDef) {
    if game.modes.len() > 1 {
        open_modes(inst, player, game);
    } else {
        join(inst, player, game, None);
    }
}

fn open_modes(inst: &mut Instance, player: Uuid, game: &GameDef) {
    let has_hub = exists(inst, game.hub) && inst.name() != game.hub;
    let counts: Vec<usize> = game
        .modes
        .iter()
        .map(|m| mode_players(inst, game, m.id))
        .collect();
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let in_game_lobby = state.config.game.is_some();
    let mut buttons = Vec::new();
    if has_hub {
        buttons.push(
            Button::new(
                "compass",
                state.msg("modes.hub", &[]),
                format!("join:{}", game.id),
            )
            .lore(state.msg("modes.hub.tip", &[])),
        );
    }
    for (m, count) in game.modes.iter().zip(counts) {
        buttons.push(
            Button::new(
                game.icon,
                state.msg("modes.entry", &[("mode", text(m.label))]),
                format!("join:{}:{}", game.id, m.id),
            )
            .lore(state.msg("modes.entry.tip", &[]))
            .lore(state.msg("games.tip", &[("count", text(count))])),
        );
    }
    if !in_game_lobby {
        buttons.push(Button::new("arrow", state.msg("modes.back", &[]), "games"));
    }
    let title = state.messages.parse(game.title, &[]);
    mg::open_buttons(inst, player, title, buttons);
}

/// Every main lobby with its players; the current one is marked.
pub fn open_lobbies(inst: &mut Instance, player: Uuid) {
    let mut lobbies: Vec<String> = inst
        .service::<SharedHub>()
        .map(|h| {
            h.lock()
                .router
                .all_instances()
                .filter(|m| m.role == InstanceRole::Lobby)
                .map(|m| m.id.clone())
                .collect()
        })
        .unwrap_or_default();
    lobbies.sort();
    let counts: Vec<usize> = lobbies
        .iter()
        .map(|id| count(inst, |other| other == id))
        .collect();
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let buttons: Vec<Button> = lobbies
        .iter()
        .zip(counts)
        .map(|(id, count)| {
            let number = id.rsplit('-').next().unwrap_or(id);
            let (key, icon) = if id == inst.name() {
                ("lobbies.current", "lime_dye")
            } else {
                ("lobbies.entry", "quartz_block")
            };
            Button::new(
                icon,
                state.msg(key, &[("number", text(number))]),
                format!("lobby:{id}"),
            )
            .lore(state.msg("lobbies.tip", &[("count", text(count))]))
        })
        .collect();
    if buttons.is_empty() {
        inst.send_message(player, &state.msg("lobbies.already", &[]));
        return;
    }
    let title = state.msg("lobbies.title", &[]);
    mg::open_buttons(inst, player, title, buttons);
}

/// `/settings`: who may write, invite and challenge, and what the lobby shows. Saved at once.
pub fn open_settings(inst: &mut Instance, player: Uuid) {
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let Some(now) = state
        .hub
        .as_ref()
        .and_then(|h| h.lock().profile(player).map(|p| p.settings.clone()))
    else {
        inst.send_message(player, &state.messages.get("common.storage-unavailable", &[]));
        return;
    };
    let entry = |icon: &str, key: &str, value: Component| {
        let label = state.messages.get(&format!("settings.{key}"), &[]);
        Button::new(icon, label, format!("set:{key}")).lore(value)
    };
    let audience = |a: Audience| {
        let key = match a {
            Audience::All => "all",
            Audience::Friends => "friends",
            Audience::None => "none",
        };
        state.messages.get(&format!("settings.audience.{key}"), &[])
    };
    let flag = |on: bool| {
        let text = if on { "<green>켜짐" } else { "<red>꺼짐" };
        state.messages.parse(text, &[])
    };
    let mut buttons = vec![
        entry(
            "writable_book",
            "private_messages",
            audience(now.private_messages),
        ),
        entry("player_head", "friend_requests", audience(now.friend_requests)),
        entry("cake", "party_invites", audience(now.party_invites)),
        entry("iron_sword", "duel_requests", audience(now.duel_requests)),
        entry("ender_eye", "hide_players", flag(now.hide_players)),
    ];
    if mg::rank(inst, player).can_fly() {
        buttons.push(entry("feather", "lobby_fly", flag(now.lobby_fly)));
    }
    let title = state.messages.get("settings.title", &[]);
    mg::open_buttons(inst, player, title, buttons);
}

fn change_setting(inst: &mut Instance, player: Uuid, key: &str) {
    // The hider also has its item, its cooldown and other players to show again.
    if key == "hide_players" {
        crate::toggle_hider(inst, player);
        open_settings(inst, player);
        return;
    }
    let Some(hub) = inst.resource::<LobbyState>().and_then(|s| s.hub.clone()) else {
        return;
    };
    {
        let mut hub = hub.lock();
        let Some(settings) = hub.profile_mut(player).map(|p| &mut p.settings) else {
            return;
        };
        match key {
            "private_messages" => settings.private_messages = settings.private_messages.cycle(),
            // Friends cannot ask to be friends: all or nobody.
            "friend_requests" => {
                settings.friend_requests = if settings.friend_requests == Audience::None {
                    Audience::All
                } else {
                    Audience::None
                }
            }
            "party_invites" => settings.party_invites = settings.party_invites.cycle(),
            "duel_requests" => settings.duel_requests = settings.duel_requests.cycle(),
            "lobby_fly" => settings.lobby_fly = !settings.lobby_fly,
            _ => return,
        }
        hub.persist_settings(player);
    }
    meteus_hub::sound::click(inst, player);
    open_settings(inst, player);
}

/// A press in one of the menus above.
pub fn click(inst: &mut Instance, player: Uuid, action: &str) {
    let mut parts = action.splitn(3, ':');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("join"), Some(game), mode) => {
            if let Some(game) = find(game) {
                join(inst, player, game, mode);
            }
        }
        (Some("set"), Some(key), _) => change_setting(inst, player, key),
        (Some("games"), ..) => crate::open_games_menu(inst, player),
        (Some("lobby"), Some(id), _) => {
            if id == inst.name() {
                if let Some(msg) = inst
                    .resource::<LobbyState>()
                    .map(|s| s.msg("lobbies.already", &[]))
                {
                    inst.send_message(player, &msg);
                }
            } else if exists(inst, id) {
                inst.transfer(player, id);
            }
        }
        _ => {}
    }
}

// ---- game lobbies ----------------------------------------------------------------------------------------

/// The game whose lobby this instance is, by its name (`skywars-lobby`).
pub fn lobby_game(instance: &str) -> Option<&'static str> {
    let game = instance.strip_suffix("-lobby")?;
    GAME_LOBBIES.into_iter().find(|g| *g == game)
}

/// The three hotbar tools of a game lobby.
pub fn hotbar(inst: &mut Instance, player: Uuid, game: &str) {
    let Some(state) = inst.resource::<LobbyState>() else {
        return;
    };
    let tools = [
        (0, "compass", "play"),
        (4, "chest", "cosmetics"),
        (8, "red_bed", "lobby"),
    ]
    .map(|(slot, icon, action)| {
        let name = state.messages.get_in(game, &format!("item.{action}"), &[]);
        (slot, mg::action_item(inst, icon, 1, action, name))
    });
    if let Some(inv) = inst.inventory_mut(player) {
        for (slot, item) in tools {
            inv.items[slot] = item;
        }
    }
}

/// A game lobby's sidebar: the game's totals (or its motto) and the coins.
pub fn show_board(
    inst: &mut Instance,
    boards: &mut Boards,
    state: &LobbyState,
    player: Uuid,
    game: &str,
    coins: i64,
) {
    let line = |key: &str, args: &[(&str, Placeholder)]| state.messages.get_in(game, key, args);
    let stat = |name: &str| mg::stat(inst, player, game, name);
    let mut lines = vec![
        line("board.header", &[("server", text(inst.name()))]),
        Component::text(""),
    ];
    if game == "skywars" || game == "bridge" {
        let xp = stat("xp");
        let level = if game == "skywars" {
            mg::skywars_level(xp)
        } else {
            mg::bridge_level(xp)
        };
        lines.push(line("board.level", &[("n", text(level))]));
        lines.push(line("board.xp", &[("n", text(xp))]));
        let totals: &[&str] = if game == "skywars" {
            &["wins", "kills", "games"]
        } else {
            &["wins", "kills", "scored"]
        };
        for name in totals {
            lines.push(line(&format!("board.{name}"), &[("n", text(stat(name)))]));
        }
    } else {
        lines.push(line("board.lobby", &[]));
    }
    let coins = platform_ui::cosmetics::format_coins(coins);
    lines.push(line("board.coins", &[("coins", text(coins))]));
    lines.push(Component::text(""));
    lines.push(line("board.footer", &[]));
    let title = if state.messages.has_in(game, "board.title") {
        line("board.title", &[])
    } else {
        state.messages.parse(find(game).map_or("", |g| g.title), &[])
    };
    boards.show(inst, player, &title, &lines);
}

/// What stands above each NPC: its title, with the players of the game it leads to, and subtitle.
pub fn npc_lines(inst: &Instance, state: &LobbyState) -> Vec<(String, [f64; 3], Vec<String>)> {
    let bundle = state.config.game.as_deref().unwrap_or("lobby");
    let count_line = state
        .messages
        .raw_in(
            bundle,
            if bundle == "lobby" {
                "npc.count"
            } else {
                "lobby.npc-count"
            },
        )
        .unwrap_or("");
    state
        .npcs
        .all()
        .iter()
        .map(|npc| {
            let count = match &npc.action {
                NpcAction::Game { game, mode } => find(game).map(|g| match mode {
                    Some(m) => mode_players(inst, g, m),
                    None => players(inst, g),
                }),
                _ => None,
            };
            let mut title = npc.title.clone();
            if let Some(n) = count {
                title.push_str(&count_line.replace("<count>", &n.to_string()));
            }
            let mut lines = vec![title];
            lines.extend(npc.subtitle.clone().filter(|s| !s.is_empty()));
            let top = [npc.x, npc.y + 2.1 + 0.3 * lines.len() as f64, npc.z];
            (format!("npc:{}", npc.id), top, lines)
        })
        .collect()
}

/// The top ten of each of the lobby's boards, as hologram lines.
pub fn board_lines(inst: &Instance, config: &LobbyConfig, state: &LobbyState) -> Vec<Vec<String>> {
    const TOP: usize = 10;
    let Some(game) = config.game.as_deref() else {
        return Vec::new();
    };
    let raw = |key: &str| state.messages.raw_in(game, key).unwrap_or("").to_owned();
    let (filled, empty) = (raw("lobby.board-line"), raw("lobby.board-empty"));
    config
        .boards
        .iter()
        .map(|board| {
            let rows = inst
                .service::<SharedHub>()
                .map(|h| {
                    let hub = h.lock();
                    hub.leaderboard_by_game(game)
                        .iter()
                        .find(|def| def.id == board.board)
                        .map(|def| hub.leaderboard_rows(def, TOP))
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            let mut lines = vec![board.title.clone(), String::new()];
            for place in 1..=TOP {
                lines.push(match rows.get(place - 1) {
                    Some(row) => {
                        let value = if board.board.ends_with(":xp") {
                            format!("Lv.{}", mg::skywars_level(row.value as i64))
                        } else {
                            platform_ui::cosmetics::format_coins(row.value as i64)
                        };
                        filled
                            .replace("<place>", &place.to_string())
                            .replace("<name>", &row.player_name)
                            .replace("<n>", &value)
                    }
                    None => empty.replace("<place>", &place.to_string()),
                });
            }
            lines
        })
        .collect()
}
