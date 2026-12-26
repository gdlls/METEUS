//! Development commands (`/server`, `/where`, `/give`, `/gamemode`, `/effect`, `/devpotion`, `/devhud`,
//! `/devcrash`, `/devfireball`, `/devxp`), installed
//! into the development instances. All but `/where` need permission bits that only offline
//! (development) mode grants to players; on a network `/server` is the hub's. They are written against the public instance API, like games.

use crate::commands::{Parsed, Parser, ROOT};
use crate::hooks::{CommandFn, Registry};
use crate::instance::Instance;
use crate::item::ItemStack;
use crate::perms;
use mc_text::{Component as C, Named};
use uuid::Uuid;

pub fn install_server_cmd(reg: &mut Registry) {
    let t = &mut reg.commands;
    if t.roots(u64::MAX).contains(&"server") {
        return;
    }
    let server = t.literal(ROOT, "server");
    t.requires(server, perms::STAFF);
    let target = t.argument(server, "target", Parser::Word);
    t.executes(target, CommandFn(server_cmd));
}

pub fn install(reg: &mut Registry) {
    install_server_cmd(reg);
    let t = &mut reg.commands;

    let give = t.literal(ROOT, "give");
    t.requires(give, perms::DEV);
    let item = t.argument(give, "item", Parser::Word);
    t.executes(item, CommandFn(give_cmd));
    let count = t.argument(item, "count", Parser::int_range(1, 99));
    t.executes(count, CommandFn(give_cmd));

    let hud = t.literal(ROOT, "devhud");
    t.requires(hud, perms::DEV);
    t.executes(hud, CommandFn(devhud_cmd));

    // A network's own `/gamemode` is for its admins and stays as it is.
    let network = t.roots(u64::MAX).contains(&"gamemode");
    let gm = t.literal(ROOT, "gamemode");
    let modes: [(&str, CommandFn); 4] = [
        ("survival", CommandFn(|i, u, _| i.set_game_mode_of(u, 0))),
        ("creative", CommandFn(|i, u, _| i.set_game_mode_of(u, 1))),
        ("adventure", CommandFn(|i, u, _| i.set_game_mode_of(u, 2))),
        ("spectator", CommandFn(|i, u, _| i.set_game_mode_of(u, 3))),
    ];
    if !network {
        t.requires(gm, perms::DEV);
        for (name, f) in modes {
            let m = t.literal(gm, name);
            t.executes(m, f);
        }
    }

    // Crashes this instance on purpose (evacuation check).
    let crash = t.literal(ROOT, "devcrash");
    t.requires(crash, perms::DEV);
    t.executes(
        crash,
        CommandFn(|inst, _, _| panic!("/devcrash in {}", inst.name())),
    );

    // /effect <effect> [seconds] [amplifier]
    let eff = t.literal(ROOT, "effect");
    t.requires(eff, perms::DEV);
    let name = t.argument(eff, "effect", Parser::Word);
    t.executes(name, CommandFn(effect_cmd));
    let secs = t.argument(name, "seconds", Parser::int_range(1, 1_000_000));
    t.executes(secs, CommandFn(effect_cmd));
    let amp = t.argument(secs, "amplifier", Parser::int_range(0, 255));
    t.executes(amp, CommandFn(effect_cmd));
    // /devpotion <potion>
    let pot = t.literal(ROOT, "devpotion");
    t.requires(pot, perms::DEV);
    let which = t.argument(pot, "potion", Parser::Word);
    t.executes(which, CommandFn(potion_cmd));
    let spl = t.literal(ROOT, "devsplash");
    t.requires(spl, perms::DEV);
    let which = t.argument(spl, "potion", Parser::Word);
    t.executes(
        which,
        CommandFn(|inst, player, args| give_potion(inst, player, args, "splash_potion")),
    );

    // /devfireball [power]: a large fireball along the look.
    let fb = t.literal(ROOT, "devfireball");
    t.requires(fb, perms::DEV);
    t.executes(
        fb,
        CommandFn(|inst, player, _| {
            inst.launch_fireball(player, 1);
        }),
    );
    let power = t.argument(fb, "power", Parser::int_range(0, 16));
    t.executes(
        power,
        CommandFn(|inst, player, args| {
            inst.launch_fireball(player, args.int("power").unwrap_or(1));
        }),
    );

    // /devxp <levels>
    let xp = t.literal(ROOT, "devxp");
    t.requires(xp, perms::DEV);
    let levels = t.argument(xp, "levels", Parser::int_range(-1000, 1000));
    t.executes(
        levels,
        CommandFn(|inst, player, args| {
            inst.give_experience_levels(player, args.int("levels").unwrap_or(0));
        }),
    );

    let w = t.literal(ROOT, "where");
    t.executes(w, CommandFn(where_cmd));
}

fn server_cmd(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    inst.transfer(player, args.str("target"));
}

fn where_cmd(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let msg = C::text(format!("현재 위치: {}", inst.name()));
    inst.send_message(player, &msg);
}

fn give_cmd(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    let name = args.str("item");
    let count = args.int("count").unwrap_or(1);
    match inst.item_table().get(name) {
        Some(id) if id.0 != 0 => {
            inst.give(player, ItemStack::new(id, count));
        }
        _ => {
            let msg = C::translatable("argument.item.id.invalid", vec![name.into()]).color(Named::Red);
            inst.send_message(player, &msg);
        }
    }
}

/// Shows every HUD element once (all cleared again when the player changes instance).
fn devhud_cmd(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    use mc_proto::packets::display::{TeamParams, TeamRule};
    let name = inst.name().to_owned();
    let Some(member) = inst.player_name(player).map(str::to_owned) else {
        return;
    };
    let Some(mut hud) = inst.hud(player) else { return };
    let proto = hud.protocol();
    let mut sb = crate::display::Sidebar::new("meteus_sidebar");
    sb.update(
        &mut hud,
        &C::text("METEUS").color(Named::Gold).bold(true),
        &[
            C::text(format!("인스턴스: {name}")),
            C::text(""),
            C::text("meteus.xgs.kr").color(Named::Yellow),
        ],
    );
    hud.team(
        "meteus_dev",
        TeamParams {
            display: C::text("dev").to_nbt(proto),
            options: 0,
            nametag: TeamRule::Always,
            collision: TeamRule::Always,
            color: 10,
            prefix: C::text("[DEV] ").color(Named::Green).to_nbt(proto),
            suffix: C::text("").to_nbt(proto),
        },
    );
    hud.team_join("meteus_dev", vec![member]);
    hud.tab_list(&C::text("METEUS").color(Named::Gold), &C::text(name.clone()));
    hud.boss_bar(Uuid::from_u128(0x6d65_7465_7573), &C::text("보스바"), 0.5, 4, 0);
    hud.title(&C::text("METEUS"), &C::text(name), (10, 40, 10));
}

fn effect_cmd(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    let name = args.str("effect");
    let key = if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    let secs = args.int("seconds").unwrap_or(30);
    let amp = args.int("amplifier").unwrap_or(0);
    if !inst.add_effect(player, &key, amp, secs * 20) {
        inst.send_message(
            player,
            &C::translatable("argument.resource.not_found", vec![name.into()]).color(Named::Red),
        );
    }
}

fn potion_cmd(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    give_potion(inst, player, args, "potion");
}

fn give_potion(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>, item: &str) {
    let name = args.str("potion");
    let key = if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    if let Some(id) = inst.item_table().get(item) {
        inst.give(player, ItemStack::new(id, 1).with(crate::item::Comp::Potion(key)));
    }
}
