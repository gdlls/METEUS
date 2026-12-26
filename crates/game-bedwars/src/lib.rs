//! BedWars minigame (`crates/game-bedwars`): 32 arenas across 5 groups, Hypixel generator
//! timings & 50-minute progression, 27-ray blast protection, fireball & Sudden Death dragon
//! placed-block destruction, Pop-Up Tower, Egg Bridge, Bed Bug, Dream Defender, addons
//! (GenSplit, Sponge, AntiDrop, TeamSelector, Compass), item shop, team upgrades, traps,
//! invisibility armor hiding, 300s rejoin, separate 1v1/solo ratings, XP/coins, and `bwlobby`.

pub mod blast;
mod board;
pub mod content;
pub mod generators;
pub mod lang;
pub mod lobby;
pub mod npc;
pub mod shop;
pub mod sounds;
pub mod specials;
pub mod state;
pub mod upgrades;
pub mod yaml;

use crate::content::{ArenaDef, BedWarsContent, LocationDef, TeamColor};
use crate::generators::TimelineEvent;
use crate::lang::lang;
use crate::state::{BedWarsGame, BedWarsMatchRecord, BwMatchState, BwPlayerState, MenuKind};
use mc_data::blocks::BlockState;
use mc_proto::packets::inventory::ClickType;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_hub::minigame as mg;
use meteus_hub::routing::InstanceRole;
use meteus_hub::runtime::SharedHub;
use meteus_hub::social::Channel;
use meteus_sim::commands::{CommandTree, Parser, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Priority, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::profile::SimProfile;
use platform_ui::lang::Messages;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Language keys the code asks for by a fixed name; a test checks that the file has them.
#[cfg(test)]
pub(crate) const USED_LANG_KEYS: &[&str] = &[
    "arena-countdown-stopped",
    "arena-countdown-stopped-subtitle",
    "arena-start-countdown",
    "arena-start-countdown-subtitle-5",
    "arena-start-countdown-subtitle-1",
    "arena-start-countdown-title",
    "arena-start-title",
    "arena-start-tutorial",
    "cmd-blocked-in-game",
    "cmd-join-arena-full",
    "cmd-join-arenas-full",
    "cmd-join-not-found",
    "cmd-join-not-leader",
    "cmd-join-party-big",
    "cmd-join-spectate",
    "cmd-join-spectate-denied",
    "cmd-join-success",
    "cmd-rejoin-allowed",
    "cmd-rejoin-player-reconnected",
    "cmd-rejoin-player-left",
    "cmd-start-no-perm",
    "format-chat-global",
    "format-chat-spectator",
    "format-chat-team",
    "game-end-game-over-title",
    "game-end-victory-title",
    "interact-bed-destroy-chat",
    "interact-bed-destroy-subtitle",
    "interact-bed-destroy-team",
    "interact-bed-destroy-title",
    "interact-cant-break",
    "interact-cant-destroy-bed",
    "interact-cant-open-chest",
    "interact-cant-place",
    "interact-invisibility-removed-damaged",
    "next-event-beds-destroy-chat",
    "next-event-beds-destroy-sub-title",
    "next-event-beds-destroy-title",
    "next-event-sudden-death-chat",
    "next-event-sudden-death-title",
    "npc-solo-shop",
    "npc-solo-upgrades",
    "npc-team-shop",
    "npc-team-upgrades",
    "player-die-attack-final",
    "player-die-bomb-regular",
    "player-die-bomb2-regular",
    "player-die-knocked-fall-final",
    "player-die-knocked-void-final",
    "player-die-pvp-log-out-final",
    "player-die-shoot-final",
    "player-die-unknown-final",
    "player-die-void-final",
    "player-eliminated-chat",
    "player-loot-diamond",
    "player-loot-emerald",
    "player-loot-gold",
    "player-loot-iron",
    "player-respawn-subtitle",
    "player-respawn-timer-chat",
    "player-respawn-title",
    "player-respawned-title",
    "shop-already-bought",
    "shop-insuff-money",
    "shop-new-purchase",
    "team-eliminated",
    "upgrades-new-purchase",
    "upgrades-trap-default-msg",
    "upgrades-trap-default-subtitle",
    "upgrades-trap-default-title",
    "upgrades-trap-queue-full",
];

// ========================================================================= Server setups

pub(crate) fn cached_content() -> Option<&'static BedWarsContent> {
    static CONTENT: std::sync::OnceLock<Option<BedWarsContent>> = std::sync::OnceLock::new();
    CONTENT
        .get_or_init(|| {
            BedWarsContent::load()
                .inspect_err(|e| tracing::error!("bedwars content: {e:#}"))
                .ok()
        })
        .as_ref()
}

pub fn setups() -> Vec<(String, Setup)> {
    let Some(c) = cached_content() else {
        return vec![("bwlobby".into(), lobby_setup_default())];
    };
    let mut out = Vec::with_capacity(1 + c.arenas.len());
    out.push(("bwlobby".into(), lobby_setup_default()));
    for arena in &c.arenas {
        let key = format!("bw-{}", arena.id);
        out.push((key, arena_setup_default()));
    }
    out
}

pub fn lobby_setup_default() -> Setup {
    Setup {
        profile: SimProfile::lobby(),
        install: install_lobby,
        init: lobby::init,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn arena_setup_default() -> Setup {
    Setup {
        profile: SimProfile::bedwars(),
        install: install_arena,
        init: init_arena_default,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn arena_setup(_arena: ArenaDef, _content: &BedWarsContent) -> Setup {
    arena_setup_default()
}

fn init_arena_default(inst: &mut Instance) {
    let Some(c) = cached_content() else {
        return;
    };
    let raw = inst.name();
    let target = raw.strip_prefix("bw-").unwrap_or(raw);
    let Some(arena) = c
        .arenas
        .iter()
        .find(|a| a.id == target)
        .or_else(|| c.arenas.first())
    else {
        return;
    };
    if let Err(e) = inst.use_map(&arena.id) {
        tracing::error!("bedwars arena {}: {e}", arena.id);
    }
    inst.set_frost_rules(c.shop.frost);
    let center = arena.waiting;
    inst.set_world_border(center.x, center.z, arena.world_border);
    inst.insert_resource(BedWarsGame::new(
        arena.clone(),
        c.config.clone(),
        c.shop.clone(),
        c.upgrades.clone(),
        c.xp_rewards.clone(),
        c.money_rewards.clone(),
    ));
    lobby::publish(inst);
}

pub fn install_lobby(reg: &mut Registry) {
    reg.hooks.block_break.on(|_, ev| ev.cancelled = true);
    reg.hooks.block_place.on(|_, ev| ev.cancelled = true);
    reg.hooks.damage.on(|_, ev| ev.cancelled = true);
    reg.hooks.item_drop.on(|_, ev| ev.cancelled = true);
    reg.hooks.join.on(lobby::on_join);
    reg.hooks.leave.on(lobby::on_leave);
    reg.hooks.player_move.on(lobby::on_move);
    reg.hooks.interact.on(lobby::on_interact);
    reg.hooks.entity_interact.on(lobby::on_entity_interact);
    reg.hooks.inventory_click.on(lobby::on_inventory_click);
    reg.hooks.inventory_close.on(lobby::on_inventory_close);
    reg.hooks.tick.on(lobby::on_tick);
    register_common_commands(&mut reg.commands);
}

pub fn install_arena(reg: &mut Registry) {
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.chat.on(on_chat);
    reg.hooks.interact.on(on_interact);
    reg.hooks.entity_interact.on(on_entity_interact);
    reg.hooks.block_place.on(on_block_place);
    reg.hooks.bucket_use.on(on_bucket_use);
    reg.hooks.item_consume.on(on_item_consume);
    reg.hooks.block_break.on(on_block_break);
    reg.hooks.item_drop.on(on_item_drop);
    reg.hooks.item_pickup.on(on_item_pickup);
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.inventory_close.on(on_inventory_close);
    reg.hooks.player_move.on(on_player_move);
    reg.hooks.damage.add(Priority::High, true, on_damage);
    reg.hooks.death.on(on_death);
    reg.hooks.player_launch_projectile.on(on_launch_projectile);
    reg.hooks.explode.on(blast::on_explode);
    reg.hooks.entity_break_block.on(blast::on_entity_break_block);
    reg.hooks.tick.on(on_tick);
    register_common_commands(&mut reg.commands);
}

fn register_common_commands(tree: &mut CommandTree<CommandFn>) {
    for root in ["bw", "bedwars"] {
        let r = tree.literal(ROOT, root);
        let leave = tree.literal(r, "leave");
        tree.executes(leave, CommandFn(cmd_leave));
        let start = tree.literal(r, "start");
        tree.executes(start, CommandFn(cmd_start));
        let shop = tree.literal(r, "shop");
        tree.executes(shop, CommandFn(cmd_shop));
        let upgrades = tree.literal(r, "upgrades");
        tree.executes(upgrades, CommandFn(cmd_upgrades));
        let join = tree.literal(r, "join");
        let target = tree.argument(join, "target", Parser::Greedy);
        tree.executes(target, CommandFn(lobby::cmd_join));
    }
    let leave = tree.literal(ROOT, "leave");
    tree.executes(leave, CommandFn(cmd_leave));
    for name in ["again", "다시하기"] {
        let again = tree.literal(ROOT, name);
        tree.executes(again, CommandFn(|inst, player, _| play_again(inst, player)));
    }
    let shout = tree.literal(ROOT, "shout");
    let msg = tree.argument(shout, "message", Parser::Greedy);
    tree.executes(msg, CommandFn(cmd_shout));
    // `BedWars.java`: `/quests` (alias `퀘스트`) opens the BedWars quest & challenge screen.
    for root in ["quests", "퀘스트"] {
        let node = tree.literal(ROOT, root);
        tree.executes(node, CommandFn(cmd_quests));
    }
}

fn cmd_quests(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    meteus_hub::quests_ui::open(inst, player, "bedwars");
}

/// Reports a BedWars quest event (`MeteusQuests`) for the running match.
pub(crate) fn report_quest_event(inst: &mut Instance, player: Uuid, event: &str, amount: i32) {
    let Some(match_id) = inst.resource::<BedWarsGame>().map(|g| g.match_id) else {
        return;
    };
    report_quest_event_for(inst, player, event, amount, &match_id.to_string());
}

/// `Quests.progress` against a match id, followed by the completion feedback and the
/// `bedwars_exp` reward handler (`MeteusQuests` constructor: `BedWars.getLevelSupport().addXp`).
fn report_quest_event_for(inst: &mut Instance, player: Uuid, event: &str, amount: i32, game: &str) {
    let Some(hub) = inst.service::<SharedHub>() else {
        return;
    };
    let now = meteus_hub::runtime::now_ms();
    let completed = hub.lock().quest_event(player, event, amount, game, now);
    for quest in completed {
        if quest.rewards.bedwars_exp > 0 {
            hub.lock().bedwars_add_xp(player, quest.rewards.bedwars_exp);
        }
        meteus_hub::quests_ui::announce_completion(inst, player, &quest);
    }
}

fn cmd_leave(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    leave(inst, player);
}

/// One step back: from an arena to the BedWars lobby, from there to the main lobby.
pub(crate) fn leave(inst: &mut Instance, player: Uuid) {
    if inst.resource::<BedWarsGame>().is_some() {
        inst.transfer(player, "bwlobby");
    } else {
        let main = inst.service::<SharedHub>().and_then(|hub| {
            let now = meteus_hub::runtime::now_ms();
            hub.lock().router.choose_instance(InstanceRole::Lobby, 1, now)
        });
        inst.transfer(player, main.as_deref().unwrap_or("lobby-1"));
    }
}

/// "Play again": straight into another arena of the same mode. Only for those whose match is over.
fn play_again(inst: &mut Instance, player: Uuid) {
    let Some((group, over)) = inst.resource::<BedWarsGame>().map(|g| {
        let running = matches!(g.state, BwMatchState::Waiting | BwMatchState::Starting);
        let seated = g.state == BwMatchState::Playing
            && g.team_of
                .get(&player)
                .is_some_and(|&t| g.teams[t].alive.contains(&player));
        (g.arena.group, !running && !seated)
    }) else {
        return;
    };
    if over {
        lobby::join_group(inst, player, group);
    } else if let Some(m) = crate::lang::messages(inst) {
        inst.send_message(player, &m.get_in("bedwars", "again.not-now", &[]));
    }
}

/// The two ways on after a match, to click in chat (a spectator's client uses no items).
fn offer_next(inst: &Instance, player: Uuid) {
    if let Some(m) = crate::lang::messages(inst) {
        inst.send_message(player, &m.get_in("bedwars", "again.choice", &[]));
    }
}

fn cmd_start(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if !may_force_start(inst, player) {
        tell(inst, player, "cmd-start-no-perm", &[]);
        return;
    }
    let ok = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
        if matches!(g.state, BwMatchState::Waiting | BwMatchState::Starting) && !g.everyone.is_empty() {
            g.state = BwMatchState::Starting;
            g.timer_secs = g.timer_secs.min(5);
            g.forced_start = true;
            true
        } else {
            false
        }
    });
    if ok {
        inst.broadcast_message(&Component::text("관리자에 의해 곧 게임이 시작됩니다."));
    } else {
        inst.send_message(player, &Component::text("지금은 게임을 시작할 수 없습니다."));
    }
}

/// `bw.forcestart`: staff only. Without a hub (standalone tests) there are no ranks to check.
fn may_force_start(inst: &Instance, player: Uuid) -> bool {
    inst.service::<SharedHub>()
        .is_none_or(|hub| hub.lock().rank(player).is_staff())
}

/// Sends a language file message to one player.
pub(crate) fn tell(inst: &Instance, player: Uuid, key: &str, args: &[(&str, &str)]) {
    inst.send_message(player, &lang().get(key, args));
}

fn tell_all(inst: &Instance, key: &str, args: &[(&str, &str)]) {
    inst.broadcast_message(&lang().get(key, args));
}

/// Shows a title from the language file; `""` leaves a line empty. Times are fade in/stay/out ticks.
pub(crate) fn title(
    inst: &mut Instance,
    player: Uuid,
    title: (&str, &[(&str, &str)]),
    subtitle: (&str, &[(&str, &str)]),
    times: (i32, i32, i32),
) {
    let line = |(key, args): (&str, &[(&str, &str)])| {
        if key.is_empty() {
            Component::empty()
        } else {
            lang().get(key, args)
        }
    };
    if let Some(mut hud) = inst.hud(player) {
        hud.title(&line(title), &line(subtitle), times);
    }
}

pub(crate) fn is_living_participant(inst: &Instance, player: Uuid) -> bool {
    inst.game_mode(player) != Some(3)
        && inst.resource::<BedWarsGame>().is_some_and(|g| {
            g.state == BwMatchState::Playing
                && g.players
                    .get(&player)
                    .is_some_and(|ps| ps.respawn_timer_secs.is_none())
                && g.team_of
                    .get(&player)
                    .and_then(|&ti| g.teams.get(ti))
                    .is_some_and(|t| !t.eliminated && t.alive.contains(&player))
        })
}

/// How far from a keeper its menu works (vanilla's `stillValid` distance).
const KEEPER_RANGE: f64 = 8.0;

/// Whether the player stands at a shop or upgrade keeper of any team. The keepers are packets
/// only, so nothing else stops a modified client from trading across the map.
pub(crate) fn near_keeper(inst: &Instance, player: Uuid, menu: MenuKind) -> bool {
    let (Some(p), Some(g)) = (inst.position(player), inst.resource::<BedWarsGame>()) else {
        return false;
    };
    g.teams.iter().any(|t| {
        let at = match menu {
            MenuKind::UpgradesMain | MenuKind::Traps => t.def.upgrade.pos(),
            _ => t.def.shop.pos(),
        };
        (0..3).map(|a| (p[a] - at[a]).powi(2)).sum::<f64>() <= KEEPER_RANGE * KEEPER_RANGE
    })
}

fn cmd_shop(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if is_living_participant(inst, player) && near_keeper(inst, player, MenuKind::ShopMain) {
        shop::open_shop_menu(inst, player, None);
    }
}

fn cmd_upgrades(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if is_living_participant(inst, player) && near_keeper(inst, player, MenuKind::UpgradesMain) {
        upgrades::open_upgrades_menu(inst, player);
    }
}

fn cmd_shout(inst: &mut Instance, player: Uuid, parsed: &meteus_sim::commands::Parsed<CommandFn>) {
    let msg = parsed.str("message").trim().to_owned();
    if msg.is_empty() {
        return;
    }
    let Some((wait, name, color)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let color = g.teams[*g.team_of.get(&player)?].def.color;
        let (now, cooldown) = (g.elapsed_secs, g.config.shout_cooldown_secs);
        let ps = g.players.get_mut(&player)?;
        let ready = if ps.last_shout_secs > 0 {
            ps.last_shout_secs + cooldown
        } else {
            0
        };
        if now >= ready {
            ps.last_shout_secs = now.max(1);
        }
        Some((ready.saturating_sub(now), ps.name.clone(), color))
    }) else {
        return;
    };
    if wait > 0 {
        inst.send_message(
            player,
            &Component::text(format!("외치기는 {wait}초 후에 다시 사용할 수 있습니다.")),
        );
        return;
    }
    let line = chat_line("format-chat-global", Some(color), &name, &msg);
    // The network's mute, filter and block rules apply to a shout, too.
    match inst.service::<SharedHub>() {
        Some(hub) => hub
            .lock()
            .send_chat(player, &msg, Channel::Global, &inst.players(), Some(line)),
        None => inst.broadcast_message(&line),
    }
}

/// A chat line of the language file. The message itself is appended as plain text, so players
/// cannot write color codes.
fn chat_line(key: &str, team: Option<TeamColor>, name: &str, message: &str) -> Component {
    let tag = team.map_or_else(String::new, |c| format!("{}[{}]", c.code(), c.korean()));
    let args = [
        ("level", ""),
        ("vPrefix", ""),
        ("vSuffix", ""),
        ("team", tag.as_str()),
        ("player", name),
        ("message", ""),
    ];
    lang().get(key, &args).append(Component::text(message))
}

// ========================================================================= Hooks

/// Clears everything a player carries in from elsewhere or out of a match.
pub(crate) fn clean_player(inst: &mut Instance, player: Uuid) {
    inst.close_inventory(player);
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
    inst.replace_ender_chest(player, Vec::new());
    inst.clear_player_effects(player);
    inst.set_hide_armor(player, false);
    inst.set_allow_flight(player, false);
    inst.set_team(player, None);
    inst.set_health(player, 20.0);
    inst.set_food(player, 20, 20.0);
}

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    let name = inst.player_name(player).unwrap_or("Player").to_owned();
    clean_player(inst, player);

    // 300 s rejoin reservation of a running match.
    let reserved = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| g.state == BwMatchState::Playing && g.rejoined_wait.contains_key(&player));
    if reserved && try_rejoin_player(inst, player) {
        lobby::publish(inst);
        return;
    }

    let quick_buy = shop::saved_quick_buy(inst, player);
    let Some((wait_loc, participant, on, max)) = inst.resource_mut::<BedWarsGame>().map(|g| {
        let max_players = g.teams.len() * g.arena.max_in_team;
        let participant = matches!(g.state, BwMatchState::Waiting | BwMatchState::Starting)
            && (max_players == 0 || g.everyone.len() < max_players);
        g.players.entry(player).or_insert_with(|| {
            let mut ps = BwPlayerState::new(name.clone(), &g.shop);
            if let Some(saved) = &quick_buy {
                ps.quick_buy = shop::read_quick_buy(saved, &g.shop);
            }
            ps
        });
        if participant {
            g.everyone.insert(player);
            if !g.join_order.contains(&player) {
                g.join_order.push(player);
            }
            if g.state == BwMatchState::Waiting && g.everyone.len() >= g.arena.min_players {
                g.state = BwMatchState::Starting;
                g.forced_start = false;
                g.timer_secs = g.config.countdown_regular;
            }
            if g.state == BwMatchState::Starting {
                if max_players > 0 && g.everyone.len() >= max_players {
                    g.timer_secs = g.timer_secs.min(g.config.countdown_shortened);
                } else if max_players > 0 && g.everyone.len() * 2 >= max_players {
                    g.timer_secs = g.timer_secs.min(g.config.countdown_half);
                }
            }
        }
        (g.arena.waiting, participant, g.everyone.len(), max_players)
    }) else {
        return;
    };

    inst.set_game_mode_of(player, if participant { 2 } else { 3 });
    inst.teleport(player, wait_loc.pos(), Some((wait_loc.yaw, wait_loc.pitch)));
    if participant {
        tell_all(
            inst,
            "cmd-join-success",
            &[
                ("player", &name),
                ("on", &on.to_string()),
                ("max", &max.to_string()),
            ],
        );
        specials::give_team_selector(inst, player);
        let leave = crate::lang::messages(inst).map_or_else(
            || Component::text("나가기"),
            |m| m.get_in("bedwars", "item.leave", &[]),
        );
        if let Some(id) = inst.item_table().get("minecraft:red_bed")
            && let Some(inv) = inst.inventory_mut(player)
        {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::ItemName(leave));
            inv.items[8] = st;
        }
    }
    board::update_arena(inst);
    lobby::publish(inst);
}

