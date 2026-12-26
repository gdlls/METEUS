//! The BedWars lobby (`MeteusLobby`): mode NPCs opening the map choice of their group, quick join
//! into the fullest open arena, `/bw join`, the quests and main-lobby NPCs and the top-10 boards.
//!
//! Arenas are separate instances; they publish their state to a process-wide directory that the
//! lobby reads.

use crate::board;
use crate::content::ArenaGroup;
use crate::lang::{lang, messages};
use crate::npc::NpcSet;
use crate::sounds;
use crate::state::{BedWarsGame, BwMatchState};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_hub::minigame as mg;
use meteus_hub::runtime::SharedHub;
use meteus_sim::commands::Parsed;
use meteus_sim::hooks::{self as hk, CommandFn};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::menu::OFFHAND;
use platform_ui::npc::{NpcAction, label_lines, yaw_towards};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use uuid::Uuid;

const QUICK_SLOT: usize = 4;
const FIRST_MAP_SLOT: usize = 9;
const BOARD_ROWS: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaStatus {
    pub arena_id: String,
    pub display_name: String,
    pub group: ArenaGroup,
    pub state: BwMatchState,
    pub players: usize,
    pub max: usize,
    pub allow_spectate: bool,
}

impl ArenaStatus {
    fn joinable(&self, seats: usize) -> bool {
        matches!(self.state, BwMatchState::Waiting | BwMatchState::Starting)
            && self.players + seats <= self.max
    }
}

/// Instance name to the arena running in it.
static DIRECTORY: Mutex<BTreeMap<String, ArenaStatus>> = Mutex::new(BTreeMap::new());

/// Players on their way to an arena, which does not count them yet. Without these, players who
/// press quick join within the same moment all see empty arenas and end up in different ones.
static INCOMING: Mutex<BTreeMap<String, Vec<(Uuid, Instant)>>> = Mutex::new(BTreeMap::new());
/// A player who has not arrived by then went somewhere else or left.
const TRAVEL_TIME: Duration = Duration::from_secs(5);

/// Adds the players on their way to the ones an arena reported.
fn with_incoming(name: &str, mut status: ArenaStatus) -> ArenaStatus {
    let mut incoming = INCOMING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(list) = incoming.get_mut(name) {
        list.retain(|(_, since)| since.elapsed() < TRAVEL_TIME);
        status.players += list.len();
        if list.is_empty() {
            incoming.remove(name);
        }
    }
    status
}

fn expect_players(name: &str, who: &[Uuid]) {
    let mut incoming = INCOMING.lock().unwrap_or_else(PoisonError::into_inner);
    for list in incoming.values_mut() {
        list.retain(|(u, _)| !who.contains(u));
    }
    let now = Instant::now();
    incoming
        .entry(name.to_owned())
        .or_default()
        .extend(who.iter().map(|&u| (u, now)));
}

/// The arena a player is on their way to.
#[cfg(test)]
pub(crate) fn expected(player: Uuid) -> Option<String> {
    let incoming = INCOMING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut found = incoming.iter().filter(|(_, l)| l.iter().any(|e| e.0 == player));
    found.next().map(|(name, _)| name.clone())
}

/// Publishes an arena instance's current state for the lobby.
pub(crate) fn publish(inst: &Instance) {
    if !inst.name().starts_with("bw-") {
        return;
    }
    if let Some(g) = inst.resource::<BedWarsGame>() {
        let mut incoming = INCOMING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(list) = incoming.get_mut(inst.name()) {
            list.retain(|(u, _)| !g.everyone.contains(u));
        }
    }
    let Some(status) = inst.resource::<BedWarsGame>().map(|g| ArenaStatus {
        arena_id: g.arena.id.clone(),
        display_name: g.arena.display_name.clone(),
        group: g.arena.group,
        state: g.state,
        players: g.everyone.len(),
        max: g.teams.len() * g.arena.max_in_team,
        allow_spectate: g.arena.allow_spectate,
    }) else {
        return;
    };
    let mut dir = DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner);
    if dir.get(inst.name()) != Some(&status) {
        dir.insert(inst.name().to_owned(), status);
    }
}

