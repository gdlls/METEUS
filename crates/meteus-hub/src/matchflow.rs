//! What the arena minigames share around a match: players who are out watch as ghosts with a
//! player finder, "play again" keeps a player here for the next match, everyone else returns to
//! the lobby by themselves, and players who are away do not hold a seat.
//!
//! The state is an instance resource of its own, so a game calls in from anywhere.

use crate::minigame::{
    self as mg, action_item, clicked_button, item_action, lore, send_to_lobby, tool_action,
};
use crate::sound;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{CommandFn, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use platform_ui::lang::Messages;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

const FIND_SLOT: usize = 0;
const AGAIN_SLOT: usize = 4;
const LOBBY_SLOT: usize = 8;
/// A click on a block reaches the server twice (on the block and in the air): one switch.
const SWITCH_TICKS: u64 = 4;
/// An idle player is warned this many seconds before they leave.
const IDLE_WARNING: i32 = 20;

#[derive(Clone, Copy, Debug, Default)]
struct Idle {
    look: ([f64; 3], (f32, f32)),
    seconds: i32,
    /// Seconds left since the warning.
    leaving_in: Option<i32>,
}

/// Ghosts, "play again" and idle seconds of one instance.
#[derive(Default)]
struct Flow {
    messages: Option<Arc<Messages>>,
    /// Out or only watching: adventure mode, flying, unseen by those who play.
    ghosts: HashSet<Uuid>,
    /// The match is over for them: they may choose what comes next.
    done: HashSet<Uuid>,
    again: HashSet<Uuid>,
    switched_at: HashMap<Uuid, u64>,
    idle: HashMap<Uuid, Idle>,
}

/// Call it before the game's own hooks: the tools and buttons of this module are answered here.
pub fn install(reg: &mut Registry) {
    reg.hooks.leave.on(|inst, ev| {
        if let Some(f) = inst.resource_mut::<Flow>() {
            f.ghosts.remove(&ev.player);
            f.done.remove(&ev.player);
            f.again.remove(&ev.player);
            f.switched_at.remove(&ev.player);
            f.idle.remove(&ev.player);
        }
    });
    reg.hooks.interact.on(|inst, ev| {
        awake(inst, ev.player);
        match tool_action(inst, ev).as_deref() {
            Some("teleporter") => open_finder(inst, ev.player),
            Some("again") => switch_again(inst, ev.player),
            _ => return,
        }
        ev.cancelled = true;
    });
    reg.hooks.inventory_click.on(|inst, ev| {
        awake(inst, ev.player);
        let target = clicked_button(inst, ev)
            .and_then(|a| a.strip_prefix("watch:").and_then(|id| Uuid::parse_str(id).ok()));
        if let Some(target) = target {
            ev.cancelled = true;
            inst.close_display(ev.player, ev.container);
            watch(inst, ev.player, target);
        }
    });
    reg.hooks.chat.on(|inst, ev| awake(inst, ev.player));
    reg.hooks.item_pickup.on(|inst, ev| {
        if is_ghost(inst, ev.player) {
            ev.cancelled = true;
        }
    });
    for name in ["again", "다시하기"] {
        let node = reg.commands.literal(ROOT, name);
        reg.commands
            .executes(node, CommandFn(|inst, u, _| switch_again(inst, u)));
    }
}

fn flow<'a>(inst: &'a mut Instance, messages: Option<&Arc<Messages>>) -> Option<&'a mut Flow> {
    if inst.resource::<Flow>().is_none() {
        inst.insert_resource(Flow::default());
    }
    let f = inst.resource_mut::<Flow>()?;
    if let Some(m) = messages {
        f.messages = Some(m.clone());
    }
    Some(f)
}

fn text(messages: &Messages, key: &str, args: &[(&str, Placeholder)]) -> Component {
    messages.get_in("minigame", key, args)
}

/// Tells the player one of this module's lines, once a game has handed over the texts.
fn tell(inst: &Instance, player: Uuid, key: &str) {
    if let Some(m) = inst.resource::<Flow>().and_then(|f| f.messages.as_ref()) {
        inst.send_message(player, &text(m, key, &[]));
    }
}

// ---- ghosts -----------------------------------------------------------------------------------------

/// Whether the player only watches.
pub fn is_ghost(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<Flow>()
        .is_some_and(|f| f.ghosts.contains(&player))
}

/// The player is out (or came too late): an invisible, flying watcher with the tools to find
/// players, to stay for the next match and to leave.
pub fn make_ghost(inst: &mut Instance, messages: &Arc<Messages>, player: Uuid) {
    let Some(f) = flow(inst, Some(messages)) else {
        return;
    };
    f.ghosts.insert(player);
    f.done.insert(player);
    if let Some(id) = inst.menu_id(player) {
        inst.close_display(player, id);
    }
    inst.set_max_health(player, 20.0);
    inst.set_health(player, 20.0);
    inst.set_food(player, 20, 20.0);
    inst.clear_player_effects(player);
    inst.clear_hazards(player);
    float(inst, player);
    inst.set_player_invisible(player, true);
    sync_ghosts(inst);
    give_tools(inst, messages, player, true);
}