/// Brings a disconnected participant back while their bed stands. Consumes the reservation.
pub fn try_rejoin_player(inst: &mut Instance, player: Uuid) -> bool {
    let Some((color, name, arena, respawn_secs, wait_loc, ender)) =
        inst.resource_mut::<BedWarsGame>().and_then(|g| {
            if g.state != BwMatchState::Playing {
                return None;
            }
            let (ti, exp) = g.rejoined_wait.remove(&player)?;
            let t = g.teams.get_mut(ti)?;
            if g.elapsed_secs > exp || t.eliminated || t.bed_destroyed {
                return None;
            }
            t.members.insert(player);
            t.alive.insert(player);
            let color = t.def.color;
            g.everyone.insert(player);
            g.team_of.insert(player, ti);
            let secs = g.config.player_respawn_secs.max(1);
            let ps = g.players.get_mut(&player)?;
            ps.respawn_timer_secs = Some(secs);
            Some((
                color,
                ps.name.clone(),
                g.arena.display_name.clone(),
                secs,
                g.arena.waiting,
                std::mem::take(&mut ps.ender_chest),
            ))
        })
    else {
        return false;
    };
    let team = inst
        .resource::<BedWarsGame>()
        .and_then(|g| g.teams.iter().find(|t| t.def.color == color))
        .map(|t| t.def.name.clone());
    inst.set_team(player, team);
    inst.replace_ender_chest(player, ender);
    inst.set_game_mode_of(player, 3);
    inst.teleport(player, wait_loc.pos(), None);
    tell(inst, player, "cmd-rejoin-allowed", &[("arena", &arena)]);
    sounds::play(inst, player, "rejoin-allowed");
    tell_all(inst, "cmd-rejoin-player-reconnected", &[("player", &name)]);
    show_respawn_timer(inst, player, respawn_secs);
    true
}

fn show_respawn_timer(inst: &mut Instance, player: Uuid, secs: u64) {
    let time = secs.to_string();
    let args: &[(&str, &str)] = &[("time", &time)];
    title(
        inst,
        player,
        ("player-respawn-title", &[]),
        ("player-respawn-subtitle", args),
        (0, 25, 5),
    );
    tell(inst, player, "player-respawn-timer-chat", args);
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    board::forget(inst, player);
    inst.close_inventory(player);
    let fighting = is_living_participant(inst, player);
    if fighting && combat_killer(inst, player, None, Death::Quit).is_some() {
        let loot = take_loot(inst, player);
        if let Some(pos) = inst.position(player) {
            drop_all(inst, pos, loot);
        }
        record_kill(inst, player, None, Death::Quit);
    }
    let ender = inst.replace_ender_chest(player, Vec::new());
    let mut stopped = false;
    let mut left_match = false;
    let mut reserve = None;
    let name = inst.player_name(player).unwrap_or_default().to_owned();
    inst.resource_scope(|inst, g: &mut BedWarsGame| g.npcs.forget(inst, player));
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.everyone.remove(&player);
        g.join_order.retain(|&u| u != player);
        g.team_choices.remove(&player);
        g.pending_heal.remove(&player);
        if let Some(ti) = g.team_of.get(&player).copied()
            && g.state == BwMatchState::Playing
        {
            left_match = true;
            let was_alive = g.teams[ti].alive.remove(&player);
            if let Some(ps) = g.players.get_mut(&player) {
                ps.respawn_timer_secs = None;
                ps.tracker_team = None;
                if g.teams[ti].bed_destroyed {
                    ps.final_deaths += u32::from(was_alive);
                } else {
                    ps.ender_chest = ender;
                    let secs = g.config.rejoin_time_secs;
                    g.rejoined_wait.insert(player, (ti, g.elapsed_secs + secs));
                    reserve = Some(secs);
                }
            }
            if g.teams[ti].alive.is_empty() && g.teams[ti].bed_destroyed {
                g.eliminate(ti);
            }
        } else if g.state == BwMatchState::Starting
            && (g.everyone.is_empty() || (!g.forced_start && g.everyone.len() < g.arena.min_players))
        {
            g.stop_countdown();
            stopped = true;
        }
    }
    clean_player(inst, player);
    if let Some(secs) = reserve
        && let Some(hub) = inst.service::<SharedHub>()
    {
        let ttl = i64::try_from(secs).unwrap_or(300) * 1000;
        hub.lock().router.set_rejoin(
            player,
            inst.name(),
            "배드워즈",
            ttl,
            meteus_hub::runtime::now_ms(),
        );
    }
    if stopped {
        announce_stopped(inst);
    }
    if reserve.is_some() {
        // Their team still stands, so the others wonder where they are.
        tell_all(inst, "cmd-rejoin-player-left", &[("player", &name)]);
    }
    if left_match {
        check_match_winner(inst);
    }
    lobby::publish(inst);
}

fn announce_stopped(inst: &mut Instance) {
    tell_all(inst, "arena-countdown-stopped", &[]);
    for u in inst.players() {
        title(
            inst,
            u,
            ("", &[]),
            ("arena-countdown-stopped-subtitle", &[]),
            (0, 40, 10),
        );
    }
}

/// A click on a shop or upgrade keeper.
fn on_entity_interact(inst: &mut Instance, ev: &mut hk::EntityInteract) {
    let tick = inst.ticks();
    let Some((menu, fresh)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        let menu = *g.npc_menus.get(&ev.entity_id)?;
        Some((menu, g.npcs.click(ev.player, tick)))
    }) else {
        return;
    };
    ev.cancelled = true;
    if !fresh || !is_living_participant(inst, ev.player) || !near_keeper(inst, ev.player, menu) {
        return;
    }
    if menu == MenuKind::UpgradesMain {
        upgrades::open_upgrades_menu(inst, ev.player);
    } else {
        shop::open_shop_menu(inst, ev.player, None);
    }
}

fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    let Some((state, ti, pname, color)) = inst.resource::<BedWarsGame>().map(|g| {
        let pname = g
            .players
            .get(&player)
            .map_or("Player", |p| p.name.as_str())
            .to_owned();
        let ti = g.team_of.get(&player).copied();
        let color = ti.and_then(|i| g.teams.get(i)).map(|t| t.def.color);
        (g.state, ti, pname, color)
    }) else {
        return;
    };
    // Waiting / Starting / Ending keep the vanilla instance chat.
    if state != BwMatchState::Playing {
        return;
    }
    // Party and friend chat stay what they are during a match.
    if !mg::in_local_chat(inst, player) {
        return;
    }
    ev.cancelled = true;
    if is_living_participant(inst, player) {
        let recipients: Vec<Uuid> = inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
            ti.and_then(|i| g.teams.get(i))
                .map(|t| t.members.iter().copied().collect())
                .unwrap_or_default()
        });
        let line = chat_line("format-chat-team", color, &pname, &ev.message);
        say_to(inst, player, &ev.message, line, &recipients);
        return;
    }
    // Dead / eliminated / reconnecting participants talk with spectators only.
    let line = chat_line("format-chat-spectator", None, &pname, &ev.message);
    let mut watching = inst.players();
    watching.retain(|&u| inst.game_mode(u) == Some(3));
    say_to(inst, player, &ev.message, line, &watching);
}

/// Match chat for some of the players here. The network's mute, filter and block rules hold.
fn say_to(inst: &Instance, player: Uuid, message: &str, line: Component, to: &[Uuid]) {
    match inst.service::<SharedHub>() {
        Some(hub) => hub
            .lock()
            .send_chat(player, message, Channel::Team, to, Some(line)),
        None => to.iter().for_each(|&u| inst.send_message(u, &line)),
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    let selected_slot = inst.inventory(player).map(|inv| inv.selected).unwrap_or(0);
    let used_name = inst
        .inventory(player)
        .map(|inv| {
            inst.item_table()
                .info(inv.items[hand_slot(inv.selected, ev.hand)].item)
                .name
                .clone()
        })
        .unwrap_or_default();

    let Some(state) = inst.resource::<BedWarsGame>().map(|g| g.state) else {
        return;
    };
    if matches!(state, BwMatchState::Waiting | BwMatchState::Starting) {
        if matches!(
            ev.action,
            hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
        ) {
            if selected_slot == 4 && used_name.ends_with("_wool") {
                ev.cancelled = true;
                specials::open_team_selector(inst, player);
            } else if selected_slot == 8 && used_name == "minecraft:red_bed" {
                ev.cancelled = true;
                leave(inst, player);
            }
        }
        return;
    }

    if state == BwMatchState::Ending {
        match mg::tool_action(inst, ev).as_deref() {
            Some("again") => play_again(inst, player),
            Some("leave") => leave(inst, player),
            _ => {}
        }
        ev.cancelled = true;
        return;
    }
    if !is_living_participant(inst, player) {
        return;
    }

    // Block vanilla utility stations during BedWars (config.yml:91-96).
    if ev.action == hk::InteractAction::RightClickBlock
        && let Some(pos) = ev.pos
    {
        let bname = inst.block_table().block_of(inst.block(pos)).name.as_str();
        if matches!(
            bname,
            "minecraft:crafting_table"
                | "minecraft:enchanting_table"
                | "minecraft:furnace"
                | "minecraft:brewing_stand"
                | "minecraft:anvil"
                | "minecraft:chipped_anvil"
                | "minecraft:damaged_anvil"
        ) {
            ev.cancelled = true;
            return;
        }
        if matches!(bname, "minecraft:chest" | "minecraft:trapped_chest")
            && !may_open_chest(inst, player, pos)
        {
            ev.cancelled = true;
            tell(inst, player, "interact-cant-open-chest", &[]);
            return;
        }
    }

    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) {
        return;
    }

    match used_name.as_str() {
        "minecraft:fire_charge" => {
            ev.cancelled = true;
            fire_bedwars_fireball(inst, player, ev.hand);
        }
        "minecraft:iron_golem_spawn_egg" => {
            ev.cancelled = true;
            let spawn_pos = ev
                .pos
                .map(|b| [b.x as f64 + 0.5, b.y as f64 + 1.0, b.z as f64 + 0.5])
                .or_else(|| inst.position(player))
                .unwrap_or([0.0, 65.0, 0.0]);
            take_one(inst, player, ev.hand);
            specials::spawn_dream_defender(inst, player, spawn_pos);
        }
        "minecraft:compass" => {
            ev.cancelled = true;
            specials::open_compass_menu(inst, player);
        }
        _ => {}
    }
}