pub(crate) fn arenas(group: ArenaGroup) -> Vec<(String, ArenaStatus)> {
    let dir = DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out: Vec<_> = dir
        .iter()
        .filter(|(_, s)| s.group == group)
        .map(|(n, s)| (n.clone(), with_incoming(n, s.clone())))
        .collect();
    out.sort_by(|a, b| a.1.display_name.cmp(&b.1.display_name).then(a.0.cmp(&b.0)));
    out
}

/// `Arena.joinRandomFromGroup`: the fullest arena with room for the party; empty ones at random.
pub(crate) fn quick_pick(list: &[(String, ArenaStatus)], seats: usize, seed: u64) -> Option<String> {
    let open: Vec<_> = list.iter().filter(|(_, s)| s.joinable(seats)).collect();
    let most = open.iter().map(|(_, s)| s.players).max()?;
    let best: Vec<_> = open.into_iter().filter(|(_, s)| s.players == most).collect();
    best.get(seed as usize % best.len().max(1))
        .map(|(n, _)| n.clone())
}

struct MapMenu {
    container: i32,
    group: ArenaGroup,
    slots: Vec<(usize, String)>,
}

#[derive(Clone, Copy)]
enum NpcAct {
    Group(ArenaGroup),
    Quests,
    MainLobby,
}

impl NpcAct {
    /// What stands above the NPC; `count` are the players of its arenas.
    fn label(self, inst: &Instance, title: &str, count: Option<usize>) -> Component {
        let action = match self {
            Self::Group(_) => NpcAction::Game {
                game: "bedwars".to_owned(),
                mode: None,
            },
            Self::Quests => NpcAction::Menu {
                menu: "quests".to_owned(),
            },
            Self::MainLobby => NpcAction::Lobby,
        };
        let count = count.filter(|_| matches!(self, Self::Group(_)));
        messages(inst).map_or_else(Component::empty, |m| {
            m.parse(&label_lines(&m, title, &action, count).join("\n"), &[])
        })
    }
}

pub(crate) struct LobbyState {
    npcs: NpcSet,
    acts: HashMap<i32, NpcAct>,
    /// Title text entity, group and base title of each mode NPC (live player count).
    counts: Vec<(i32, ArenaGroup, String)>,
    /// Board id to its line entities.
    tops: Vec<(String, String, Vec<i32>)>,
    menus: HashMap<Uuid, MapMenu>,
}

pub(crate) fn init(inst: &mut Instance) {
    let Some(c) = crate::cached_content() else {
        return;
    };
    if let Err(e) = inst.use_map(&c.lobby.world) {
        tracing::error!("bedwars lobby map: {e}");
    }
    meteus_hub::decor::furnish(inst, &c.lobby.world);
    let mini = |s: &str| mc_text::minimessage::parse(&s.replace("\\<", "‹").replace(">>", "››"));
    let mut state = LobbyState {
        npcs: NpcSet::default(),
        acts: HashMap::new(),
        counts: Vec::new(),
        tops: Vec::new(),
        menus: HashMap::new(),
    };
    let spawn = c.config.lobby_spawn;
    for n in &c.lobby.npcs {
        let yaw = yaw_towards([n.x, n.z], [spawn.x, spawn.z]);
        let id = state.npcs.add_npc(&format!("bw:{}", n.id), [n.x, n.y, n.z], yaw);
        let act = match n.action.kind.as_str() {
            "group" => NpcAct::Group(ArenaGroup::from_name(&n.action.group)),
            "quests" => NpcAct::Quests,
            _ => NpcAct::MainLobby,
        };
        let label = state
            .npcs
            .add_text([n.x, n.y + 2.1, n.z], act.label(inst, &n.title, Some(0)));
        if let NpcAct::Group(group) = act {
            state.counts.push((label, group, n.title.clone()));
        }
        state.acts.insert(id, act);
    }
    for b in &c.lobby.boards {
        let mut y = b.y;
        state.npcs.add_text([b.x, y, b.z], mini(&b.title));
        y -= 0.3;
        let lines = (0..BOARD_ROWS)
            .map(|_| {
                y -= 0.27;
                state.npcs.add_text([b.x, y, b.z], Component::empty())
            })
            .collect();
        state.tops.push((b.board.clone(), b.title.clone(), lines));
    }
    inst.insert_resource(state);
}