/// The player has a seat: seen again, on their feet, nothing chosen yet. Call it before the game
/// sets the mode and hands out its items.
pub fn seat(inst: &mut Instance, player: Uuid) {
    if let Some(f) = flow(inst, None) {
        f.done.remove(&player);
        f.again.remove(&player);
        f.idle.remove(&player);
        if f.ghosts.remove(&player) {
            inst.set_player_invisible(player, false);
        }
    }
    inst.set_allow_flight(player, false);
    inst.set_flying(player, false);
    sync_ghosts(inst);
}

fn float(inst: &mut Instance, player: Uuid) {
    inst.set_game_mode_of(player, 2);
    inst.set_allow_flight(player, true);
    inst.set_flying(player, true);
}

/// Those who play neither see nor touch a ghost; ghosts know each other from the tab list.
fn sync_ghosts(inst: &mut Instance) {
    let players = inst.players();
    let ghosts = inst
        .resource::<Flow>()
        .map(|f| f.ghosts.clone())
        .unwrap_or_default();
    for &viewer in &players {
        for &target in players.iter().filter(|t| **t != viewer) {
            let visible = !ghosts.contains(&target) || ghosts.contains(&viewer);
            inst.set_visible(viewer, target, visible);
        }
    }
}

fn give_tools(inst: &mut Instance, messages: &Messages, player: Uuid, finder: bool) {
    let again = again_item(inst, messages, player);
    let lobby = action_item(inst, "red_bed", 1, "leave", text(messages, "item.lobby", &[]));
    let find = finder.then(|| {
        let name = text(messages, "item.teleporter", &[]);
        action_item(inst, "compass", 1, "teleporter", name)
    });
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
        inv.items[AGAIN_SLOT] = again;
        inv.items[LOBBY_SLOT] = lobby;
        if let Some(find) = find {
            inv.items[FIND_SLOT] = find;
        }
    }
}

fn again_item(inst: &Instance, messages: &Messages, player: Uuid) -> ItemStack {
    let (icon, key) = if wants_again(inst, player) {
        ("lime_dye", "item.again-on")
    } else {
        ("paper", "item.again")
    };
    action_item(inst, icon, 1, "again", text(messages, key, &[]))
}

/// The heads of everyone who still plays.
fn open_finder(inst: &mut Instance, player: Uuid) {
    let Some(messages) = inst
        .resource::<Flow>()
        .filter(|f| f.ghosts.contains(&player))
        .and_then(|f| f.messages.clone())
    else {
        return;
    };
    let from = inst.position(player).unwrap_or_default();
    let mut targets: Vec<(String, Uuid)> = inst
        .players()
        .into_iter()
        .filter(|&u| u != player && !is_ghost(inst, u))
        .filter_map(|u| Some((inst.player_name(u)?.to_owned(), u)))
        .collect();
    targets.sort();
    if targets.is_empty() {
        tell(inst, player, "watch.none");
        return;
    }
    let items: Vec<ItemStack> = targets
        .into_iter()
        .take(54)
        .map(|(name, u)| {
            let at = inst.position(u).unwrap_or(from);
            let blocks = (0..3).map(|k| (at[k] - from[k]).powi(2)).sum::<f64>().sqrt();
            let hearts = format!("{:.1}", inst.health(u).unwrap_or(0.0) / 2.0);
            let label = text(&messages, "watch.name", &[("name", Placeholder::Text(name))]);
            let mut head = action_item(inst, "player_head", 1, &format!("watch:{u}"), label).with(lore([
                text(
                    &messages,
                    "watch.health",
                    &[("hearts", Placeholder::Text(hearts))],
                ),
                text(
                    &messages,
                    "watch.distance",
                    &[("blocks", Placeholder::text(blocks.round() as i64))],
                ),
                text(&messages, "watch.tip", &[]),
            ]));
            if let Some(profile) = inst.game_profile(u) {
                head.set(Comp::Profile(Box::new(profile.clone())));
            }
            head
        })
        .collect();
    let rows = items.len().div_ceil(9).clamp(1, 6) as u8;
    inst.open_display_menu(player, rows, text(&messages, "watch.title", &[]), items);
}

fn watch(inst: &mut Instance, player: Uuid, target: Uuid) {
    let at = inst
        .position(target)
        .filter(|_| is_ghost(inst, player) && !is_ghost(inst, target));
    let Some([x, y, z]) = at else {
        tell(inst, player, "watch.none");
        return;
    };
    let look = inst.rotation(target);
    inst.teleport(player, [x, y + 1.5, z], look);
    inst.set_flying(player, true);
    sound::click(inst, player);
}

// ---- play again -----------------------------------------------------------------------------------------

/// Whether the player stays for the next match.
pub fn wants_again(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<Flow>().is_some_and(|f| f.again.contains(&player))
}

/// Keeps a player who arrived between two matches for the next one.
pub fn keep(inst: &mut Instance, messages: &Arc<Messages>, player: Uuid) {
    if let Some(f) = flow(inst, Some(messages)) {
        f.done.insert(player);
        f.again.insert(player);
    }
}

