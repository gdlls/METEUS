//! What staff can do that players cannot: which commands their clients know, `/server` (go to
//! any instance) for moderators and `/gamemode` for admins.
//!
//! The permission bits only decide what is shown and parsed; every command asks for the live
//! rank again, because a title can run out or be taken while its owner stays where they are.

use crate::runtime::SharedHub;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::{Parsed, Parser, ROOT};
use meteus_sim::hooks::{CommandFn, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::perms;
use platform_db::ranks::Rank;
use uuid::Uuid;

/// The bits a rank stands for.
fn bits(rank: Rank) -> u64 {
    let mut bits = 0;
    if rank.is_staff() {
        bits |= perms::STAFF;
    }
    if rank.is_at_least(Rank::Admin) {
        bits |= perms::ADMIN;
    }
    if rank == Rank::Owner {
        bits |= perms::OWNER;
    }
    bits
}

/// Gives the player's client the commands of `rank`. Development (offline) mode keeps all but
/// the owner's, which change what is stored.
pub(crate) fn show_commands(inst: &mut Instance, p: Uuid, rank: Rank) {
    let old = inst.perms(p);
    let kept = if old & perms::DEV != 0 { perms::OFFLINE } else { 0 };
    let new = kept | bits(rank);
    if new != old {
        inst.set_perms(p, new);
    }
}

fn allowed(inst: &mut Instance, p: Uuid, least: Rank) -> bool {
    let rank = inst
        .service::<SharedHub>()
        .map_or(Rank::Default, |hub| hub.lock().rank(p));
    let allowed = rank.is_at_least(least) || inst.perms(p) & perms::DEV != 0;
    if !allowed {
        say(inst, p, "common.no-permission", &[]);
    }
    allowed
}

fn say(inst: &Instance, p: Uuid, key: &str, args: &[(&str, Placeholder)]) {
    if let Some(hub) = inst.service::<SharedHub>() {
        let line = hub.lock().messages.get(key, args);
        inst.send_message(p, &line);
    }
}

fn server(inst: &mut Instance, p: Uuid, args: &Parsed<CommandFn>) {
    if !allowed(inst, p, Rank::Moderator) {
        return;
    }
    let target = args.str("target");
    let known = inst
        .service::<SharedHub>()
        .is_some_and(|hub| hub.lock().router.get(target).is_some());
    let name = || [("server", Placeholder::Text(target.to_owned()))];
    if !known {
        say(inst, p, "staff.server.unknown", &name());
    } else if target == inst.name() {
        say(inst, p, "staff.server.here", &name());
    } else {
        inst.transfer(p, target);
    }
}

fn set_mode(inst: &mut Instance, p: Uuid, mode: u8) {
    if allowed(inst, p, Rank::Admin) {
        inst.set_game_mode_of(p, mode);
        let key = ["survival", "creative", "adventure", "spectator"][usize::from(mode.min(3))];
        say(inst, p, &format!("staff.gamemode.{key}"), &[]);
    }
}

fn suggest_server(inst: &Instance, _: Uuid, typed: &str) -> (usize, Vec<String>) {
    let Some(hub) = inst.service::<SharedHub>() else {
        return (0, Vec::new());
    };
    let typed = typed.to_lowercase();
    let mut found: Vec<String> = hub
        .lock()
        .router
        .all_instances()
        .map(|meta| meta.id.clone())
        .filter(|id| id.to_lowercase().starts_with(&typed))
        .collect();
    found.sort_unstable();
    (0, found)
}

pub(crate) fn install(r: &mut Registry) {
    let t = &mut r.commands;
    let root = t.literal(ROOT, "server");
    t.requires(root, perms::STAFF);
    let target = t.argument(root, "target", Parser::Word);
    t.executes(target, CommandFn(server));
    t.ask_server(target);
    r.suggest.insert(target, suggest_server);

    let t = &mut r.commands;
    let root = t.literal(ROOT, "gamemode");
    t.requires(root, perms::ADMIN);
    let modes: [(&str, CommandFn); 4] = [
        ("survival", CommandFn(|inst, p, _| set_mode(inst, p, 0))),
        ("creative", CommandFn(|inst, p, _| set_mode(inst, p, 1))),
        ("adventure", CommandFn(|inst, p, _| set_mode(inst, p, 2))),
        ("spectator", CommandFn(|inst, p, _| set_mode(inst, p, 3))),
    ];
    for (name, set) in modes {
        let node = t.literal(root, name);
        t.executes(node, set);
    }
}