fn hand_slot(selected: usize, hand: i32) -> usize {
    if hand == 1 {
        meteus_sim::menu::OFFHAND
    } else {
        selected
    }
}

fn take_one(inst: &mut Instance, player: Uuid, hand: i32) {
    if let Some(inv) = inst.inventory_mut(player) {
        let slot = hand_slot(inv.selected, hand);
        if inv.items[slot].count > 1 {
            inv.items[slot].count -= 1;
        } else {
            inv.items[slot] = ItemStack::EMPTY;
        }
    }
}

/// A chest on another team's island opens only once that team is out.
fn may_open_chest(inst: &Instance, player: Uuid, pos: BlockPos) -> bool {
    inst.resource::<BedWarsGame>().is_none_or(|g| {
        let own = g.team_of.get(&player).copied();
        let r2 = g.arena.island_radius * g.arena.island_radius;
        g.teams.iter().enumerate().all(|(i, t)| {
            let s = t.def.spawn;
            let d2 = (s.x - f64::from(pos.x)).powi(2)
                + (s.y - f64::from(pos.y)).powi(2)
                + (s.z - f64::from(pos.z)).powi(2);
            Some(i) == own || d2 > r2 || (t.alive.is_empty() && t.bed_destroyed)
        })
    })
}

/// Water and lava follow the block placing rules, and the empty bucket disappears.
fn on_bucket_use(inst: &mut Instance, ev: &mut hk::BucketUse) {
    let ok = is_living_participant(inst, ev.player)
        && inst
            .resource::<BedWarsGame>()
            .is_some_and(|g| g.may_build(ev.pos));
    if !ok {
        ev.cancelled = true;
    }
    ev.keep_bucket = false;
}

/// Shop potions work for the configured time and leave no bottle; magic milk blocks traps.
fn on_item_consume(inst: &mut Instance, ev: &mut hk::ItemConsume) {
    let player = ev.player;
    if !is_living_participant(inst, player) {
        return;
    }
    let milk = inst.item_table().info(ev.item.item).name == "minecraft:milk_bucket";
    let effects = inst
        .resource::<BedWarsGame>()
        .and_then(|g| shop::potion_effects(&g.shop, &ev.item));
    if !milk && effects.is_none() {
        return;
    }
    ev.cancelled = true;
    take_one(inst, player, ev.hand);
    if milk {
        if let Some(g) = inst.resource_mut::<BedWarsGame>()
            && let Some(ps) = g.players.get_mut(&player)
        {
            ps.milk_until_secs = g.elapsed_secs + 30;
        }
        inst.send_message(
            player,
            &Component::text("마법 우유 효과로 30초간 함정에 면역이 됩니다!"),
        );
    }
    for (effect, ticks, amplifier) in effects.unwrap_or_default() {
        inst.add_effect(player, &effect, amplifier, ticks);
    }
}

fn fire_bedwars_fireball(inst: &mut Instance, player: Uuid, hand: i32) {
    let now = inst.ticks();
    let Some(power) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        let ps = g.players.get_mut(&player)?;
        if ps.last_fireball_tick > 0 && now < ps.last_fireball_tick + g.config.fireball_cooldown_ticks {
            return None;
        }
        ps.last_fireball_tick = now;
        Some(g.config.fireball_explosion_size)
    }) else {
        return;
    };
    take_one(inst, player, hand);
    let pos = inst.position(player).unwrap_or([0.0, 65.0, 0.0]);
    let (yaw, pitch) = inst.rotation(player).unwrap_or((0.0, 0.0));
    let (yr, pr) = (yaw.to_radians(), pitch.to_radians());
    let dir = [
        (-yr.sin() * pr.cos()) as f64,
        (-pr.sin()) as f64,
        (yr.cos() * pr.cos()) as f64,
    ];
    let eye = [
        pos[0] + dir[0] * 0.8,
        pos[1] + 1.5 + dir[1] * 0.8,
        pos[2] + dir[2] * 0.8,
    ];
    inst.spawn_fireball(player, eye, dir, power);
}

fn on_block_place(inst: &mut Instance, ev: &mut hk::BlockPlace) {
    let player = ev.player;
    let bname = inst.block_table().block_of(ev.state).name.clone();
    let Some((allowed, auto_tnt, fuse)) = inst.resource::<BedWarsGame>().map(|g| {
        (
            g.may_build(ev.pos),
            g.config.tnt_auto_ignite,
            g.config.tnt_fuse_ticks,
        )
    }) else {
        return;
    };
    if !allowed || !is_living_participant(inst, player) {
        ev.cancelled = true;
        tell(inst, player, "interact-cant-place", &[]);
        return;
    }
    if bname == "minecraft:tnt" && auto_tnt {
        ev.cancelled = true;
        take_one(inst, player, ev.hand);
        inst.spawn_tnt(
            [ev.pos.x as f64 + 0.5, ev.pos.y as f64, ev.pos.z as f64 + 0.5],
            Some(player),
            Some(fuse),
        );
        return;
    }
    if bname == "minecraft:chest" {
        ev.cancelled = true;
        take_one(inst, player, ev.hand);
        specials::start_popup_tower(inst, player, ev.pos);
        return;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.placed_blocks.insert(ev.pos);
    }
    if bname == "minecraft:sponge" {
        specials::start_sponge(inst, ev.pos);
    }
}

fn on_block_break(inst: &mut Instance, ev: &mut hk::BlockBreak) {
    let player = ev.player;
    let st = inst.block(ev.pos);
    let bname = inst.block_table().block_of(st).name.clone();
    if bname.ends_with("_bed") {
        // Beds never break as blocks: an enemy bed is destroyed as a whole, anything else stays.
        ev.cancelled = true;
        if !is_living_participant(inst, player) {
            return;
        }
        let Some((owner, own)) = inst.resource::<BedWarsGame>().and_then(|g| {
            let owner = g.bed_owner(ev.pos)?;
            Some((owner, g.team_of.get(&player) == Some(&owner)))
        }) else {
            return;
        };
        if own {
            tell(inst, player, "interact-cant-destroy-bed", &[]);
        } else {
            destroy_bed_at(inst, Some(player), owner, ev.pos);
        }
        return;
    }

    let ok = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
        if g.state != BwMatchState::Playing {
            return false;
        }
        g.placed_blocks.remove(&ev.pos) || g.arena.allow_map_break
    });
    if !ok {
        ev.cancelled = true;
        tell(inst, player, "interact-cant-break", &[]);
    }
}

/// Removes both halves of a team's bed without drops.
fn remove_bed_blocks(inst: &mut Instance, pos: BlockPos) {
    let halves =
        [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].map(|(x, z)| BlockPos::new(pos.x + x, pos.y, pos.z + z));
    for bp in halves {
        if inst.block_table().block_of(inst.block(bp)).name.ends_with("_bed") {
            inst.place(bp, BlockState::AIR);
        }
    }
}

/// Destroys a team's bed: by a player, or silently by the timeline event.
fn destroy_bed_at(inst: &mut Instance, breaker: Option<Uuid>, team_idx: usize, pos: BlockPos) {
    let Some((color, breaker_info, grant)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let t = g.teams.get_mut(team_idx)?;
        // The bed of a team that ran out of time to come back is worth nothing.
        if t.bed_destroyed || t.eliminated {
            return None;
        }
        t.bed_destroyed = true;
        let color = t.def.color;
        if t.alive.is_empty() {
            g.eliminate(team_idx);
        }
        let (xp, coin) = (g.xp_rewards.bed_destroyed, g.money_rewards.bed_destroyed);
        let reference = format!("{}:bed:{team_idx}", g.match_id);
        let mut info = None;
        let mut grant = None;
        if let Some(u) = breaker {
            let own = g.team_of.get(&u).and_then(|&i| g.teams.get(i));
            let own_color = own.map_or("&7", |t| t.def.color.code());
            if let Some(ps) = g.players.get_mut(&u) {
                ps.beds_broken += 1;
                ps.xp_earned += xp;
                ps.coins_earned += coin;
                info = Some((ps.name.clone(), own_color));
                grant = Some((u, coin, reference));
            }
        }
        Some((color, info, grant))
    }) else {
        return;
    };
    remove_bed_blocks(inst, pos);
    apply_hub_coin_changes(inst, grant);
    // `MeteusQuests.onBed`: the breaker reports `bedwars:bed_break`.
    if let Some(u) = breaker {
        report_quest_event(inst, u, "bedwars:bed_break", 1);
    }
    if let Some((name, code)) = breaker_info {
        let args = [
            ("TeamColor", color.code()),
            ("TeamName", color.korean()),
            ("PlayerColor", code),
            ("PlayerName", name.as_str()),
        ];
        for u in inst.players() {
            let own = inst
                .resource::<BedWarsGame>()
                .is_some_and(|g| g.teams[team_idx].members.contains(&u));
            if own {
                tell(inst, u, "interact-bed-destroy-team", &args);
                title(
                    inst,
                    u,
                    ("interact-bed-destroy-title", &[]),
                    ("interact-bed-destroy-subtitle", &[]),
                    (0, 40, 10),
                );
                sounds::play(inst, u, "bed-destroy-own");
            } else {
                tell(inst, u, "interact-bed-destroy-chat", &args);
                sounds::play(inst, u, "bed-destroy");
            }
        }
    }
    check_match_winner(inst);
}

/// Whether at least one item of `stack` fits: without room the pickup does not happen.
fn has_room(inst: &Instance, player: Uuid, stack: &ItemStack) -> bool {
    let table = inst.item_table();
    inst.inventory(player).is_some_and(|inv| {
        inv.items[..36]
            .iter()
            .any(|s| s.is_empty() || (s.item == stack.item && s.count < s.max_stack_size(table)))
    })
}

/// Tools and the compass stay with their owner: they come back on death anyway.
fn is_bound_item(name: &str) -> bool {
    name.ends_with("_pickaxe")
        || name.ends_with("_axe")
        || matches!(
            name,
            "minecraft:shears" | "minecraft:compass" | "minecraft:wooden_sword"
        )
}

fn on_item_drop(inst: &mut Instance, ev: &mut hk::ItemDrop) {
    let bound = is_bound_item(&inst.item_table().info(ev.stack.item).name);
    if bound || !is_living_participant(inst, ev.player) || specials::is_over_void_5_blocks(inst, ev.player) {
        ev.cancelled = true;
        return;
    }
    if inst.item_table().info(ev.stack.item).name.ends_with("_sword") {
        shop::ensure_sword(inst, ev.player);
    }
}

fn on_item_pickup(inst: &mut Instance, ev: &mut hk::ItemPickup) {
    if ev.cancelled || ev.stack.count <= 0 || !has_room(inst, ev.player, &ev.stack) {
        return;
    }
    // Only what a generator made is shared and counts as collected; a thrown stack does not.
    let generated = inst
        .resource_mut::<BedWarsGame>()
        .is_some_and(|g| g.gen_rt.items.remove(&ev.item_entity));
    if !generated {
        return;
    }
    specials::handle_gen_split(inst, ev.player, &ev.stack);
    // `MeteusQuests.onCollect`: generator items report `bedwars:collect:<MATERIAL>` with the
    // picked-up amount (`stack.getType().name()`).
    let material = match inst.item_table().info(ev.stack.item).name.as_str() {
        "minecraft:iron_ingot" => Some("IRON_INGOT"),
        "minecraft:gold_ingot" => Some("GOLD_INGOT"),
        "minecraft:diamond" => Some("DIAMOND"),
        "minecraft:emerald" => Some("EMERALD"),
        _ => None,
    };
    let Some(material) = material else {
        return;
    };
    if is_living_participant(inst, ev.player) {
        report_quest_event(
            inst,
            ev.player,
            &format!("bedwars:collect:{material}"),
            ev.stack.count,
        );
    }
}

/// Opens a game menu and remembers which one it is.
pub(crate) fn open_game_menu(
    inst: &mut Instance,
    player: Uuid,
    kind: MenuKind,
    title: Component,
    slots: Vec<ItemStack>,
) {
    let rows = (slots.len() / 9) as u8;
    if let Some(id) = inst.open_display_menu(player, rows, title, slots)
        && let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some((kind, id));
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let Some((state, menu)) = inst.resource::<BedWarsGame>().map(|g| {
        let menu = g.players.get(&ev.player).and_then(|p| p.active_menu);
        (g.state, menu.filter(|(_, id)| *id == ev.container))
    }) else {
        return;
    };
    let Some((kind, _)) = menu else {
        if state != BwMatchState::Playing || moves_fixed_item(inst, ev) {
            ev.cancelled = true;
        }
        return;
    };
    ev.cancelled = true;
    let Ok(slot) = usize::try_from(ev.slot) else {
        return;
    };
    if !shop::is_buy_click(ev.click) || slot >= inst.menu_items(ev.player).map_or(0, <[_]>::len) {
        return;
    }
    let (player, shift) = (ev.player, ev.click == ClickType::QuickMove);
    match kind {
        MenuKind::TeamSelector => specials::choose_team(inst, player, slot),
        _ if !is_living_participant(inst, player) => {}
        // Knocked away (or walked off) with the menu still open.
        MenuKind::ShopMain
        | MenuKind::ShopCategory(_)
        | MenuKind::QuickBuyAdd
        | MenuKind::UpgradesMain
        | MenuKind::Traps
            if !near_keeper(inst, player, kind) =>
        {
            inst.close_inventory(player);
        }
        MenuKind::ShopMain => shop::handle_shop_click(inst, player, slot, None, shift),
        MenuKind::ShopCategory(ci) => shop::handle_shop_click(inst, player, slot, Some(ci), shift),
        MenuKind::QuickBuyAdd => shop::handle_add_click(inst, player, slot),
        MenuKind::UpgradesMain => upgrades::handle_upgrades_click(inst, player, slot),
        MenuKind::Traps => upgrades::handle_traps_click(inst, player, slot),
        _ => specials::handle_compass_click(inst, player, kind, slot),
    }
}

/// Clicks a match does not allow in ordinary inventories: worn armor and the crafting result
/// stay put, and tools cannot go into a chest.
fn moves_fixed_item(inst: &Instance, ev: &hk::InventoryClick) -> bool {
    if ev.container == 0 {
        return (0..=8).contains(&ev.slot);
    }
    let Some(inv) = inst.inventory(ev.player) else {
        return false;
    };
    let bound = |slot: usize| {
        inv.items
            .get(slot)
            .is_some_and(|s| !s.is_empty() && is_bound_item(&inst.item_table().info(s.item).name))
    };
    let top = inst.menu_items(ev.player).map_or(0, <[_]>::len) as i16;
    // Below the container: main inventory rows (9..36), then the hotbar.
    let clicked = match ev.slot - top {
        n @ 0..27 => bound(n as usize + 9),
        n @ 27..36 => bound(n as usize - 27),
        _ => false,
    };
    let swapped = ev.click == ClickType::Swap && usize::try_from(ev.button).is_ok_and(bound);
    clicked || swapped
}