pub(crate) fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let Some(at) = crate::cached_content().map(|c| c.config.lobby_spawn) else {
        return;
    };
    inst.set_game_mode_of(ev.player, 2);
    inst.replace_ender_chest(ev.player, Vec::new());
    inst.teleport(ev.player, at.pos(), Some((at.yaw, at.pitch)));
    give_tools(inst, ev.player);
}

/// A text that stands in the lobby, such as over a parkour's plates.
pub fn add_text(inst: &mut Instance, pos: [f64; 3], text: Component) {
    if let Some(s) = inst.resource_mut::<LobbyState>() {
        s.npcs.add_text(pos, text);
    }
}

/// The hotbar: the modes, the quests and the way back to the main lobby.
pub fn give_tools(inst: &mut Instance, player: Uuid) {
    let Some(m) = messages(inst) else { return };
    let tools = [
        (0, "compass", "modes"),
        (4, "book", "quests"),
        (8, "red_bed", "leave"),
    ]
    .map(|(slot, icon, action)| {
        let name = m.get_in("bedwars", &format!("lobby.item.{action}"), &[]);
        (slot, mg::action_item(inst, icon, 1, action, name))
    });
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
        for (slot, item) in tools {
            inv.items[slot] = item;
        }
    }
}

pub(crate) fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let Some(action) = mg::tool_action(inst, ev) else {
        return;
    };
    ev.cancelled = true;
    match action.as_str() {
        "modes" => open_modes(inst, ev.player),
        "quests" => meteus_hub::quests_ui::open(inst, ev.player, "bedwars"),
        "leave" => crate::leave(inst, ev.player),
        _ => {}
    }
}

/// Every mode with its players; a press opens its maps.
fn open_modes(inst: &mut Instance, player: Uuid) {
    let Some(m) = messages(inst) else { return };
    let buttons = ArenaGroup::ALL
        .into_iter()
        .map(|group| {
            let count: usize = arenas(group).iter().map(|(_, a)| a.players).sum();
            let name = [("mode", Placeholder::text(group.korean()))];
            let label = m.get_in("bedwars", "lobby.modes.entry", &name);
            let players = [("count", Placeholder::text(count))];
            mg::Button::new("red_bed", label, format!("mode:{}", group.as_str())).lore(m.get_in(
                "bedwars",
                "lobby.modes.count",
                &players,
            ))
        })
        .collect();
    mg::open_buttons(
        inst,
        player,
        m.get_in("bedwars", "lobby.modes.title", &[]),
        buttons,
    );
}

pub(crate) fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    if let Some(s) = inst.resource_mut::<LobbyState>() {
        s.menus.remove(&ev.player);
    }
    let _ = inst.resource_scope(|inst, s: &mut LobbyState| s.npcs.forget(inst, ev.player));
    board::forget(inst, ev.player);
}

pub(crate) fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let Some(c) = crate::cached_content() else {
        return;
    };
    if c.config.lobby_void_tp && ev.to[1] < c.config.lobby_void_height {
        let at = c.config.lobby_spawn;
        inst.teleport(ev.player, at.pos(), Some((at.yaw, at.pitch)));
    }
}

pub(crate) fn on_tick(inst: &mut Instance, _: &mut hk::Tick) {
    let tick = inst.ticks();
    inst.resource_scope(|inst, s: &mut LobbyState| {
        if tick % 40 == 1 {
            refresh_counts(inst, s);
        }
        if tick % 1200 == 1 {
            refresh_tops(inst, s);
        }
        s.npcs.sync(inst);
    });
    if tick.is_multiple_of(20) {
        board::update_lobby(inst);
        for u in inst.players() {
            // The swap key puts a tool into the off hand, where it does nothing.
            let swapped = |inv: &meteus_sim::menu::Inventory| !inv.items[OFFHAND].is_empty();
            if inst.game_mode(u) != Some(1) && inst.inventory(u).is_some_and(swapped) {
                give_tools(inst, u);
            }
        }
    }
}

