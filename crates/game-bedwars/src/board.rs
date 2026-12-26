//! Sidebars (`BedWarsBoard`): lobby totals, the waiting room and the running match.

use crate::generators::TimelineEvent;
use crate::lang::messages;
use crate::state::{BedWarsGame, BwMatchState};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_hub::runtime::SharedHub;
use meteus_sim::instance::Instance;
use platform_ui::display::{BoardView, format_commas};
use platform_ui::lang::Messages;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Default)]
struct Boards(HashMap<Uuid, BoardView>);

pub(crate) fn forget(inst: &mut Instance, player: Uuid) {
    if let Some(b) = inst.resource_mut::<Boards>() {
        b.0.remove(&player);
    }
}

fn msg(m: &Messages, key: &str, args: &[(&str, String)]) -> Component {
    let args: Vec<(&str, Placeholder)> = args
        .iter()
        .map(|(k, v)| (*k, Placeholder::Text(v.clone())))
        .collect();
    m.get_in("bedwars", key, &args)
}

/// The body of a sidebar between the header and the footer.
pub(crate) fn framed(m: &Messages, header: &Component, body: Vec<Component>) -> Vec<Component> {
    let mut lines = vec![header.clone(), Component::empty()];
    lines.extend(body);
    lines.push(Component::empty());
    lines.push(msg(m, "board.footer", &[]));
    lines
}

fn show(inst: &mut Instance, m: &Messages, all: Vec<(Uuid, Vec<Component>)>) {
    let title = m.get_in("bedwars", "board.title", &[]);
    let header = meteus_hub::minigame::board_header(inst, m);
    if inst.resource::<Boards>().is_none() {
        inst.insert_resource(Boards::default());
    }
    inst.resource_scope(|inst, boards: &mut Boards| {
        for (u, body) in all {
            let lines = framed(m, &header, body);
            if let Some(mut hud) = inst.hud(u) {
                boards
                    .0
                    .entry(u)
                    .or_insert_with(|| BoardView::new("bedwars"))
                    .update_custom(&mut hud, &title, &lines);
            }
        }
    });
}

pub(crate) fn update_lobby(inst: &mut Instance) {
    let players = inst.players();
    let (Some(m), Some(hub)) = (messages(inst), inst.service::<SharedHub>()) else {
        return;
    };
    if players.is_empty() {
        return;
    }
    let all = {
        let hub = hub.lock();
        let boards = hub.leaderboard_by_game("bedwars");
        let stat = |u: Uuid, id: &str| {
            let value = boards
                .iter()
                .find(|b| b.id == id)
                .and_then(|b| hub.leaderboard_standing(b, u))
                .map_or(0, |r| r.value as i64);
            format_commas(value)
        };
        players
            .into_iter()
            .map(|u| {
                let coins = hub.profile(u).map_or(0, |p| p.coins);
                let lines = vec![
                    msg(&m, "board.wins", &[("n", stat(u, "bedwars:wins"))]),
                    msg(&m, "board.final-kills", &[("n", stat(u, "bedwars:final_kills"))]),
                    msg(&m, "board.beds", &[("n", stat(u, "bedwars:beds_destroyed"))]),
                    msg(&m, "board.coins", &[("coins", format_commas(coins))]),
                ];
                (u, lines)
            })
            .collect()
    };
    show(inst, &m, all);
}

pub(crate) fn update_arena(inst: &mut Instance) {
    let players = inst.players();
    let Some(m) = messages(inst) else { return };
    if players.is_empty() {
        return;
    }
    let Some(all) = inst.resource::<BedWarsGame>().map(|g| {
        players
            .into_iter()
            .map(|u| {
                let lines = match g.state {
                    BwMatchState::Waiting | BwMatchState::Starting => waiting(&m, g),
                    _ => playing(&m, g, u),
                };
                (u, lines)
            })
            .collect()
    }) else {
        return;
    };
    show(inst, &m, all);
}

fn waiting(m: &Messages, g: &BedWarsGame) -> Vec<Component> {
    vec![
        msg(m, "board.map", &[("map", g.arena.display_name.clone())]),
        msg(
            m,
            "board.players",
            &[
                ("count", g.everyone.len().to_string()),
                ("max", (g.teams.len() * g.arena.max_in_team).to_string()),
            ],
        ),
        Component::empty(),
        if g.state == BwMatchState::Starting {
            msg(m, "board.starting", &[("seconds", g.timer_secs.to_string())])
        } else {
            msg(m, "board.waiting", &[])
        },
        Component::empty(),
        msg(m, "board.mode", &[("mode", g.arena.group.korean().to_owned())]),
    ]
}

pub(crate) fn playing(m: &Messages, g: &BedWarsGame, u: Uuid) -> Vec<Component> {
    let mut lines = Vec::new();
    if let Some(&ev) = TimelineEvent::ALL.get(g.gen_rt.next_event_idx) {
        let left = ev.at_second().saturating_sub(g.elapsed_secs);
        lines.push(m.get_in(
            "bedwars",
            "board.next-event",
            &[
                (
                    "event",
                    Placeholder::Component(m.get_in("bedwars", ev.lang_key(), &[])),
                ),
                (
                    "time",
                    Placeholder::Text(format!("{}:{:02}", left / 60, left % 60)),
                ),
            ],
        ));
    }
    lines.push(Component::empty());
    let mine = g.team_of.get(&u).copied();
    let teams = g.teams.iter().enumerate().map(|(i, t)| {
        let state = if !t.bed_destroyed {
            msg(m, "board.team.bed", &[])
        } else if !t.eliminated {
            msg(m, "board.team.alive", &[("count", t.alive.len().to_string())])
        } else {
            msg(m, "board.team.out", &[])
        };
        let you = if mine == Some(i) {
            msg(m, "board.team.you", &[])
        } else {
            Component::empty()
        };
        (t.def.color.name(), Component::empty().append(state).append(you))
    });
    lines.extend(platform_ui::table::pairs(teams.collect()));
    if let Some(ps) = g.players.get(&u).filter(|_| mine.is_some()) {
        lines.push(Component::empty());
        lines.push(msg(
            m,
            "board.match",
            &[
                ("kills", ps.kills.to_string()),
                ("final", ps.final_kills.to_string()),
                ("beds", ps.beds_broken.to_string()),
            ],
        ));
    }
    lines
}