fn on_inventory_close(inst: &mut Instance, ev: &mut hk::InventoryClose) {
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&ev.player)
        && ps.active_menu.is_some_and(|(_, id)| id == ev.container)
    {
        ps.active_menu = None;
    }
    if is_living_participant(inst, ev.player) {
        shop::ensure_sword(inst, ev.player);
    }
}

fn on_player_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let Some(back) = inst
        .resource::<BedWarsGame>()
        .filter(|g| ev.to[1] <= g.arena.y_kill_height)
        .map(|g| {
            let home = (g.state == BwMatchState::Ending)
                .then(|| Some(g.teams[*g.team_of.get(&player)?].def.spawn))
                .flatten();
            home.unwrap_or(g.arena.waiting)
        })
    else {
        return;
    };
    if is_living_participant(inst, player) {
        handle_player_killed(inst, player, None, Death::Void);
    } else {
        // The waiting room and spectators have no floor either; after the match it is gone.
        inst.teleport(player, back.pos(), Some((back.yaw, back.pitch)));
    }
}

fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    let now = inst.ticks();
    if ev.damage_type == "minecraft:explosion" || ev.damage_type == "minecraft:player_explosion" {
        // Handled cleanly with BedWars blast/knockback rules in blast::on_explode.
        ev.cancelled = true;
        return;
    }
    let cancel_reason = inst.resource::<BedWarsGame>().is_some_and(|g| {
        if g.state != BwMatchState::Playing || !g.team_of.contains_key(&ev.victim) {
            return true;
        }
        // Shots fired before the shooter died do not count while they wait to respawn.
        if ev
            .attacker
            .and_then(|a| g.players.get(&a))
            .is_some_and(|ps| ps.respawn_timer_secs.is_some())
        {
            return true;
        }
        if g.players
            .get(&ev.victim)
            .is_some_and(|ps| now < ps.spawn_invuln_until_tick)
        {
            return true;
        }
        // TNT/fireball explosion damage is applied as `minecraft:magic` and follows the
        // configurable teammate-damage values; other same-team damage stays blocked.
        if let Some(att) = ev.attacker
            && g.team_of.get(&att) == g.team_of.get(&ev.victim)
            && ev.damage_type != "minecraft:magic"
        {
            return true;
        }
        false
    });
    if cancel_reason {
        ev.cancelled = true;
        return;
    }

    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        if let Some(att) = ev.attacker {
            let enemy = g.team_of.get(&att) != g.team_of.get(&ev.victim);
            // Attacking gives up the attacker's own spawn protection.
            if let Some(ps) = g.players.get_mut(&att).filter(|_| enemy) {
                ps.spawn_invuln_until_tick = 0;
            }
            if let Some(ps) = g.players.get_mut(&ev.victim).filter(|_| enemy) {
                ps.last_hit = Some((att, now));
            }
        }
        if let Some(ps) = g.players.get_mut(&ev.victim) {
            ps.last_damage.clone_from(&ev.damage_type);
        }
    }
    if ev.attacker.is_some() && inst.has_effect(ev.victim, "minecraft:invisibility") {
        inst.remove_effect(ev.victim, "minecraft:invisibility");
        inst.set_hide_armor(ev.victim, false);
        tell(inst, ev.victim, "interact-invisibility-removed-damaged", &[]);
    }
}

fn on_death(inst: &mut Instance, ev: &mut hk::PlayerDeath) {
    ev.cancelled = true;
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        // A cancelled death leaves the player at 1 health; restore them next tick.
        g.pending_heal.insert(ev.player);
    }
    handle_player_killed(inst, ev.player, ev.killer, Death::Damage);
}

fn on_launch_projectile(inst: &mut Instance, ev: &mut hk::PlayerLaunchProjectile) {
    let item_name = inst.item_table().info(ev.item.item).name.as_str();
    match item_name {
        "minecraft:egg" => specials::start_egg_bridge(inst, ev.player, ev.projectile),
        "minecraft:snowball" => specials::track_thrown(inst, ev.player, ev.projectile, true),
        "minecraft:ender_pearl" => specials::track_thrown(inst, ev.player, ev.projectile, false),
        "minecraft:ice_ball" => {
            let ticks = inst
                .resource::<BedWarsGame>()
                .map_or(0, |g| g.shop.ice_ball_cooldown_ticks);
            inst.set_cooldown(ev.player, ev.item.item, ticks);
        }
        _ => {}
    }
}

fn on_tick(inst: &mut Instance, _ev: &mut hk::Tick) {
    let heals: Vec<Uuid> = inst
        .resource_mut::<BedWarsGame>()
        .map(|g| g.pending_heal.drain().collect())
        .unwrap_or_default();
    for u in heals {
        inst.set_health(u, 20.0);
    }

    // 1. Always sync invisibility armor hiding state when invisibility potion is active/expired.
    let players = inst.players();
    for &u in &players {
        let has_invis = inst.has_effect(u, "minecraft:invisibility");
        let hidden = inst.is_armor_hidden(u);
        if has_invis != hidden {
            inst.set_hide_armor(u, has_invis);
        }
    }

    // 2. Per-tick specials & generators during Playing.
    let is_playing = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| g.state == BwMatchState::Playing);
    if is_playing {
        specials::tick_towers(inst);
        specials::tick_egg_bridges(inst);
        specials::tick_thrown(inst);
        specials::tick_sponges(inst);
        specials::tick_temp_mobs(inst);
        tick_generators(inst);
        if inst.ticks().is_multiple_of(5) {
            specials::tick_compass_tracking(inst);
        }
    }

    inst.resource_scope(|inst, g: &mut BedWarsGame| g.npcs.sync(inst));

    // 3. 1-second cadence.
    let run_second = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
        g.tick_accum += 1;
        if g.tick_accum >= 20 {
            g.tick_accum = 0;
            true
        } else {
            false
        }
    });
    if !run_second {
        return;
    }

    let state = inst.resource::<BedWarsGame>().map(|g| g.state);
    match state {
        Some(BwMatchState::Waiting) => send_strays_home(inst),
        Some(BwMatchState::Starting) => tick_countdown(inst),
        Some(BwMatchState::Playing) => {
            tick_playing_second(inst);
        }
        Some(BwMatchState::Ending) => {
            let close_now = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
                g.timer_secs = g.timer_secs.saturating_sub(1);
                g.timer_secs == 0
            });
            let left = inst.resource::<BedWarsGame>().map_or(0, |g| g.timer_secs);
            if let Some(m) = crate::lang::messages(inst).filter(|_| left > 0) {
                let seconds = [("seconds", Placeholder::text(left))];
                let line = m.get_in("bedwars", "again.bar", &seconds);
                for u in inst.players() {
                    mg::action_bar(inst, u, &line);
                }
            }
            if close_now {
                let players = inst.players();
                inst.resource_scope(|inst, g: &mut BedWarsGame| {
                    g.reset_for_next_match(inst);
                });
                for u in players {
                    clean_player(inst, u);
                    board::forget(inst, u);
                    inst.transfer(u, "bwlobby");
                }
            }
        }
        None => {}
    }
    board::update_arena(inst);
    lobby::publish(inst);
}

/// Players still here after a reset take no part in the next match; their transfer is repeated
/// in case the hub could not move them the first time.
fn send_strays_home(inst: &mut Instance) {
    let strays: Vec<Uuid> = {
        let players = inst.players();
        let Some(g) = inst.resource_mut::<BedWarsGame>() else {
            return;
        };
        g.elapsed_secs += 1;
        if !g.elapsed_secs.is_multiple_of(10) {
            return;
        }
        players.into_iter().filter(|u| !g.everyone.contains(u)).collect()
    };
    for u in strays {
        inst.transfer(u, "bwlobby");
    }
}

fn tick_countdown(inst: &mut Instance) {
    let Some(left) = inst.resource_mut::<BedWarsGame>().map(|g| {
        if g.everyone.is_empty() || (!g.forced_start && g.everyone.len() < g.arena.min_players) {
            g.stop_countdown();
            return None;
        }
        g.timer_secs = g.timer_secs.saturating_sub(1);
        Some(g.timer_secs)
    }) else {
        return;
    };
    let Some(left) = left else {
        announce_stopped(inst);
        return;
    };
    if left == 0 {
        let parties = parties_here(inst);
        start_match(inst, &parties);
        check_match_winner(inst);
        return;
    }
    if left > 5 && !left.is_multiple_of(10) {
        return;
    }
    let time = left.to_string();
    tell_all(inst, "arena-start-countdown", &[("time", &time)]);
    let key = if left <= 5 {
        format!("game-countdown-s{left}")
    } else {
        "game-countdown-others".into()
    };
    sounds::play_everyone(inst, &key);
    if left <= 5 {
        let sub = format!("arena-start-countdown-subtitle-{left}");
        for u in inst.players() {
            title(
                inst,
                u,
                ("arena-start-countdown-title", &[]),
                (&sub, &[]),
                (0, 20, 5),
            );
        }
    }
}

/// Members of each hub party among the waiting players, in join order.
fn parties_here(inst: &Instance) -> Vec<Vec<Uuid>> {
    let (Some(hub), Some(g)) = (inst.service::<SharedHub>(), inst.resource::<BedWarsGame>()) else {
        return Vec::new();
    };
    let hub = hub.lock();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &u in &g.join_order {
        let Some(party) = hub.parties.party_of(u) else {
            continue;
        };
        if seen.insert(party.id) {
            out.push(
                g.join_order
                    .iter()
                    .copied()
                    .filter(|m| party.members.contains(m))
                    .collect(),
            );
        }
    }
    out
}

fn tick_generators(inst: &mut Instance) {
    inst.resource_scope(|inst, g: &mut BedWarsGame| {
        g.gen_rt.ticks_elapsed += 1;
        let group = g.arena.group;
        for t in &g.teams {
            if t.eliminated {
                continue;
            }
            g.gen_rt
                .tick_team_generators(inst, group, t.forge, &t.def.iron, &t.def.gold, &t.def.emerald);
        }
        g.gen_rt
            .tick_global_generators(inst, group, &g.arena.diamond_gens, &g.arena.emerald_gens);
    });
}

fn tick_playing_second(inst: &mut Instance) {
    let Some((timeline_ev, waiting, respawns, minute_grants)) = inst.resource_mut::<BedWarsGame>().map(|g| {
        g.elapsed_secs += 1;
        let ev = g.gen_rt.check_timeline(g.elapsed_secs);
        let mut respawns = Vec::new();
        let mut waiting = Vec::new();
        for (&u, ps) in &mut g.players {
            if let Some(rem) = &mut ps.respawn_timer_secs {
                *rem = rem.saturating_sub(1);
                if *rem == 0 {
                    respawns.push(u);
                } else {
                    waiting.push((u, *rem));
                }
            }
        }
        for u in &respawns {
            if let Some(ps) = g.players.get_mut(u) {
                ps.respawn_timer_secs = None;
            }
        }
        let now = g.elapsed_secs;
        let mut expired: Vec<(Uuid, usize)> = Vec::new();
        g.rejoined_wait.retain(|&u, v| {
            let (ti, exp) = *v;
            let keep = now <= exp;
            if !keep {
                expired.push((u, ti));
            }
            keep
        });
        for (u, ti) in expired {
            g.team_of.remove(&u);
            if let Some(ps) = g.players.get_mut(&u) {
                ps.respawn_timer_secs = None;
            }
            let gone = g.teams.get_mut(ti).is_some_and(|t| {
                t.members.remove(&u);
                t.members.is_empty()
            });
            if gone {
                g.eliminate(ti);
            }
        }
        let minute = g.elapsed_secs.is_multiple_of(60) && g.elapsed_secs > 0;
        let mut minute_grants = Vec::new();
        if minute {
            let xpm = g.xp_rewards.per_minute;
            let cm = g.money_rewards.per_minute;
            let match_id = g.match_id;
            let elapsed = g.elapsed_secs;
            for t in &g.teams {
                for &u in &t.alive {
                    if let Some(ps) = g.players.get_mut(&u) {
                        ps.xp_earned += xpm;
                        ps.coins_earned += cm;
                        minute_grants.push((u, cm, format!("{match_id}:minute:{elapsed}")));
                    }
                }
            }
        }
        (ev, waiting, respawns, minute_grants)
    }) else {
        return;
    };
    apply_hub_coin_changes(inst, minute_grants);

    for (u, left) in waiting {
        show_respawn_timer(inst, u, left);
    }
    for u in respawns {
        respawn_player(inst, u);
    }

    upgrades::tick_upgrades_second(inst);

    if let Some(ev) = timeline_ev {
        if let Some(key) = ev.sound_key() {
            sounds::play_everyone(inst, key);
        }
        match ev {
            TimelineEvent::DiamondII => inst.broadcast_message(&Component::text(
                "다이아몬드 생성기가 2단계로 업그레이드되었습니다!",
            )),
            TimelineEvent::EmeraldII => inst.broadcast_message(&Component::text(
                "에메랄드 생성기가 2단계로 업그레이드되었습니다!",
            )),
            TimelineEvent::DiamondIII => inst.broadcast_message(&Component::text(
                "다이아몬드 생성기가 3단계로 업그레이드되었습니다!",
            )),
            TimelineEvent::EmeraldIII => inst.broadcast_message(&Component::text(
                "에메랄드 생성기가 3단계로 업그레이드되었습니다!",
            )),
            TimelineEvent::BedDestruction => {
                let beds: Vec<(usize, BlockPos)> =
                    inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
                        g.teams
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| !t.bed_destroyed)
                            .map(|(i, t)| (i, t.def.bed))
                            .collect()
                    });
                tell_all(inst, "next-event-beds-destroy-chat", &[]);
                for u in inst.players() {
                    title(
                        inst,
                        u,
                        ("next-event-beds-destroy-title", &[]),
                        ("next-event-beds-destroy-sub-title", &[]),
                        (0, 40, 10),
                    );
                }
                for (ti, pos) in beds {
                    destroy_bed_at(inst, None, ti, pos);
                }
            }
            TimelineEvent::SuddenDeath | TimelineEvent::ExtraDragon => {
                for u in inst.players() {
                    title(
                        inst,
                        u,
                        ("next-event-sudden-death-title", &[]),
                        ("", &[]),
                        (0, 40, 10),
                    );
                }
                spawn_sudden_death_dragons(inst);
            }
            TimelineEvent::GameEnd => {
                finish_match(inst, None);
            }
        }
    }
    check_match_winner(inst);
}

/// Returns the entity ids of the new dragons.
pub fn spawn_sudden_death_dragons(inst: &mut Instance) -> Vec<i32> {
    let specs: Vec<(String, TeamColor, [f64; 3], BlockPos, usize)> =
        inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
            let center = g.arena.waiting.block_pos();
            g.teams
                .iter()
                .filter(|t| !t.eliminated && !t.alive.is_empty())
                .map(|t| {
                    let count = 1 + usize::from(t.dragon_buff);
                    (t.def.name.clone(), t.def.color, t.def.spawn.pos(), center, count)
                })
                .collect()
        });
    let mut ids = Vec::new();
    for (tname, color, spawn_pos, center, count) in specs {
        tell_all(
            inst,
            "next-event-sudden-death-chat",
            &[
                ("TeamDragons", &count.to_string()),
                ("TeamColor", color.code()),
                ("TeamName", color.korean()),
            ],
        );
        for i in 0..count {
            let p = [spawn_pos[0], spawn_pos[1] + 25.0 + (i as f64 * 4.0), spawn_pos[2]];
            ids.push(inst.spawn_dragon(p, center, Some(&tname)));
        }
    }
    ids
}