fn refresh_counts(inst: &Instance, s: &mut LobbyState) {
    for (id, group, title) in &s.counts {
        let n: usize = arenas(*group).iter().map(|(_, a)| a.players).sum();
        let text = NpcAct::Group(*group).label(inst, title, Some(n));
        s.npcs.set_text(inst, *id, text);
    }
}

fn refresh_tops(inst: &Instance, s: &mut LobbyState) {
    let (Some(m), Some(hub)) = (messages(inst), inst.service::<SharedHub>()) else {
        return;
    };
    for (board, title, ids) in &s.tops {
        let title = m.parse(title, &[]);
        let lines = hub.lock().leaderboard_hologram(board, title, BOARD_ROWS);
        // The title and the blank line under it stay as they are.
        for (id, line) in ids.iter().zip(lines.into_iter().skip(2)) {
            s.npcs.set_text(inst, *id, line);
        }
    }
}

pub(crate) fn on_entity_interact(inst: &mut Instance, ev: &mut hk::EntityInteract) {
    let Some((act, near)) = inst.resource::<LobbyState>().and_then(|s| {
        let act = *s.acts.get(&ev.entity_id)?;
        Some((act, s.npcs.in_reach(inst, ev.player, ev.entity_id)))
    }) else {
        return;
    };
    ev.cancelled = true;
    let tick = inst.ticks();
    let fresh = |s: &mut LobbyState| s.npcs.click(ev.player, tick);
    if !near || !inst.resource_mut::<LobbyState>().is_some_and(fresh) {
        return;
    }
    match act {
        NpcAct::Group(g) => open_maps(inst, ev.player, g),
        NpcAct::Quests => meteus_hub::quests_ui::open(inst, ev.player, "bedwars"),
        NpcAct::MainLobby => crate::leave(inst, ev.player),
    }
}

/// The map choice of a mode: quick join on top, then every arena of the group with its state.
pub(crate) fn open_maps(inst: &mut Instance, player: Uuid, group: ArenaGroup) {
    let Some(m) = messages(inst) else { return };
    let list = arenas(group);
    let icon = |inst: &Instance, item: &str, name: Component, lore: Vec<Component>| {
        let Some(id) = inst.item_table().get(item) else {
            return ItemStack::EMPTY;
        };
        let mut st = ItemStack::new(id, 1);
        st.set(Comp::ItemName(name));
        if !lore.is_empty() {
            st.set(Comp::Lore(lore));
        }
        st
    };
    let mut items = vec![ItemStack::EMPTY; 27];
    items[QUICK_SLOT] = icon(
        inst,
        "minecraft:nether_star",
        m.get_in("bedwars", "lobby.maps.quick", &[]),
        vec![m.get_in("bedwars", "lobby.maps.quick.tip", &[])],
    );
    let mut slots = Vec::new();
    for (i, (name, a)) in list.iter().enumerate().take(18) {
        let (key, pane) = match a.state {
            BwMatchState::Waiting => ("waiting", "minecraft:lime_stained_glass_pane"),
            BwMatchState::Starting => ("starting", "minecraft:yellow_stained_glass_pane"),
            _ => ("playing", "minecraft:red_stained_glass_pane"),
        };
        let slot = FIRST_MAP_SLOT + i;
        items[slot] = icon(
            inst,
            pane,
            m.get_in(
                "bedwars",
                &format!("lobby.maps.entry.{key}"),
                &[
                    ("map", Placeholder::text(&a.display_name)),
                    ("count", Placeholder::text(a.players)),
                    ("max", Placeholder::text(a.max)),
                ],
            ),
            Vec::new(),
        );
        slots.push((slot, name.clone()));
    }
    let title = m.get_in(
        "bedwars",
        "lobby.maps.title",
        &[("mode", Placeholder::text(group.korean()))],
    );
    if let Some(container) = inst.open_display_menu(player, 3, title, items)
        && let Some(s) = inst.resource_mut::<LobbyState>()
    {
        s.menus.insert(
            player,
            MapMenu {
                container,
                group,
                slots,
            },
        );
        sounds::play(inst, player, "arena-selector-open");
    }
}