/// Someone who cannot play this match any more. In the seconds after it there is nothing left to
/// watch: they came for a match and get a place in the next one instead of going home.
pub fn arrive_late(
    inst: &mut Instance,
    messages: &Arc<Messages>,
    player: Uuid,
    over: bool,
    watching: &Component,
) {
    if over {
        keep(inst, messages, player);
    }
    make_ghost(inst, messages, player);
    if over {
        tell(inst, player, "again.on");
    } else {
        inst.send_message(player, watching);
    }
}

fn switch_again(inst: &mut Instance, player: Uuid) {
    let now = inst.ticks();
    let Some(f) = flow(inst, None) else { return };
    if !f.done.contains(&player) {
        if f.messages.is_some() {
            tell(inst, player, "again.not-now");
        }
        return;
    }
    if f.switched_at
        .insert(player, now)
        .is_some_and(|t| now.saturating_sub(t) < SWITCH_TICKS)
    {
        return;
    }
    let on = f.again.insert(player);
    if !on {
        f.again.remove(&player);
    }
    let Some(messages) = f.messages.clone() else {
        return;
    };
    let item = again_item(inst, &messages, player);
    if let Some(inv) = inst.inventory_mut(player)
        && item_action(&inv.items[AGAIN_SLOT]) == Some("again")
    {
        inv.items[AGAIN_SLOT] = item;
    }
    tell(inst, player, if on { "again.on" } else { "again.off" });
    sound::click(inst, player);
}

/// The match is over: everyone is seen again and flies, may stay for the next match or leave.
pub fn finish(inst: &mut Instance, messages: &Arc<Messages>) {
    let players = inst.players();
    let Some(f) = flow(inst, Some(messages)) else {
        return;
    };
    let ghosts = std::mem::take(&mut f.ghosts);
    f.done.extend(&players);
    for u in ghosts {
        inst.set_player_invisible(u, false);
    }
    sync_ghosts(inst);
    let choice = text(messages, "end.choice", &[]);
    for u in players {
        if let Some(id) = inst.menu_id(u) {
            inst.close_display(u, id);
        }
        inst.clear_player_effects(u);
        inst.clear_hazards(u);
        float(inst, u);
        give_tools(inst, messages, u, false);
        inst.send_message(u, &choice);
    }
}

/// One second of the time after a match: where everyone goes, and when.
pub fn ending_second(inst: &mut Instance, messages: &Messages, left: i32) {
    if left <= 0 {
        return;
    }
    let seconds = [("seconds", Placeholder::text(left))];
    let lobby = text(messages, "end.bar-lobby", &seconds);
    let again = text(messages, "end.bar-again", &seconds);
    for u in inst.players() {
        let line = if wants_again(inst, u) { &again } else { &lobby };
        mg::action_bar(inst, u, line);
    }
}

/// The time after a match is over: everyone but those who play again goes to the lobby.
pub fn go_home(inst: &mut Instance) {
    for u in inst.players() {
        if !wants_again(inst, u) {
            inst.set_allow_flight(u, false);
            inst.set_flying(u, false);
            send_to_lobby(inst, u);
        }
    }
}

// ---- idle players ------------------------------------------------------------------------------------------

fn awake(inst: &mut Instance, player: Uuid) {
    if let Some(i) = inst.resource_mut::<Flow>().and_then(|f| f.idle.get_mut(&player)) {
        i.seconds = 0;
        i.leaving_in = None;
    }
}

/// Once a second for those whose seat matters: whoever neither moves nor looks around for `limit`
/// seconds is sent to the lobby, always after a warning.
pub fn idle_second(inst: &mut Instance, messages: &Arc<Messages>, players: &[Uuid], limit: i32) {
    let looks: Vec<_> = players
        .iter()
        .filter_map(|&u| Some((u, (inst.position(u)?, inst.rotation(u)?))))
        .collect();
    let Some(f) = flow(inst, Some(messages)) else {
        return;
    };
    f.idle.retain(|u, _| players.contains(u));
    let (mut warned, mut away) = (Vec::new(), Vec::new());
    for (u, look) in looks {
        let i = f.idle.entry(u).or_default();
        if i.look != look {
            *i = Idle {
                look,
                ..Idle::default()
            };
            continue;
        }
        i.seconds += 1;
        match &mut i.leaving_in {
            Some(left) if *left > 1 => *left -= 1,
            Some(_) => {
                *i = Idle {
                    look,
                    ..Idle::default()
                };
                away.push(u);
            }
            None if i.seconds >= limit - IDLE_WARNING => {
                i.leaving_in = Some(IDLE_WARNING);
                warned.push(u);
            }
            None => {}
        }
    }
    for u in warned {
        let line = text(
            messages,
            "idle.warn",
            &[("seconds", Placeholder::text(IDLE_WARNING))],
        );
        inst.send_message(u, &line);
        inst.sound_to(u, "minecraft:block.note_block.bell", 1.0, 1.0);
    }
    for u in away {
        tell(inst, u, "idle.out");
        send_to_lobby(inst, u);
    }
}