/// Starts a match cleanly (also callable from tests via `resource_scope`).
pub fn start_match(inst: &mut Instance, parties: &[Vec<Uuid>]) {
    if inst.resource::<BedWarsGame>().is_none() {
        return;
    }
    for u in inst.players() {
        inst.close_inventory(u);
    }
    let mut spawns = Vec::new();
    inst.resource_scope(|inst, g: &mut BedWarsGame| {
        g.state = BwMatchState::Playing;
        g.match_id = Uuid::new_v4();
        g.forced_start = false;
        g.elapsed_secs = 0;
        g.gen_rt = crate::generators::GeneratorRuntime::default();
        specials::assign_teams(inst, g, parties);
        let invulnerable_until = inst.ticks() + 40;
        for t in &mut g.teams {
            t.roster = g
                .join_order
                .iter()
                .copied()
                .filter(|u| t.members.contains(u))
                .collect();
            // Nobody defends the bed of an empty team, so it goes and rewards nobody.
            if t.members.is_empty() {
                t.eliminated = true;
                t.bed_destroyed = true;
                remove_bed_blocks(inst, t.def.bed);
                continue;
            }
            color_bed(inst, t.def.bed, t.def.color, t.def.spawn);
            for &u in &t.roster {
                spawns.push((u, t.def.spawn));
                if let Some(ps) = g.players.get_mut(&u) {
                    ps.spawn_invuln_until_tick = invulnerable_until;
                }
            }
        }
        if let Some((a, b)) = g.arena.waiting_room {
            remove_waiting_room(inst, a, b);
        }
        specials::spawn_keepers(g);
    });

    sounds::play_everyone(inst, "game-countdown-start");
    for (u, spawn) in spawns {
        inst.set_game_mode_of(u, 0);
        inst.teleport(u, spawn.pos(), Some((spawn.yaw, spawn.pitch)));
        inst.set_health(u, 20.0);
        inst.set_food(u, 20, 20.0);
        shop::give_spawn_kit(inst, u);
        title(inst, u, ("arena-start-title", &[]), ("", &[]), (0, 20, 5));
        tell(inst, u, "arena-start-tutorial", &[]);
    }
}

/// `nms.colorBed`: both halves take the team color and keep their direction. A map without the
/// bed block gets one, or the team could never be beaten.
fn color_bed(inst: &mut Instance, pos: BlockPos, color: TeamColor, spawn: LocationDef) {
    let name = format!("minecraft:{}_bed", color.block_prefix());
    let Some(target) = inst
        .block_table()
        .state(&name, &[])
        .map(|s| inst.block_table().block_of(s).first_state)
    else {
        return;
    };
    let mut halves: Vec<_> = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter_map(|(x, z)| {
            let bp = BlockPos::new(pos.x + x, pos.y, pos.z + z);
            let state = inst.block(bp);
            let info = inst.block_table().block_of(state);
            // Every bed color lists its states in the same order.
            info.name
                .ends_with("_bed")
                .then(|| (bp, BlockState(state.0 - info.first_state + target)))
        })
        .collect();
    if halves.is_empty() {
        // Like the other beds, the head points away from the spawn.
        let (dx, dz) = (f64::from(pos.x) - spawn.x, f64::from(pos.z) - spawn.z);
        let (facing, x, z) = match (dx.abs() > dz.abs(), dx > 0.0, dz > 0.0) {
            (true, true, _) => ("east", 1, 0),
            (true, false, _) => ("west", -1, 0),
            (false, _, true) => ("south", 0, 1),
            (false, _, false) => ("north", 0, -1),
        };
        for (part, bp) in [
            ("foot", pos),
            ("head", BlockPos::new(pos.x + x, pos.y, pos.z + z)),
        ] {
            let props = [("facing", facing), ("occupied", "false"), ("part", part)];
            let props = props.map(|(k, v)| (k.to_owned(), v.to_owned()));
            halves.extend(inst.block_table().state(&name, &props).map(|s| (bp, s)));
        }
    }
    // Without neighbour updates, or the half still in the old color would break the new one.
    inst.build_region(|set| {
        for (bp, state) in halves {
            set(bp, state);
        }
    });
}

/// `onLobbyRemoval`: the waiting room over the map disappears; the reset brings it back.
fn remove_waiting_room(inst: &mut Instance, a: BlockPos, b: BlockPos) {
    inst.build_region(|set| {
        for x in a.x.min(b.x)..=a.x.max(b.x) {
            for y in a.y.min(b.y)..=a.y.max(b.y) {
                for z in a.z.min(b.z)..=a.z.max(b.z) {
                    set(BlockPos::new(x, y, z), BlockState::AIR);
                }
            }
        }
    });
}

/// What ended a life; decides how far back the last hit still counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    Void,
    Damage,
    Quit,
}

/// Who gets the kill: the direct killer, or the last enemy to hit the victim recently enough.
fn combat_killer(inst: &Instance, victim: Uuid, direct: Option<Uuid>, death: Death) -> Option<Uuid> {
    let g = inst.resource::<BedWarsGame>()?;
    let team = g.team_of.get(&victim)?;
    let enemy = |k: &Uuid| g.team_of.get(k).is_some_and(|t| t != team);
    let window = match death {
        Death::Void => 300,
        Death::Damage => 200,
        Death::Quit => 260,
    };
    direct.filter(|k| enemy(k)).or_else(|| {
        let (k, tick) = g.players.get(&victim)?.last_hit?;
        (inst.ticks().saturating_sub(tick) <= window && enemy(&k)).then_some(k)
    })
}

/// Books a death with its rewards and announces it. Returns the killer and whether it was final.
fn record_kill(
    inst: &mut Instance,
    victim: Uuid,
    direct: Option<Uuid>,
    death: Death,
) -> Option<(Option<Uuid>, bool)> {
    if !is_living_participant(inst, victim) {
        return None;
    }
    let now = inst.ticks();
    let killer = combat_killer(inst, victim, direct, death);
    let defended = killer.is_some_and(|k| defend_ok(inst, k, victim));
    let (final_kill, grant, message) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&victim)?;
        let final_kill = g.teams[ti].bed_destroyed;
        let (xp, coins, kind) = if final_kill {
            (g.xp_rewards.final_kill, g.money_rewards.final_kill, "final_kill")
        } else {
            (g.xp_rewards.regular_kill, g.money_rewards.regular_kill, "kill")
        };
        let respawn = g.config.player_respawn_secs.max(1);
        let ps = g.players.get_mut(&victim)?;
        ps.last_hit = None;
        ps.invis_until_tick = 0;
        ps.tracker_team = None;
        // Tools lose one tier on death, down to the first.
        if ps.pickaxe_tier > 1 {
            ps.pickaxe_tier -= 1;
        }
        if ps.axe_tier > 1 {
            ps.axe_tier -= 1;
        }
        if final_kill {
            ps.final_deaths += 1;
        } else {
            ps.deaths += 1;
            ps.respawn_timer_secs = Some(respawn);
        }
        let cause = match (death, ps.last_damage.as_str(), killer.is_some()) {
            (Death::Void, _, true) => "knocked-void",
            (Death::Void, _, false) => "void",
            (Death::Quit, ..) => "pvp-log-out",
            (_, "minecraft:magic", true) => "bomb",
            (_, "minecraft:magic", false) => "bomb2",
            (_, "minecraft:fall", true) => "knocked-fall",
            (_, "minecraft:arrow" | "minecraft:trident", true) => "shoot",
            (_, _, true) => "attack",
            (_, _, false) => "unknown",
        };
        let victim_name = ps.name.clone();
        let victim_code = g.teams[ti].def.color.code();
        let mut grant = None;
        let mut killer_name = String::new();
        if let Some(k) = killer
            && let Some(kps) = g.players.get_mut(&k)
        {
            if final_kill {
                kps.final_kills += 1;
            } else {
                kps.kills += 1;
            }
            kps.xp_earned += xp;
            kps.coins_earned += coins;
            killer_name.clone_from(&kps.name);
            grant = Some((k, coins, format!("{}:{kind}:{now}:{victim}", g.match_id)));
        }
        let killer_code = killer
            .and_then(|k| g.team_of.get(&k))
            .map_or("", |&t| g.teams[t].def.color.code());
        let end = if final_kill { "final" } else { "regular" };
        let message = lang().get(
            &format!("player-die-{cause}-{end}"),
            &[
                ("PlayerColor", victim_code),
                ("PlayerName", &victim_name),
                ("KillerColor", killer_code),
                ("KillerName", &killer_name),
            ],
        );
        if final_kill {
            g.teams[ti].alive.remove(&victim);
            if g.teams[ti].alive.is_empty() {
                // A teammate who left while the bed stood has nothing to come back to.
                g.eliminate(ti);
            }
        }
        Some((final_kill, grant, message))
    })?;
    // An equipped kill message replaces the game's own line.
    let message = killer
        .and_then(|k| cosmetics::equipped_kill_message(inst, k, victim))
        .unwrap_or(message);
    inst.broadcast_message(&message);
    apply_hub_coin_changes(inst, grant);
    if let Some(k) = killer {
        sounds::play(inst, k, "kill");
        // `MeteusQuests.onKill`: a kill while the killer's bed stands, near that bed.
        if defended {
            report_quest_event(inst, k, "bedwars:defend", 1);
        }
    }
    Some((killer, final_kill))
}

fn currency_key(inst: &Instance, stack: &ItemStack) -> Option<&'static str> {
    match inst.item_table().info(stack.item).name.as_str() {
        "minecraft:iron_ingot" => Some("iron"),
        "minecraft:gold_ingot" => Some("gold"),
        "minecraft:diamond" => Some("diamond"),
        "minecraft:emerald" => Some("emerald"),
        _ => None,
    }
}

/// Empties the inventory (cursor and crafting grid included) and returns its currency.
fn take_loot(inst: &mut Instance, player: Uuid) -> Vec<ItemStack> {
    inst.close_inventory(player);
    let items = inst
        .inventory_mut(player)
        .map(|inv| std::mem::replace(&mut inv.items, vec![ItemStack::EMPTY; meteus_sim::menu::INV_SIZE]))
        .unwrap_or_default();
    items
        .into_iter()
        .filter(|s| !s.is_empty() && currency_key(inst, s).is_some())
        .collect()
}

fn drop_all(inst: &mut Instance, pos: [f64; 3], items: Vec<ItemStack>) {
    for st in items.into_iter().filter(|s| !s.is_empty()) {
        inst.spawn_item(pos, [0.0; 3], st, 10);
    }
}

pub fn handle_player_killed(inst: &mut Instance, victim: Uuid, direct_killer: Option<Uuid>, death: Death) {
    let Some(pos) = inst.position(victim) else {
        return;
    };
    let Some((killer, final_kill)) = record_kill(inst, victim, direct_killer, death) else {
        return;
    };
    cosmetics::on_kill(inst, killer, victim, cosmetics::KillLine::Silent);

    // `PlayerDrops`: nobody's kill stays on the ground, a final kill lands at the victim's
    // generator together with the ender chest, any other kill pays the killer directly.
    let loot = take_loot(inst, victim);
    let at_generator = inst
        .resource::<BedWarsGame>()
        .and_then(|g| Some(g.kill_drops(*g.team_of.get(&victim)?)))
        .unwrap_or(pos);
    match killer {
        None if death != Death::Void => drop_all(inst, pos, loot),
        None => {}
        Some(_) if final_kill => drop_all(inst, at_generator, loot),
        Some(k) if is_living_participant(inst, k) => pay_killer(inst, k, loot),
        Some(_) => {}
    }
    if final_kill {
        let ender = inst.replace_ender_chest(victim, Vec::new());
        if killer.is_some() {
            drop_all(inst, at_generator, ender);
        }
    }

    inst.clear_player_effects(victim);
    inst.set_hide_armor(victim, false);
    inst.set_game_mode_of(victim, 3);
    let (waiting, respawn_secs) = match inst.resource_mut::<BedWarsGame>() {
        Some(g) => {
            g.pending_heal.insert(victim);
            (g.arena.waiting, g.config.player_respawn_secs.max(1))
        }
        None => return,
    };
    inst.teleport(victim, waiting.pos(), None);
    if final_kill {
        tell(inst, victim, "player-eliminated-chat", &[]);
        offer_next(inst, victim);
    } else {
        show_respawn_timer(inst, victim, respawn_secs);
    }
    check_match_winner(inst);
}

/// Puts a victim's currency into the killer's inventory; what does not fit lies at their feet.
fn pay_killer(inst: &mut Instance, killer: Uuid, loot: Vec<ItemStack>) {
    let mut totals: Vec<(&'static str, i32)> = Vec::new();
    for st in loot {
        if let Some(key) = currency_key(inst, &st) {
            match totals.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += st.count,
                None => totals.push((key, st.count)),
            }
        }
        let left = inst.give(killer, st);
        if let Some(pos) = inst.position(killer) {
            drop_all(inst, pos, vec![left]);
        }
    }
    for (key, n) in totals {
        let meaning = lang().text(&format!("meaning-{key}-singular"), &[]);
        tell(
            inst,
            killer,
            &format!("player-loot-{key}"),
            &[("amount", &n.to_string()), ("meaning", &meaning)],
        );
    }
}

/// `MeteusQuests.onKill`: the killer's team still has its bed and the victim fell within the
/// arena's island radius of that bed. Both are in the arena world, so the world check is implicit.
fn defend_ok(inst: &Instance, killer: Uuid, victim: Uuid) -> bool {
    let Some(g) = inst.resource::<BedWarsGame>() else {
        return false;
    };
    if g.state != BwMatchState::Playing {
        return false;
    }
    let Some(&ti) = g.team_of.get(&killer) else {
        return false;
    };
    let Some(team) = g.teams.get(ti) else {
        return false;
    };
    if team.bed_destroyed {
        return false;
    }
    let Some(vpos) = inst.position(victim) else {
        return false;
    };
    let bed = team.def.bed;
    let dx = vpos[0] - (f64::from(bed.x) + 0.5);
    let dy = vpos[1] - (f64::from(bed.y) + 0.5);
    let dz = vpos[2] - (f64::from(bed.z) + 0.5);
    let radius = g.arena.island_radius;
    dx * dx + dy * dy + dz * dz <= radius * radius
}

fn respawn_player(inst: &mut Instance, player: Uuid) {
    let Some((spawn, haste, invuln_ticks)) = inst.resource::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let ti = *g.team_of.get(&player)?;
        if g.teams[ti].eliminated || !g.teams[ti].alive.contains(&player) {
            return None;
        }
        Some((
            g.teams[ti].def.spawn,
            g.teams[ti].haste,
            g.config.respawn_invuln_ticks,
        ))
    }) else {
        return;
    };
    let inv_until = inst.ticks() + invuln_ticks;
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.spawn_invuln_until_tick = inv_until;
    }
    inst.set_game_mode_of(player, 0);
    inst.set_health(player, 20.0);
    inst.set_food(player, 20, 20.0);
    inst.teleport(player, spawn.pos(), Some((spawn.yaw, spawn.pitch)));
    shop::give_spawn_kit(inst, player);
    if haste > 0 {
        inst.add_effect(player, "minecraft:haste", (haste as i32) - 1, i32::MAX);
    }
    title(
        inst,
        player,
        ("player-respawned-title", &[]),
        ("", &[]),
        (0, 20, 5),
    );
    sounds::play(inst, player, "player-re-spawn");
}