pub(crate) fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    // Quest pages and the like belong to the hub; nothing else here can be moved.
    if inst.game_mode(ev.player) != Some(1) {
        ev.cancelled = true;
    }
    if let Some(group) = mg::clicked_button(inst, ev)
        .as_deref()
        .and_then(|a| ArenaGroup::by_name(a.strip_prefix("mode:")?))
    {
        open_maps(inst, ev.player, group);
        return;
    }
    let Some((group, target)) = inst.resource::<LobbyState>().and_then(|s| {
        let menu = s.menus.get(&ev.player).filter(|m| m.container == ev.container)?;
        let target = menu.slots.iter().find(|(slot, _)| *slot as i16 == ev.slot);
        Some((menu.group, target.map(|(_, n)| n.clone())))
    }) else {
        return;
    };
    ev.cancelled = true;
    if !crate::shop::is_buy_click(ev.click) {
        return;
    }
    if ev.slot == QUICK_SLOT as i16 {
        join_group(inst, ev.player, group);
    } else if let Some(name) = target {
        join_arena(inst, ev.player, &name);
    }
}

pub(crate) fn on_inventory_close(inst: &mut Instance, ev: &mut hk::InventoryClose) {
    if let Some(s) = inst.resource_mut::<LobbyState>()
        && s.menus
            .get(&ev.player)
            .is_some_and(|m| m.container == ev.container)
    {
        s.menus.remove(&ev.player);
    }
}

/// Who moves together: the leader brings the members who are in a lobby; other members may not
/// choose.
/// `None` after telling the player why.
fn travelers(inst: &Instance, player: Uuid) -> Option<Vec<Uuid>> {
    let Some(hub) = inst.service::<SharedHub>() else {
        return Some(vec![player]);
    };
    let party = hub.lock().parties.party_of(player).cloned();
    let Some(party) = party.filter(|p| p.members.len() > 1) else {
        return Some(vec![player]);
    };
    if party.leader != player {
        deny(inst, player, lang().get("cmd-join-not-leader", &[]));
        return None;
    }
    let mut out = vec![player];
    out.extend(hub.lock().party_followers(player));
    // After a match also those who are still here with nothing left to play.
    let here = |m: &Uuid| inst.position(*m).is_some() && !crate::is_living_participant(inst, *m);
    let members = party.members.into_iter().filter(here);
    for m in members {
        if !out.contains(&m) {
            out.push(m);
        }
    }
    Some(out)
}

fn deny(inst: &Instance, player: Uuid, msg: Component) {
    inst.send_message(player, &msg);
    sounds::play(inst, player, "join-denied");
}

pub(crate) fn join_group(inst: &mut Instance, player: Uuid, group: ArenaGroup) {
    let Some(who) = travelers(inst, player) else {
        return;
    };
    let seed = inst.ticks() ^ player.as_u64_pair().1;
    match quick_pick(&arenas(group), who.len(), seed) {
        Some(target) => send(inst, &who, &target),
        None => {
            if let Some(m) = messages(inst) {
                deny(inst, player, m.get_in("bedwars", "lobby.maps.none", &[]));
            }
        }
    }
}

/// Joins one arena, or watches it when its match is running (`arena-selector` click).
pub(crate) fn join_arena(inst: &mut Instance, player: Uuid, name: &str) {
    let status = {
        let dir = DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner);
        dir.get(name).cloned().map(|s| with_incoming(name, s))
    };
    let Some(status) = status else {
        deny(inst, player, lang().get("cmd-join-arenas-full", &[]));
        return;
    };
    match status.state {
        BwMatchState::Waiting | BwMatchState::Starting => {
            let Some(who) = travelers(inst, player) else {
                return;
            };
            if status.joinable(who.len()) {
                send(inst, &who, name);
            } else if who.len() > 1 {
                deny(inst, player, lang().get("cmd-join-party-big", &[]));
            } else {
                deny(inst, player, lang().get("cmd-join-arena-full", &[]));
            }
        }
        BwMatchState::Playing if status.allow_spectate => {
            sounds::play(inst, player, "spectate-allowed");
            inst.send_message(
                player,
                &lang().get("cmd-join-spectate", &[("arena", &status.display_name)]),
            );
            inst.transfer(player, name);
        }
        _ => {
            inst.send_message(player, &lang().get("cmd-join-spectate-denied", &[]));
            sounds::play(inst, player, "spectate-denied");
        }
    }
}