/// Announces teams that went out and ends the match once at most one team still has players here.
/// Disconnected players keep their seat only while other teams play on.
fn check_match_winner(inst: &mut Instance) {
    let Some((out, end)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let out: Vec<TeamColor> = g.eliminated_order[g.announced_out..]
            .iter()
            .map(|&i| g.teams[i].def.color)
            .collect();
        g.announced_out = g.eliminated_order.len();
        let mut playing = (0..g.teams.len()).filter(|&i| !g.teams[i].alive.is_empty());
        let end = match (playing.next(), playing.next()) {
            (Some(_), Some(_)) => None,
            (only, _) => Some(only),
        };
        Some((out, end))
    }) else {
        return;
    };
    for color in out {
        tell_all(
            inst,
            "team-eliminated",
            &[("TeamColor", color.code()), ("TeamName", color.korean())],
        );
    }
    if let Some(winner) = end {
        finish_match(inst, winner);
    }
}

fn finish_match(inst: &mut Instance, winner: Option<usize>) {
    let online: HashSet<Uuid> = inst.players().into_iter().collect();
    let Some((rec, contested, win_grants, player_coins, match_counters)) =
        inst.resource_mut::<BedWarsGame>().and_then(|g| {
            if g.state != BwMatchState::Playing {
                return None;
            }
            g.state = BwMatchState::Ending;
            g.winner_team = winner;
            g.timer_secs = g.config.countdown_restart;
            let match_id = g.match_id;
            // A forced start with a single team is no match: nothing to win and nothing recorded.
            let contested = g.teams.iter().filter(|t| !t.roster.is_empty()).count() > 1;

            let mut win_grants = Vec::new();
            for (ti, t) in g.teams.iter().enumerate().filter(|_| contested) {
                for u in t.roster.iter().filter(|u| online.contains(u)) {
                    let Some(ps) = g.players.get_mut(u) else { continue };
                    if winner == Some(ti) {
                        ps.xp_earned += g.xp_rewards.game_win;
                        ps.coins_earned += g.money_rewards.game_win;
                        win_grants.push((*u, g.money_rewards.game_win, format!("{match_id}:win")));
                    }
                    if g.arena.max_in_team > 1 {
                        let coins = g.money_rewards.per_teammate;
                        ps.coins_earned += coins;
                        win_grants.push((*u, coins, format!("{match_id}:teammate")));
                    }
                    if t.roster.len() > 1 {
                        ps.xp_earned += g.xp_rewards.per_teammate * t.roster.len() as i64;
                    }
                }
            }

            // The winner is first; without one, the teams still playing share the first place.
            // Then come teams that left with their bed standing, then the eliminated, last out first.
            let mut places: Vec<(String, usize, Vec<Uuid>)> = Vec::new();
            let playing = |i: usize| match winner {
                Some(w) => w == i,
                None => !g.teams[i].alive.is_empty(),
            };
            let absent = |i: usize| !playing(i) && !g.eliminated_order.contains(&i);
            let mut groups: Vec<Vec<usize>> = vec![
                (0..g.teams.len()).filter(|&i| playing(i)).collect(),
                (0..g.teams.len()).filter(|&i| absent(i)).collect(),
            ];
            groups.extend(
                g.eliminated_order
                    .iter()
                    .rev()
                    .filter(|&&i| !playing(i))
                    .map(|&i| vec![i]),
            );
            for group in groups {
                let place = places.len() + 1;
                for t in group
                    .iter()
                    .map(|&i| &g.teams[i])
                    .filter(|t| !t.roster.is_empty())
                {
                    places.push((t.def.name.clone(), place, t.roster.clone()));
                }
            }
            let rec = BedWarsMatchRecord {
                match_id,
                arena_id: g.arena.id.clone(),
                rating_mode: g.rating_mode(),
                duration_secs: g.elapsed_secs,
                winner_team: winner.map(|i| g.teams[i].def.name.clone()),
                team_places: places,
            };
            g.records.push(rec.clone());
            let player_coins = g
                .players
                .iter()
                .map(|(&u, ps)| (u, ps.coins_earned))
                .collect::<HashMap<Uuid, i64>>();
            // `MeteusDatabase.saveStats`: the match's totals become `bedwars` stat counter increments.
            let match_counters = g
                .players
                .iter()
                .map(|(&u, ps)| {
                    (
                        u,
                        MatchCounters {
                            kills: ps.kills,
                            final_kills: ps.final_kills,
                            deaths: ps.deaths,
                            final_deaths: ps.final_deaths,
                            beds_destroyed: ps.beds_broken,
                        },
                    )
                })
                .collect::<HashMap<_, _>>();
            Some((rec, contested, win_grants, player_coins, match_counters))
        })
    else {
        return;
    };

    apply_hub_coin_changes(inst, win_grants);
    // `MeteusQuests.onEnd` (LOW, before the match is recorded at MONITOR): winners report
    // `bedwars:win`, every online participant `bedwars:play`, then `Quests.gameOver` drops the
    // match's per-game challenge counts.
    let game = rec.match_id.to_string();
    for (team, _, members) in rec.team_places.iter().filter(|_| contested) {
        let won = rec.winner_team.as_deref() == Some(team.as_str());
        for &u in members {
            if !online.contains(&u) {
                continue;
            }
            if won {
                report_quest_event_for(inst, u, "bedwars:win", 1, &game);
            }
            report_quest_event_for(inst, u, "bedwars:play", 1, &game);
            if let Some(hub) = inst.service::<SharedHub>() {
                hub.lock().quest_game_over(u, &game);
            }
        }
    }
    if let Some(hub) = inst.service::<SharedHub>() {
        let mut record = build_match_record(
            &rec,
            inst.name(),
            meteus_hub::runtime::now_ms(),
            &player_coins,
            &match_counters,
        );
        let xp: Vec<(Uuid, i64)> = inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
            let players = record.participants.iter().map(|p| p.uuid);
            players
                .filter_map(|u| Some((u, g.players.get(&u)?.xp_earned)))
                .collect()
        });
        let mut hub = hub.lock();
        hub.router.clear_rejoins_for_instance(inst.name());
        if contested {
            hub.rate_teams(&mut record);
            hub.record_match(&record);
            for (u, xp) in xp {
                hub.bedwars_add_xp(u, xp);
            }
        }
    }
    show_result(inst, winner);
    lobby::publish(inst);
}

/// The winning team and the players by final kills, kills and beds, in chat.
fn match_result(
    inst: &Instance,
    m: &Messages,
    color: Option<TeamColor>,
    winners: &[Uuid],
) -> mg::MatchResult {
    let Some(g) = inst.resource::<BedWarsGame>() else {
        return mg::MatchResult::default();
    };
    let result = match color {
        Some(c) => {
            let names: Vec<String> = winners.iter().map(|&u| mg::name_of(inst, u)).collect();
            let args = [
                ("team", Placeholder::Component(c.name())),
                ("names", Placeholder::Text(names.join(", "))),
            ];
            m.get_in("bedwars", "result.won", &args)
        }
        None => m.get_in("bedwars", "result.draw", &[]),
    };
    let standings = g
        .teams
        .iter()
        .flat_map(|t| &t.roster)
        .filter_map(|&u| {
            let ps = g.players.get(&u)?;
            let counts = [ps.final_kills, ps.kills, ps.beds_broken];
            Some(mg::Standing {
                ids: vec![u],
                name: mg::name_of(inst, u),
                key: counts.map(i64::from).to_vec(),
                values: vec![
                    format!("최종 {}킬", ps.final_kills),
                    format!("{}킬", ps.kills),
                    format!("침대 {}개", ps.beds_broken),
                ],
            })
        })
        .collect();
    let head = vec![m.get_in("bedwars", "board.title", &[]), result];
    mg::MatchResult { head, standings }
}

/// Instead of what they carried: "play again" and the way back. The armor stays on.
fn give_end_tools(inst: &mut Instance, player: Uuid) {
    let Some(m) = crate::lang::messages(inst) else {
        return;
    };
    let tools = [(4, "paper", "again"), (8, "red_bed", "leave")].map(|(slot, icon, action)| {
        let name = m.get_in("bedwars", &format!("item.{action}"), &[]);
        (slot, mg::action_item(inst, icon, 1, action, name))
    });
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items[..36].fill(ItemStack::EMPTY);
        inv.items[meteus_sim::menu::OFFHAND] = ItemStack::EMPTY;
        for (slot, item) in tools {
            inv.items[slot] = item;
        }
    }
}

/// Everyone sees the result and flies around until the arena restarts.
fn show_result(inst: &mut Instance, winner: Option<usize>) {
    let Some((color, winners)) = inst.resource_mut::<BedWarsGame>().map(|g| {
        // Nothing of the match goes on: no keepers, towers, bridges or respawns.
        g.towers.clear();
        g.egg_bridges.clear();
        g.sponges.clear();
        g.thrown.clear();
        g.rejoined_wait.clear();
        for ps in g.players.values_mut() {
            ps.respawn_timer_secs = None;
            ps.tracker_team = None;
        }
        let team = winner.map(|w| &g.teams[w]);
        (
            team.map(|t| t.def.color),
            team.map_or_else(Vec::new, |t| t.roster.clone()),
        )
    }) else {
        return;
    };
    if let Some(m) = crate::lang::messages(inst) {
        match_result(inst, &m, color, &winners).send(inst, &m);
    }
    sounds::play_everyone(inst, "game-end");
    cosmetics::on_win(inst, &winners);
    for u in inst.players() {
        let key = if winners.contains(&u) {
            "game-end-victory-title"
        } else {
            "game-end-game-over-title"
        };
        title(inst, u, (key, &[]), ("", &[]), (0, 70, 20));
        inst.close_inventory(u);
        inst.set_game_mode_of(u, 2);
        inst.set_allow_flight(u, true);
        inst.set_flying(u, true);
        give_end_tools(inst, u);
        offer_next(inst, u);
    }
}

/// Applies existing BedWars coin rewards to the shared hub ledger. When no hub service is
/// attached (standalone tests) this is a no-op, and without a database handle the hub updates
/// its in-memory ledger/profile only.
fn apply_hub_coin_changes(inst: &Instance, grants: impl IntoIterator<Item = (Uuid, i64, String)>) {
    let grants: Vec<_> = grants.into_iter().filter(|(_, delta, _)| *delta != 0).collect();
    if grants.is_empty() {
        return;
    }
    let Some(hub) = inst.service::<SharedHub>() else {
        return;
    };
    let mut hub = hub.lock();
    for (uuid, delta, reference) in grants {
        hub.apply_coin_change(platform_db::economy::CoinChange {
            uuid,
            delta,
            reason: "match".into(),
            reference,
        });
    }
}

/// The match totals recorded as `bedwars` stat counters (`MeteusDatabase.saveStats`).
#[derive(Clone, Copy, Debug, Default)]
struct MatchCounters {
    kills: u32,
    final_kills: u32,
    deaths: u32,
    final_deaths: u32,
    beds_destroyed: u32,
}

/// `MeteusDatabase.COUNTERS`: only non-zero increments are written for a match.
fn participant_counters(
    won: bool,
    stats: MatchCounters,
) -> Vec<(String, String, platform_db::economy::CounterOp, i64)> {
    let mut counters = Vec::new();
    let mut push = |stat: &str, value: i64| {
        if value > 0 {
            counters.push((
                "bedwars".to_owned(),
                stat.to_owned(),
                platform_db::economy::CounterOp::Add,
                value,
            ));
        }
    };
    push("wins", i64::from(won));
    push("losses", i64::from(!won));
    push("kills", i64::from(stats.kills));
    push("final_kills", i64::from(stats.final_kills));
    push("deaths", i64::from(stats.deaths));
    push("final_deaths", i64::from(stats.final_deaths));
    push("beds_destroyed", i64::from(stats.beds_destroyed));
    push("games_played", 1);
    counters
}

/// Projects the BedWars match record into the platform-db match record shape (`match_record` +
/// `match_player` + `stat_counter`). All game values come from the existing [`BedWarsMatchRecord`].
fn build_match_record(
    rec: &BedWarsMatchRecord,
    server: &str,
    ended_at_ms: i64,
    player_coins: &HashMap<Uuid, i64>,
    match_counters: &HashMap<Uuid, MatchCounters>,
) -> platform_db::economy::MatchRecord {
    let duration_ms = i64::try_from(rec.duration_secs)
        .unwrap_or(i64::MAX)
        .saturating_mul(1000);
    let participants = rec
        .team_places
        .iter()
        .flat_map(|(team, placement, members)| {
            let team_name = team.as_str();
            let won = rec.winner_team.as_deref() == Some(team_name);
            let placement = i32::try_from(*placement).unwrap_or(i32::MAX);
            members
                .iter()
                .map(move |&uuid| platform_db::economy::MatchParticipant {
                    uuid,
                    team: Some(team_name.to_owned()),
                    placement,
                    elo_before: None,
                    elo_after: None,
                    won,
                    coins: player_coins.get(&uuid).copied().unwrap_or(0),
                    counters: participant_counters(
                        won,
                        match_counters.get(&uuid).copied().unwrap_or_default(),
                    ),
                })
        })
        .collect();
    let team_places: Vec<_> = rec
        .team_places
        .iter()
        .map(|(team, placement, members)| {
            serde_json::json!({
                "team": team,
                "placement": placement,
                "members": members.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            })
        })
        .collect();
    platform_db::economy::MatchRecord {
        match_id: rec.match_id,
        mode: rec.rating_mode.to_owned(),
        map: Some(rec.arena_id.clone()),
        server: server.to_owned(),
        started_at_ms: ended_at_ms.saturating_sub(duration_ms),
        ended_at_ms,
        data: serde_json::json!({
            "arena_id": rec.arena_id,
            "rating_mode": rec.rating_mode,
            "duration_secs": rec.duration_secs,
            "winner_team": rec.winner_team,
            "team_places": team_places,
        }),
        participants,
    }
}

// ========================================================================= Tests

#[cfg(test)]
mod arena_audit;
#[cfg(test)]
mod match_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{ArenaGroup, BedWarsContent, level_from_xp};
    use crate::generators::{
        GeneratorRuntime, TimelineEvent, diamond_spec, emerald_spec, forge_cost, island_spec,
    };
    use mc_proto::ProtocolVersion;
    use mc_types::ChunkPos;
    use mc_world::chunk::{Dimension, Template};
    use meteus_net::SessionTx;
    use meteus_runtime::Runnable;
    use meteus_sim::globals::Globals;
    use meteus_sim::hooks::{BlockBreak, BlockPlace, EntityDamage, ItemDrop, ItemPickup, PlayerMove};
    use meteus_sim::maps::MapStore;
    use meteus_sim::{CarryCore, InMsg, PlayerCarry, SimContext};
    use platform_db::economy::CounterOp;
    use std::path::PathBuf;
    use std::sync::{Arc, OnceLock};

    pub(crate) fn sim_ctx() -> &'static SimContext {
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

    pub(crate) fn void_template() -> Arc<Template> {
        let ctx = sim_ctx();
        let mut chunks = HashMap::new();
        for cx in -8..=8 {
            for cz in -8..=8 {
                let cp = ChunkPos::new(cx, cz);
                chunks.insert(cp, Arc::new(ctx.maps.void_chunk(cp, Dimension::OVERWORLD)));
            }
        }
        Arc::new(Template {
            name: "bw_test".into(),
            dim: Dimension::OVERWORLD,
            chunks: Arc::new(chunks),
            void_biome: 0,
            unknown_blocks: 0,
        })
    }

    /// The arena's hooks without its map: these tests build on the void template.
    fn void_setup() -> Setup {
        Setup {
            init: |_| {},
            ..arena_setup_default()
        }
    }

    pub(crate) fn test_instance(arena: &ArenaDef, c: &BedWarsContent) -> Instance {
        let mut inst = Instance::new(
            sim_ctx(),
            &arena.id,
            void_template(),
            (arena.waiting.pos(), 0.0),
            &void_setup(),
        );
        inst.insert_resource(BedWarsGame::new(
            arena.clone(),
            c.config.clone(),
            c.shop.clone(),
            c.upgrades.clone(),
            c.xp_rewards.clone(),
            c.money_rewards.clone(),
        ));
        inst
    }

    pub(crate) fn test_instance_with_services(
        arena: &ArenaDef,
        c: &BedWarsContent,
        services: meteus_sim::Services,
    ) -> Instance {
        let mut inst = Instance::new_with_services(
            sim_ctx(),
            &arena.id,
            void_template(),
            (arena.waiting.pos(), 0.0),
            &void_setup(),
            Arc::new(services),
        );
        inst.insert_resource(BedWarsGame::new(
            arena.clone(),
            c.config.clone(),
            c.shop.clone(),
            c.upgrades.clone(),
            c.xp_rewards.clone(),
            c.money_rewards.clone(),
        ));
        inst
    }

    pub(crate) fn test_hub() -> Arc<SharedHub> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let msgs =
            Arc::new(platform_ui::lang::Messages::load_dir(&root.join("content/lang")).expect("load lang"));
        meteus_hub::runtime::build(msgs, std::iter::empty())
    }

    /// Plays a 1v1 match hitting every existing BedWars coin reward site: per-minute, regular
    /// kill, bed destroyed, final kill and game win.
    fn play_coin_reward_match(inst: &mut Instance, p1: Uuid, p2: Uuid) {
        attach(inst, p1, "P1");
        attach(inst, p2, "P2");
        start_match(inst, &[]);

        // Per-minute reward (elapsed becomes 60).
        inst.resource_mut::<BedWarsGame>().unwrap().elapsed_secs = 59;
        tick_playing_second(inst);

        // Regular kill: p2 dies while their bed is still alive.
        let mut regular_death = hk::PlayerDeath {
            player: p2,
            killer: Some(p1),
            message: None,
            drops: Vec::new(),
            keep_inventory: true,
            dropped_exp: 0,
            cancelled: false,
        };
        inst.fire(&mut regular_death);
        // A player waiting to respawn cannot die again.
        pass_seconds(inst, 6);

        // Bed destroyed by p1.
        let t2_idx = inst.resource::<BedWarsGame>().unwrap().team_of[&p2];
        let t2_bed = inst.resource::<BedWarsGame>().unwrap().teams[t2_idx].def.bed;
        let bed_st = inst.block_table().state("minecraft:red_bed", &[]).unwrap();
        inst.place(t2_bed, bed_st);
        let mut bb = BlockBreak {
            player: p1,
            pos: t2_bed,
            state: bed_st,
            drop_items: true,
            cancelled: false,
        };
        inst.fire(&mut bb);

        // Final kill -> team elimination -> match win reward and record.
        let mut final_death = hk::PlayerDeath {
            player: p2,
            killer: Some(p1),
            message: None,
            drops: Vec::new(),
            keep_inventory: true,
            dropped_exp: 0,
            cancelled: false,
        };
        inst.fire(&mut final_death);
    }

    fn pass_seconds(inst: &mut Instance, n: u32) {
        for _ in 0..n * 20 {
            inst.tick();
        }
    }

    pub(crate) fn attach(inst: &mut Instance, uuid: Uuid, name: &str) {
        let (tx, _rx) = SessionTx::channel(ProtocolVersion::LATEST);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: vec![],
            },
            version: ProtocolVersion::LATEST,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: sim_ctx().globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        inst.push_input(InMsg::Attach(Box::new(carry)));
        inst.drain();
        inst.tick();
    }

    #[test]
    fn content_loads_all_32_arenas_and_configs() {
        let c = BedWarsContent::load().expect("load BedWars content");
        assert_eq!(c.lobby.world, "bwlobby");
        assert_eq!(c.lobby.npcs.len(), 7);
        assert_eq!(c.arenas.len(), 32);

        let mut counts = std::collections::BTreeMap::new();
        for a in &c.arenas {
            *counts.entry(a.group).or_insert(0usize) += 1;
            assert!(!a.teams.is_empty(), "arena {} has teams", a.id);
        }
        assert_eq!(counts[&ArenaGroup::OneVsOne], 4);
        assert_eq!(counts[&ArenaGroup::Solo], 7);
        assert_eq!(counts[&ArenaGroup::Doubles], 7);
        assert_eq!(counts[&ArenaGroup::ThreeVThree], 7);
        assert_eq!(counts[&ArenaGroup::FourVFour], 7);

        assert_eq!(c.config.rejoin_time_secs, 300);
        assert_eq!(c.config.blast_endstone, 69.0);
        assert_eq!(c.config.blast_glass, 300.0);
        assert!(c.config.ray_blocked_by_glass);
        assert!(c.config.heal_pool_team_only);
        assert_eq!(c.shop.categories.len(), 7);
        assert_eq!(c.shop.quick_buy_defaults.len(), 21);
        assert_eq!(c.upgrades.trap_queue_limit, 3);
        assert_eq!(level_from_xp(1000).0, 2);
    }

    #[test]
    fn hypixel_generator_timings_and_progression() {
        // Solo / Doubles / 1v1 vs 3v3v3v3 / 4v4v4v4
        let solo_f0 = island_spec(ArenaGroup::Solo, 0);
        assert_eq!(
            (
                solo_f0.iron_ticks,
                solo_f0.iron_cap,
                solo_f0.gold_ticks,
                solo_f0.gold_cap
            ),
            (14, 48, 150, 16)
        );
        assert_eq!(island_spec(ArenaGroup::OneVsOne, 0).iron_ticks, 7); // 1v1 = 2x iron
        let solo_f3 = island_spec(ArenaGroup::Solo, 3);
        assert!(solo_f3.emerald_ticks.is_some());
        assert_eq!(forge_cost(ArenaGroup::Solo, 1), 2);
        assert_eq!(forge_cost(ArenaGroup::FourVFour, 4), 16);

        assert_eq!(diamond_spec(ArenaGroup::Solo, 1), (600, 4));
        assert_eq!(diamond_spec(ArenaGroup::FourVFour, 3), (224, 8));
        assert_eq!(emerald_spec(ArenaGroup::Doubles, 2), (1000, 2));
        assert_eq!(emerald_spec(ArenaGroup::ThreeVThree, 3), (548, 6));

        let mut rt = GeneratorRuntime::default();
        assert_eq!(rt.check_timeline(359), None);
        assert_eq!(rt.check_timeline(360), Some(TimelineEvent::DiamondII));
        assert_eq!(rt.diamond_tier, 2);
        assert_eq!(rt.check_timeline(720), Some(TimelineEvent::EmeraldII));
        assert_eq!(rt.check_timeline(1080), Some(TimelineEvent::DiamondIII));
        assert_eq!(rt.check_timeline(1440), Some(TimelineEvent::EmeraldIII));
        assert_eq!(rt.check_timeline(1800), Some(TimelineEvent::BedDestruction));
        assert_eq!(rt.check_timeline(2400), Some(TimelineEvent::SuddenDeath));
        assert_eq!(rt.check_timeline(2700), Some(TimelineEvent::ExtraDragon));
        assert_eq!(rt.check_timeline(3000), Some(TimelineEvent::GameEnd));
    }

    #[test]
    fn blast_protection_fireball_tnt_and_dragon() {
        let c = BedWarsContent::load().unwrap();
        let arena = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::OneVsOne)
            .unwrap()
            .clone();
        let mut inst = test_instance(&arena, &c);
        let p1 = Uuid::from_u128(10);
        let p2 = Uuid::from_u128(11);
        attach(&mut inst, p1, "Alpha");
        attach(&mut inst, p2, "Beta");
        start_match(&mut inst, &[]);

        // Place test platform far from spawn protections.
        let base = BlockPos::new(10, 70, 10);
        let map_stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
        let wool = inst.block_table().state("minecraft:red_wool", &[]).unwrap();
        let glass = inst
            .block_table()
            .state("minecraft:red_stained_glass", &[])
            .unwrap();
        let bed = inst.block_table().state("minecraft:red_bed", &[]).unwrap();
        inst.place(base, map_stone); // map block (NOT in placed_blocks)

        let placed_wool = BlockPos::new(11, 70, 10);
        inst.place(placed_wool, wool);
        let shielded_wool = BlockPos::new(13, 70, 10);
        inst.place(shielded_wool, wool);
        let mut glass_wall = Vec::new();
        for dy in -1..=1 {
            for dz in -1..=1 {
                let gp = BlockPos::new(12, 70 + dy, 10 + dz);
                inst.place(gp, glass);
                glass_wall.push(gp);
            }
        }
        let bed_pos = arena.teams[0].bed;
        inst.place(bed_pos, bed);

        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .placed_blocks
            .extend([placed_wool, shielded_wool].into_iter().chain(glass_wall));

        // Glass rays shield `shielded_wool` from fireball centered at (11, 70, 10).
        let is_shielded = {
            let g = inst.resource::<BedWarsGame>().unwrap();
            crate::blast::is_protected(&inst, g, [11.0, 70.5, 10.5], shielded_wool, 0.25)
        };
        assert!(is_shielded, "blast-proof glass must shield block behind it");

        // Fireball Explode breaks `placed_wool` (Decision 5!) while sparing `base` (map) and `bed_pos`.
        let mut fb_exp = hk::Explode {
            entity: Some(999),
            cause: hk::ExplosionCause::Fireball,
            owner: Some(p1),
            center: [11.0, 70.5, 10.5],
            radius: 3.0,
            blocks: vec![base, placed_wool, shielded_wool, bed_pos],
            yield_: 1.0,
            cancelled: false,
        };
        inst.fire(&mut fb_exp);
        assert!(fb_exp.blocks.contains(&placed_wool));
        assert!(!fb_exp.blocks.contains(&base), "map blocks stay intact");
        assert!(!fb_exp.blocks.contains(&bed_pos), "beds stay protected");
        assert!(
            !fb_exp.blocks.contains(&shielded_wool),
            "glass-shielded block stays"
        );

        // Sudden Death dragon EntityBreakBlock: breaks placed blocks, spares map & bed!
        let placed_2 = BlockPos::new(14, 70, 10);
        inst.place(placed_2, wool);
        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .placed_blocks
            .insert(placed_2);
        let mut d_placed = hk::EntityBreakBlock {
            entity: 1,
            pos: placed_2,
            cancelled: false,
        };
        let mut d_map = hk::EntityBreakBlock {
            entity: 1,
            pos: base,
            cancelled: false,
        };
        let mut d_bed = hk::EntityBreakBlock {
            entity: 1,
            pos: bed_pos,
            cancelled: false,
        };
        inst.fire(&mut d_placed);
        inst.fire(&mut d_map);
        inst.fire(&mut d_bed);
        assert!(!d_placed.cancelled);
        assert!(d_map.cancelled);
        assert!(d_bed.cancelled);
    }

    #[test]
    fn shop_upgrades_traps_invis_and_bed_lifecycle() {
        let c = BedWarsContent::load().unwrap();
        let arena_1v1 = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::OneVsOne)
            .unwrap()
            .clone();
        let arena_solo = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::Solo)
            .unwrap()
            .clone();

        // Rating mode separation fix (Section 9).
        assert_eq!(arena_1v1.group.rating_mode(arena_1v1.max_in_team), "bedwars:1v1");
        assert_eq!(
            arena_solo.group.rating_mode(arena_solo.max_in_team),
            "bedwars:solo"
        );

        let mut inst = test_instance(&arena_1v1, &c);
        let p1 = Uuid::from_u128(20);
        let p2 = Uuid::from_u128(21);
        attach(&mut inst, p1, "Buyer");
        attach(&mut inst, p2, "Target");
        start_match(&mut inst, &[]);

        // Give currency & test shop buy (iron armor + fireball).
        let gold = inst.item_table().get("minecraft:gold_ingot").unwrap();
        let iron = inst.item_table().get("minecraft:iron_ingot").unwrap();
        let diamond = inst.item_table().get("minecraft:diamond").unwrap();
        inst.give(p1, ItemStack::new(gold, 16));
        inst.give(p1, ItemStack::new(iron, 40));
        inst.give(p1, ItemStack::new(diamond, 10));

        assert!(shop::buy_by_path(
            &mut inst,
            p1,
            "armor-category.category-content.iron-armor"
        ));
        assert_eq!(inst.resource::<BedWarsGame>().unwrap().players[&p1].armor_tier, 2);
        assert!(shop::buy_by_path(
            &mut inst,
            p1,
            "utility-category.category-content.fireball"
        ));
        assert!(upgrades::buy_upgrade(&mut inst, p1, "upgrade-swords"));
        assert!(upgrades::buy_trap(&mut inst, p1, "base-trap-3")); // alarm trap

        // Past the spawn protection at the start of a match.
        pass_seconds(&mut inst, 3);

        // Invisibility hides armor; enemy hit strips invis & reveals armor.
        inst.add_effect(p1, "minecraft:invisibility", 0, 200);
        inst.tick();
        assert!(inst.is_armor_hidden(p1));
        let mut dmg = EntityDamage {
            victim: p1,
            attacker: Some(p2),
            damage_type: "minecraft:player_attack".into(),
            damage: 2.0,
            final_damage: 2.0,
            cancelled: false,
        };
        inst.fire(&mut dmg);
        assert!(!inst.is_armor_hidden(p1));

        // Break p2's bed -> final kill p2 -> p1 team wins & match ends.
        let t2_idx = inst.resource::<BedWarsGame>().unwrap().team_of[&p2];
        let t2_bed = inst.resource::<BedWarsGame>().unwrap().teams[t2_idx].def.bed;
        let bed_st = inst.block_table().state("minecraft:red_bed", &[]).unwrap();
        inst.place(t2_bed, bed_st);
        let mut bb = BlockBreak {
            player: p1,
            pos: t2_bed,
            state: bed_st,
            drop_items: true,
            cancelled: false,
        };
        inst.fire(&mut bb);
        assert!(inst.resource::<BedWarsGame>().unwrap().teams[t2_idx].bed_destroyed);

        // Void death of p2 -> final elimination -> Ending state with BedWarsMatchRecord!
        let mut void_mv = PlayerMove {
            player: p2,
            from: [0.0, 65.0, 0.0],
            to: [0.0, arena_1v1.y_kill_height - 1.0, 0.0],
            cancelled: false,
        };
        inst.fire(&mut void_mv);
        let g = inst.resource::<BedWarsGame>().unwrap();
        assert_eq!(g.state, BwMatchState::Ending);
        assert_eq!(g.records.len(), 1);
        assert_eq!(g.records[0].rating_mode, "bedwars:1v1");
    }

    #[test]
    fn specials_and_addons() {
        let c = BedWarsContent::load().unwrap();
        let arena = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::Doubles)
            .unwrap()
            .clone();
        let mut inst = test_instance(&arena, &c);
        let p1 = Uuid::from_u128(30);
        let p2 = Uuid::from_u128(31);
        let p3 = Uuid::from_u128(32);
        attach(&mut inst, p1, "Mate1");
        attach(&mut inst, p2, "Mate2");
        attach(&mut inst, p3, "Enemy1");
        // Mate1 & Mate2 choose team 0; Enemy1 chooses team 1 so match stays active on disconnect.
        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .team_choices
            .insert(p1, 0);
        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .team_choices
            .insert(p2, 0);
        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .team_choices
            .insert(p3, 1);
        start_match(&mut inst, &[]);

        assert_eq!(inst.resource::<BedWarsGame>().unwrap().team_of[&p1], 0);
        assert_eq!(inst.resource::<BedWarsGame>().unwrap().team_of[&p2], 0);

        // GenSplit: Mate1 picks up 4 iron ingots within 2 blocks of Mate2 -> Mate2 gets 4 iron too!
        let t0_spawn = arena.teams[0].spawn.pos();
        inst.teleport(p1, t0_spawn, None);
        inst.teleport(p2, [t0_spawn[0] + 1.0, t0_spawn[1], t0_spawn[2]], None);
        let iron = inst.item_table().get("minecraft:iron_ingot").unwrap();
        inst.resource_mut::<BedWarsGame>()
            .unwrap()
            .gen_rt
            .items
            .insert(55);
        let mut pick = ItemPickup {
            player: p1,
            item_entity: 55,
            stack: ItemStack::new(iron, 4),
            cancelled: false,
        };
        inst.fire(&mut pick);
        assert!(shop::count_currency(&inst, p2, iron) >= 4);

        // Pop-up Tower places blocks across ticks when chest is placed.
        let chest_pos = BlockPos::new(15, 70, 15);
        let chest_st = inst.block_table().state("minecraft:chest", &[]).unwrap();
        let mut place_chest = BlockPlace {
            player: p1,
            pos: chest_pos,
            state: chest_st,
            against: BlockPos::new(15, 69, 15),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut place_chest);
        assert!(place_chest.cancelled);
        for _ in 0..80 {
            inst.tick();
        }
        assert!(inst.resource::<BedWarsGame>().unwrap().placed_blocks.len() > 50);

        // Sponge vanishes after 4 steps (every 8 ticks -> >32 ticks).
        let sp_pos = BlockPos::new(30, 70, 30);
        let sp_st = inst.block_table().state("minecraft:sponge", &[]).unwrap();
        inst.place(sp_pos, sp_st);
        let mut place_sp = BlockPlace {
            player: p1,
            pos: sp_pos,
            state: sp_st,
            against: BlockPos::new(30, 69, 30),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut place_sp);
        for _ in 0..40 {
            inst.tick();
        }
        assert!(inst.block_table().info(inst.block(sp_pos)).is_air);

        // AntiDrop cancels drop when 5 blocks below player are air.
        inst.teleport(p1, [60.0, 90.0, 60.0], None);
        let mut drop_ev = ItemDrop {
            player: p1,
            stack: ItemStack::new(iron, 1),
            cancelled: false,
        };
        inst.fire(&mut drop_ev);
        assert!(drop_ev.cancelled);

        // Rejoin within 300s keeps bed-alive teammate eligible!
        crate::on_leave(
            &mut inst,
            &mut hk::PlayerLeave {
                player: p1,
                reason: hk::LeaveReason::Disconnect,
            },
        );
        assert!(try_rejoin_player(&mut inst, p1));
    }

    #[test]
    fn bedwars_join_capacity_waiting_heal_and_force_start() {
        let c = BedWarsContent::load().unwrap();
        let arena_1v1 = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::OneVsOne)
            .unwrap()
            .clone();

        // Capacity (2 teams x 1): the third joiner becomes a spectator, not a participant.
        let mut inst = test_instance(&arena_1v1, &c);
        let p1 = Uuid::from_u128(40);
        let p2 = Uuid::from_u128(41);
        let p3 = Uuid::from_u128(42);
        attach(&mut inst, p1, "P1");
        attach(&mut inst, p2, "P2");
        attach(&mut inst, p3, "P3");
        {
            let g = inst.resource::<BedWarsGame>().unwrap();
            assert!(g.everyone.contains(&p1));
            assert!(g.everyone.contains(&p2));
            assert!(!g.everyone.contains(&p3));
            assert!(!g.join_order.contains(&p3));
            assert!(!g.team_of.contains_key(&p3));
            assert!(g.players.contains_key(&p3));
        }
        assert_eq!(inst.game_mode(p3), Some(3));
        start_match(&mut inst, &[]);
        assert!(!inst.resource::<BedWarsGame>().unwrap().team_of.contains_key(&p3));

        // Admin force start keeps counting down below min_players and ends a 1-team match.
        let mut inst = test_instance(&arena_1v1, &c);
        let solo = Uuid::from_u128(43);
        attach(&mut inst, solo, "Solo");
        inst.set_health(solo, 0.0);
        assert_eq!(inst.health(solo), Some(1.0));
        inst.tick();
        assert_eq!(inst.health(solo), Some(20.0));

        inst.execute_command(solo, "bw start");
        {
            let g = inst.resource::<BedWarsGame>().unwrap();
            assert_eq!(g.state, BwMatchState::Starting);
            assert!(g.forced_start);
            assert!(g.timer_secs <= 5);
        }
        for _ in 0..20 {
            inst.tick();
        }
        assert_eq!(
            inst.resource::<BedWarsGame>().unwrap().state,
            BwMatchState::Starting
        );
        for _ in 0..140 {
            inst.tick();
        }
        let g = inst.resource::<BedWarsGame>().unwrap();
        assert_eq!(g.state, BwMatchState::Ending);
        assert_eq!(g.records.len(), 1);
        assert!(g.records[0].winner_team.is_some());
    }

    #[test]
    fn bedwars_tnt_teammate_damage_bed_protection_and_draw_places() {
        let c = BedWarsContent::load().unwrap();
        let arena_doubles = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::Doubles)
            .unwrap()
            .clone();
        let mut inst = test_instance(&arena_doubles, &c);
        let p1 = Uuid::from_u128(50);
        let p2 = Uuid::from_u128(51);
        let p3 = Uuid::from_u128(52);
        attach(&mut inst, p1, "Mate1");
        attach(&mut inst, p2, "Mate2");
        attach(&mut inst, p3, "Enemy1");
        // Let the login load timer (60 ticks) expire so damage_player lands.
        for _ in 0..70 {
            inst.tick();
        }
        for (u, t) in [(p1, 0), (p2, 0), (p3, 1)] {
            inst.resource_mut::<BedWarsGame>()
                .unwrap()
                .team_choices
                .insert(u, t);
        }
        start_match(&mut inst, &[]);

        // Past the spawn protection at the start of a match.
        pass_seconds(&mut inst, 3);

        // TNT applies its configured teammate damage without crediting the owner.
        inst.teleport(p1, [20.0, 70.0, 20.0], None);
        inst.teleport(p2, [21.0, 70.0, 20.0], None);
        inst.teleport(p3, [40.0, 70.0, 40.0], None);
        let mut tnt = hk::Explode {
            entity: Some(900),
            cause: hk::ExplosionCause::Tnt,
            owner: Some(p1),
            center: [20.5, 70.0, 20.5],
            radius: 3.0,
            blocks: vec![],
            yield_: 1.0,
            cancelled: false,
        };
        inst.fire(&mut tnt);
        assert_eq!(inst.health(p2), Some(15.0));
        assert!(
            inst.resource::<BedWarsGame>().unwrap().players[&p2]
                .last_hit
                .is_none()
        );

        // A bed block that belongs to no arena team cannot be broken.
        let stray_bed = BlockPos::new(30, 70, 30);
        let bed_st = inst.block_table().state("minecraft:red_bed", &[]).unwrap();
        inst.place(stray_bed, bed_st);
        let mut bb = BlockBreak {
            player: p1,
            pos: stray_bed,
            state: bed_st,
            drop_items: true,
            cancelled: false,
        };
        inst.fire(&mut bb);
        assert!(bb.cancelled);

        // 50-minute GameEnd draw records surviving teams above eliminated teams.
        let arena_1v1 = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::OneVsOne)
            .unwrap()
            .clone();
        let mut inst = test_instance(&arena_1v1, &c);
        let q1 = Uuid::from_u128(60);
        let q2 = Uuid::from_u128(61);
        attach(&mut inst, q1, "Q1");
        attach(&mut inst, q2, "Q2");
        start_match(&mut inst, &[]);
        {
            let g = inst.resource_mut::<BedWarsGame>().unwrap();
            g.elapsed_secs = 2999;
            g.gen_rt.next_event_idx = 7;
        }
        tick_playing_second(&mut inst);
        let g = inst.resource::<BedWarsGame>().unwrap();
        assert_eq!(g.state, BwMatchState::Ending);
        assert_eq!(g.winner_team, None);
        assert_eq!(g.records.len(), 1);
        let places = &g.records[0].team_places;
        assert_eq!(places.len(), 2);
        // `MeteusMatches.onEnd`: without a winner the teams never eliminated share the first place.
        assert_eq!(places[0].1, 1);
        assert_eq!(places[1].1, 1);
        assert!(places.iter().all(|(_, _, members)| !members.is_empty()));

        // Match reset clears the accumulated records.
        inst.resource_mut::<BedWarsGame>().unwrap().timer_secs = 1;
        for _ in 0..25 {
            inst.tick();
        }
        let g = inst.resource::<BedWarsGame>().unwrap();
        assert_eq!(g.state, BwMatchState::Waiting);
        assert!(g.records.is_empty());
    }

    #[test]
    fn coin_rewards_reach_the_hub_ledger_and_fall_back_identically_without_db() {
        let c = BedWarsContent::load().unwrap();
        let arena = c
            .arenas
            .iter()
            .find(|a| a.group == ArenaGroup::OneVsOne)
            .unwrap()
            .clone();
        let p1 = Uuid::from_u128(70);
        let p2 = Uuid::from_u128(71);

        // Run 1: shared hub service present, no PostgreSQL handle. Quests are switched off so the
        // assertions see only BedWars' own coin rewards (quest payouts are covered separately).
        let hub = test_hub();
        hub.lock().progress.quests = None;
        hub.lock()
            .cache_profile(platform_db::profiles::PlayerProfile::new(p1, "P1"));
        hub.lock()
            .cache_profile(platform_db::profiles::PlayerProfile::new(p2, "P2"));
        let mut services = meteus_sim::Services::default();
        services.insert(hub.clone());
        let mut inst = test_instance_with_services(&arena, &c, services);
        play_coin_reward_match(&mut inst, p1, p2);

        let record_fields = {
            let g = inst.resource::<BedWarsGame>().unwrap();
            assert_eq!(g.state, BwMatchState::Ending);
            assert_eq!(g.records.len(), 1);
            // 5 (minute) + 10 (regular kill) + 60 (bed) + 40 (final kill) + 90 (win).
            assert_eq!(g.players[&p1].coins_earned, 205);
            assert_eq!(g.players[&p2].coins_earned, 5);
            assert_eq!(hub.lock().profile(p1).unwrap().coins, 205);
            assert_eq!(hub.lock().profile(p2).unwrap().coins, 5);
            assert!(
                !hub.lock().record_match(&build_match_record(
                    &g.records[0],
                    "bw-test",
                    50_000,
                    &HashMap::new(),
                    &HashMap::new(),
                )),
                "record_match is a no-op without a database handle"
            );
            (
                g.records[0].arena_id.clone(),
                g.records[0].rating_mode,
                g.records[0].duration_secs,
                g.records[0].winner_team.clone(),
                g.records[0].team_places.len(),
            )
        };

        // Run 2: no hub service at all -> existing in-memory behaviour is unchanged.
        let mut plain = test_instance(&arena, &c);
        play_coin_reward_match(&mut plain, p1, p2);
        let g = plain.resource::<BedWarsGame>().unwrap();
        assert_eq!(g.state, BwMatchState::Ending);
        assert_eq!(g.records.len(), 1);
        assert_eq!(g.players[&p1].coins_earned, 205);
        assert_eq!(g.players[&p2].coins_earned, 5);
        assert_eq!(
            (
                g.records[0].arena_id.clone(),
                g.records[0].rating_mode,
                g.records[0].duration_secs,
                g.records[0].winner_team.clone(),
                g.records[0].team_places.len(),
            ),
            record_fields
        );
    }

    #[test]
    fn bedwars_match_record_projects_to_platform_match_record() {
        let match_id = Uuid::from_u128(0xBEEF);
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        let rec = BedWarsMatchRecord {
            match_id,
            arena_id: "arena-1v1".into(),
            rating_mode: "bedwars:1v1",
            duration_secs: 30,
            winner_team: Some("Red".into()),
            team_places: vec![("Red".into(), 1, vec![p1]), ("Blue".into(), 2, vec![p2])],
        };
        let player_coins = HashMap::from([(p1, 205), (p2, 5)]);
        let counters = HashMap::from([(
            p1,
            MatchCounters {
                kills: 1,
                final_kills: 1,
                beds_destroyed: 1,
                ..MatchCounters::default()
            },
        )]);
        let out = build_match_record(&rec, "bw-test", 50_000, &player_coins, &counters);
        assert_eq!(out.match_id, match_id);
        assert_eq!(out.mode, "bedwars:1v1");
        assert_eq!(out.map.as_deref(), Some("arena-1v1"));
        assert_eq!(out.server, "bw-test");
        assert_eq!(out.started_at_ms, 20_000);
        assert_eq!(out.ended_at_ms, 50_000);
        assert_eq!(out.participants.len(), 2);
        let winner = out.participants.iter().find(|p| p.uuid == p1).unwrap();
        assert_eq!(winner.team.as_deref(), Some("Red"));
        assert_eq!(winner.placement, 1);
        assert!(winner.won);
        assert_eq!(winner.coins, 205);
        let loser = out.participants.iter().find(|p| p.uuid == p2).unwrap();
        assert_eq!(loser.team.as_deref(), Some("Blue"));
        assert_eq!(loser.placement, 2);
        assert!(!loser.won);
        assert_eq!(loser.coins, 5);
        assert_eq!(out.data["arena_id"], "arena-1v1");
        assert_eq!(out.data["rating_mode"], "bedwars:1v1");
        assert_eq!(out.data["duration_secs"], 30);
        assert_eq!(out.data["winner_team"], "Red");
        assert_eq!(out.data["team_places"].as_array().unwrap().len(), 2);
        // `MeteusDatabase.saveStats`: bedwars counters with non-zero increments only.
        assert_eq!(
            winner.counters,
            vec![
                ("bedwars".to_owned(), "wins".to_owned(), CounterOp::Add, 1),
                ("bedwars".to_owned(), "kills".to_owned(), CounterOp::Add, 1),
                ("bedwars".to_owned(), "final_kills".to_owned(), CounterOp::Add, 1),
                (
                    "bedwars".to_owned(),
                    "beds_destroyed".to_owned(),
                    CounterOp::Add,
                    1
                ),
                ("bedwars".to_owned(), "games_played".to_owned(), CounterOp::Add, 1),
            ]
        );
        assert_eq!(
            loser.counters,
            vec![
                ("bedwars".to_owned(), "losses".to_owned(), CounterOp::Add, 1),
                ("bedwars".to_owned(), "games_played".to_owned(), CounterOp::Add, 1),
            ]
        );
    }
}