fn send(inst: &mut Instance, who: &[Uuid], target: &str) {
    sounds::play_all(inst, who, "join-allowed");
    expect_players(target, who);
    let Some((&leader, followers)) = who.split_first() else {
        return;
    };
    inst.transfer(leader, target);
    if let Some(hub) = inst.service::<SharedHub>()
        && !followers.is_empty()
    {
        hub.lock().bring_followers(leader, followers, target);
    }
}

/// `/bw join <arena|group>`.
pub(crate) fn cmd_join(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    let name = args.str("target").trim().to_owned();
    if inst.resource::<LobbyState>().is_none() {
        inst.send_message(player, &lang().get("cmd-blocked-in-game", &[]));
        return;
    }
    if let Some(group) = ArenaGroup::by_name(&name) {
        join_group(inst, player, group);
        return;
    }
    let target = {
        let dir = DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner);
        dir.iter()
            .find(|(_, s)| {
                s.arena_id.eq_ignore_ascii_case(&name) || s.display_name.eq_ignore_ascii_case(&name)
            })
            .map(|(n, _)| n.clone())
    };
    match target {
        Some(t) => join_arena(inst, player, &t),
        None => deny(inst, player, lang().get("cmd-join-not-found", &[("name", &name)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_on_their_way_count_until_they_go_elsewhere() {
        let (a, b) = (Uuid::from_u128(71), Uuid::from_u128(72));
        let waiting = || status(BwMatchState::Waiting, 0);
        expect_players("test-arena-1", &[a, b]);
        let list = vec![
            (
                "test-arena-0".to_owned(),
                with_incoming("test-arena-0", waiting()),
            ),
            (
                "test-arena-1".to_owned(),
                with_incoming("test-arena-1", waiting()),
            ),
        ];
        // Whatever the seed, the next one follows them.
        for seed in 0..4 {
            assert_eq!(quick_pick(&list, 1, seed).as_deref(), Some("test-arena-1"));
        }
        expect_players("test-arena-2", &[b]);
        assert_eq!(with_incoming("test-arena-1", waiting()).players, 1);
        assert_eq!(with_incoming("test-arena-2", waiting()).players, 1);
    }

    fn status(state: BwMatchState, players: usize) -> ArenaStatus {
        ArenaStatus {
            arena_id: "x".into(),
            display_name: "X".into(),
            group: ArenaGroup::Doubles,
            state,
            players,
            max: 8,
            allow_spectate: true,
        }
    }

    #[test]
    fn quick_join_takes_the_fullest_open_arena_with_room_for_the_party() {
        let list = vec![
            ("bw-a".to_owned(), status(BwMatchState::Waiting, 0)),
            ("bw-b".to_owned(), status(BwMatchState::Starting, 7)),
            ("bw-c".to_owned(), status(BwMatchState::Starting, 5)),
            ("bw-d".to_owned(), status(BwMatchState::Playing, 6)),
            ("bw-e".to_owned(), status(BwMatchState::Ending, 0)),
        ];
        assert_eq!(quick_pick(&list, 1, 3).as_deref(), Some("bw-b"));
        assert_eq!(quick_pick(&list, 2, 3).as_deref(), Some("bw-c"));
        assert_eq!(quick_pick(&list, 5, 3).as_deref(), Some("bw-a"));
        assert_eq!(quick_pick(&list[3..], 1, 3), None);
    }

    /// The lobby as the server builds it: solid ground at the spawn, NPCs, and the map choice.
    #[test]
    fn the_lobby_npcs_offer_the_running_arenas() {
        use crate::tests::{attach, sim_ctx, test_hub, void_template};
        use std::sync::Arc;
        let mut services = meteus_sim::Services::default();
        services.insert(test_hub());
        let services = Arc::new(services);
        let build = |name: &str, setup| {
            Instance::new_with_services(
                sim_ctx(),
                name,
                void_template(),
                ([0.5, 70.0, 0.5], 0.0),
                &setup,
                services.clone(),
            )
        };
        let _arena = build("bw-lighthouse_1", crate::arena_setup_default());
        let mut inst = build("bwlobby", crate::lobby_setup_default());
        let u = Uuid::from_u128(0xA00);
        attach(&mut inst, u, "Visitor");
        let at = crate::cached_content().unwrap().config.lobby_spawn.pos();
        assert_eq!(inst.position(u), Some(at));
        let floor = (0..4).any(|d| {
            let p = mc_types::BlockPos::new(at[0] as i32, at[1] as i32 - d, at[2] as i32);
            inst.block_table().info(inst.block(p)).blocks_motion
        });
        assert!(floor, "the lobby spawn is over the void");
        let mut fall = hk::PlayerMove {
            player: u,
            from: at,
            to: [at[0], -5.0, at[2]],
            cancelled: false,
        };
        inst.teleport(u, [0.0, -5.0, 0.0], None);
        inst.fire(&mut fall);
        assert_eq!(inst.position(u), Some(at));

        assert_eq!(inst.cushions().count(), 8);
        for c in inst.cushions() {
            let p = mc_types::BlockPos::new(
                c.pos[0].floor() as i32,
                c.pos[1] as i32 - 1,
                c.pos[2].floor() as i32,
            );
            assert!(
                inst.block_table().info(inst.block(p)).blocks_motion,
                "{:?}",
                c.pos
            );
        }

        meteus_runtime::Runnable::tick(&mut inst);
        let state = inst.resource::<LobbyState>().unwrap();
        assert_eq!(state.acts.len(), 7);
        let known = platform_ui::skins::Skins::default();
        let cast: Vec<_> = (0..7).map(|place| known.cast(place)).collect();
        assert_eq!(state.npcs.skins(), cast, "the six skins go round");
        let group = ArenaGroup::OneVsOne;
        let act = |a: &NpcAct| matches!(a, NpcAct::Group(g) if *g == group);
        let id = *state.acts.iter().find(|(_, a)| act(a)).unwrap().0;
        let mut click = hk::EntityInteract {
            player: u,
            entity_id: id,
            attack: false,
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut click);
        assert_eq!(inst.menu_id(u), None, "out of reach");
        let npc = inst.resource::<LobbyState>().unwrap().npcs.position(id).unwrap();
        inst.teleport(u, [npc[0] + 2.0, npc[1], npc[2]], None);
        inst.fire(&mut click);
        let menu = &inst.resource::<LobbyState>().unwrap().menus[&u];
        assert!(menu.slots.iter().any(|(_, n)| n == "bw-lighthouse_1"));
        assert_eq!(inst.menu_id(u), Some(menu.container));

        // The compass leads to the same choice, and the tools stay where they are.
        let tool = |inst: &Instance, slot: usize| {
            let inv = inst.inventory(u).unwrap();
            mg::item_action(&inv.items[slot]).map(str::to_owned)
        };
        inst.close_inventory(u);
        inst.inventory_mut(u).unwrap().selected = 0;
        inst.fire(&mut hk::Interact {
            player: u,
            action: hk::InteractAction::RightClickAir,
            pos: None,
            face: 0,
            hand: 0,
            cancelled: false,
        });
        let modes = inst.menu_id(u).expect("the modes");
        let mut press = |container, slot| {
            let mut ev = hk::InventoryClick {
                player: u,
                container,
                slot,
                button: 0,
                click: mc_proto::packets::inventory::ClickType::Pickup,
                cancelled: false,
            };
            inst.fire(&mut ev);
            assert!(ev.cancelled);
        };
        press(0, 36);
        press(modes, 0);
        assert_ne!(inst.menu_id(u), Some(modes));
        assert_eq!(inst.resource::<LobbyState>().unwrap().menus[&u].group, group);
        inst.inventory_mut(u).unwrap().items.swap(0, OFFHAND);
        for _ in 0..21 {
            meteus_runtime::Runnable::tick(&mut inst);
        }
        assert_eq!(tool(&inst, 0).as_deref(), Some("modes"));
        assert!(inst.inventory(u).unwrap().items[OFFHAND].is_empty());
    }
}
