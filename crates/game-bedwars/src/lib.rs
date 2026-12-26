//! BedWars minigame (`crates/game-bedwars`): 32 arenas across 5 groups, Hypixel generator
//! timings & 50-minute progression, 27-ray blast protection, fireball & Sudden Death dragon
//! placed-block destruction, Pop-Up Tower, Egg Bridge, Bed Bug, Dream Defender, addons
//! (GenSplit, Sponge, AntiDrop, TeamSelector, Compass), item shop, team upgrades, traps,
//! invisibility armor hiding, 300s rejoin, separate 1v1/solo ratings, XP/coins, and `bwlobby`.

pub mod blast;
pub mod content;
pub mod generators;
pub mod shop;
pub mod specials;
pub mod state;
pub mod upgrades;
pub mod yaml;

use crate::content::{ArenaDef, ArenaGroup, BedWarsContent, LocationDef};
use crate::generators::TimelineEvent;
use crate::state::{BedWarsGame, BedWarsMatchRecord, BwMatchState, BwPlayerState, MenuKind};
use mc_data::blocks::BlockState;
use mc_text::Component;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_hub::runtime::SharedHub;
use meteus_sim::commands::{CommandTree, Parser, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Priority, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::profile::SimProfile;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

// ========================================================================= Server setups

fn cached_content() -> Option<&'static BedWarsContent> {
    static CONTENT: std::sync::OnceLock<Option<BedWarsContent>> = std::sync::OnceLock::new();
    CONTENT.get_or_init(|| BedWarsContent::load().ok()).as_ref()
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
        init: init_lobby_default,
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

fn init_lobby_default(inst: &mut Instance) {
    let (void_tp, void_height) = cached_content()
        .map(|c| (c.config.lobby_void_tp, c.config.lobby_void_height))
        .unwrap_or((true, 0.0));
    inst.insert_resource(LobbyState { void_tp, void_height });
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
    inst.insert_resource(BedWarsGame::new(
        arena.clone(),
        c.config.clone(),
        c.shop.clone(),
        c.upgrades.clone(),
        c.xp_rewards.clone(),
        c.money_rewards.clone(),
    ));
}

#[derive(Clone, Copy)]
struct LobbyState {
    void_tp: bool,
    void_height: f64,
}

pub fn install_lobby(reg: &mut Registry) {
    reg.hooks.block_break.on(|_, ev| ev.cancelled = true);
    reg.hooks.block_place.on(|_, ev| ev.cancelled = true);
    reg.hooks.damage.on(|_, ev| ev.cancelled = true);
    reg.hooks.item_drop.on(|_, ev| ev.cancelled = true);
    reg.hooks.player_move.on(|inst, ev| {
        if let Some(l) = inst.resource::<LobbyState>()
            && l.void_tp
            && ev.to[1] < l.void_height
        {
            inst.teleport(ev.player, [0.5, 112.0, 250.0], None);
        }
    });
    register_common_commands(&mut reg.commands);
}

pub fn install_arena(reg: &mut Registry) {
    reg.hooks.join.on(on_join);
    reg.hooks.leave.on(on_leave);
    reg.hooks.chat.on(on_chat);
    reg.hooks.interact.on(on_interact);
    reg.hooks.block_place.on(on_block_place);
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
    }
    let leave = tree.literal(ROOT, "leave");
    tree.executes(leave, CommandFn(cmd_leave));
    let rejoin = tree.literal(ROOT, "rejoin");
    tree.executes(rejoin, CommandFn(cmd_rejoin));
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
    inst.transfer(player, "lobby-1");
}

fn cmd_rejoin(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if !try_rejoin_player(inst, player) {
        inst.send_message(player, &Component::text("재접속할 수 있는 게임이 없습니다."));
    }
}

fn cmd_start(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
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

fn is_living_participant(inst: &Instance, player: Uuid) -> bool {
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

fn cmd_shop(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if is_living_participant(inst, player) {
        shop::open_shop_menu(inst, player, None);
    }
}

fn cmd_upgrades(inst: &mut Instance, player: Uuid, _: &meteus_sim::commands::Parsed<CommandFn>) {
    if is_living_participant(inst, player) {
        upgrades::open_upgrades_menu(inst, player);
    }
}

fn cmd_shout(inst: &mut Instance, player: Uuid, parsed: &meteus_sim::commands::Parsed<CommandFn>) {
    let msg = parsed.str("message").trim().to_owned();
    if msg.is_empty() {
        return;
    }
    let Some((cd, elapsed, name, team_tag, allow)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let ps = g.players.get(&player)?;
        if g.elapsed_secs < ps.last_shout_secs + g.config.shout_cooldown_secs && ps.last_shout_secs > 0 {
            let rem = ps.last_shout_secs + g.config.shout_cooldown_secs - g.elapsed_secs;
            return Some((rem, g.elapsed_secs, ps.name.clone(), String::new(), false));
        }
        let ti = g.team_of.get(&player).copied()?;
        let t = &g.teams[ti];
        let tag = format!(
            "{}[{}]</{}>",
            t.def.color.mini_tag(),
            t.def.name,
            t.def
                .color
                .mini_tag()
                .trim_start_matches('<')
                .trim_end_matches('>')
        );
        let name = ps.name.clone();
        if let Some(pm) = g.players.get_mut(&player) {
            pm.last_shout_secs = g.elapsed_secs;
        }
        Some((0, g.elapsed_secs, name, tag, true))
    }) else {
        return;
    };
    let _ = elapsed;
    if !allow {
        inst.send_message(
            player,
            &Component::text(format!("외치기는 {cd}초 후에 다시 사용할 수 있습니다.")),
        );
        return;
    }
    inst.broadcast_message(&Component::text(format!("[전체] {team_tag} {name}: {msg}")));
}

// ========================================================================= Hooks

fn on_join(inst: &mut Instance, ev: &mut hk::PlayerJoin) {
    let player = ev.player;
    let name = inst.player_name(player).unwrap_or("Player").to_owned();

    // Check 300s rejoin reservation during active play.
    let rejoin_ok = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| g.state == BwMatchState::Playing && g.rejoined_wait.contains_key(&player));
    if rejoin_ok && try_rejoin_player(inst, player) {
        return;
    }

    let Some((state, wait_loc, allow_selector, participant)) = inst.resource_mut::<BedWarsGame>().map(|g| {
        g.players
            .entry(player)
            .or_insert_with(|| BwPlayerState::new(name.clone(), &g.shop));

        let max_players = g.teams.len() * g.arena.max_in_team;
        let participant = matches!(g.state, BwMatchState::Waiting | BwMatchState::Starting)
            && (max_players == 0 || g.everyone.len() < max_players);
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
        (g.state, g.arena.waiting, g.arena.max_in_team >= 2, participant)
    }) else {
        return;
    };

    if participant && matches!(state, BwMatchState::Waiting | BwMatchState::Starting) {
        inst.set_game_mode_of(player, 2);
        inst.teleport(player, wait_loc.pos(), Some((wait_loc.yaw, wait_loc.pitch)));
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items.fill(ItemStack::EMPTY);
        }
        if allow_selector
            && let Some(id) = inst.item_table().get("minecraft:white_wool")
            && let Some(inv) = inst.inventory_mut(player)
        {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::ItemName(Component::text("팀 선택")));
            inv.items[4] = st;
        }
        if let Some(id) = inst.item_table().get("minecraft:red_bed")
            && let Some(inv) = inst.inventory_mut(player)
        {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::ItemName(Component::text("나가기")));
            inv.items[8] = st;
        }
    } else {
        inst.set_game_mode_of(player, 3);
        inst.teleport(player, wait_loc.pos(), Some((wait_loc.yaw, wait_loc.pitch)));
    }
}

pub fn try_rejoin_player(inst: &mut Instance, player: Uuid) -> bool {
    let Some((ti, bed_alive, respawn_secs, wait_loc)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let (ti, exp) = g.rejoined_wait.remove(&player)?;
        if g.elapsed_secs > exp {
            return None;
        }
        let t = g.teams.get_mut(ti)?;
        if t.eliminated {
            return None;
        }
        let bed_alive = !t.bed_destroyed;
        if bed_alive {
            t.members.insert(player);
            t.alive.insert(player);
            g.everyone.insert(player);
            g.team_of.insert(player, ti);
            if let Some(ps) = g.players.get_mut(&player) {
                ps.respawn_timer_secs = Some(g.config.player_respawn_secs.max(1));
            }
        }
        Some((
            ti,
            bed_alive,
            g.config.player_respawn_secs.max(1),
            g.arena.waiting,
        ))
    }) else {
        return false;
    };

    if bed_alive {
        let tname = inst
            .resource::<BedWarsGame>()
            .map(|g| g.teams[ti].def.name.clone());
        inst.set_team(player, tname);
        inst.set_game_mode_of(player, 3);
        inst.teleport(player, wait_loc.pos(), None);
        inst.send_message(
            player,
            &Component::text(format!(
                "게임에 재접속했습니다! {respawn_secs}초 후 리스폰됩니다."
            )),
        );
        true
    } else {
        inst.set_game_mode_of(player, 3);
        inst.teleport(player, wait_loc.pos(), None);
        inst.send_message(
            player,
            &Component::text("침대가 파괴되어 관전자 모드로 전환되었습니다."),
        );
        true
    }
}

fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let check_end = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        g.everyone.remove(&player);
        g.join_order.retain(|&u| u != player);
        g.team_choices.remove(&player);
        let ti = g.team_of.get(&player).copied()?;
        if g.state == BwMatchState::Playing {
            let bed_alive = !g.teams[ti].bed_destroyed;
            g.teams[ti].alive.remove(&player);
            if bed_alive {
                let exp = g.elapsed_secs + g.config.rejoin_time_secs;
                g.rejoined_wait.insert(player, (ti, exp));
            }
            if g.teams[ti].alive.is_empty() && !bed_alive && !g.teams[ti].eliminated {
                g.teams[ti].eliminated = true;
                g.eliminated_order.push(ti);
            }
            return Some(ti);
        } else if g.state == BwMatchState::Starting
            && (g.everyone.is_empty() || (!g.forced_start && g.everyone.len() < g.arena.min_players))
        {
            g.state = BwMatchState::Waiting;
            g.forced_start = false;
            g.timer_secs = g.config.countdown_regular;
        }
        None
    });
    if check_end.is_some() {
        check_match_winner(inst);
    }
}

fn on_chat(inst: &mut Instance, ev: &mut hk::Chat) {
    let player = ev.player;
    let Some((state, ti, pname, tname)) = inst.resource::<BedWarsGame>().map(|g| {
        let pname = g
            .players
            .get(&player)
            .map_or("Player", |p| p.name.as_str())
            .to_owned();
        let ti = g.team_of.get(&player).copied();
        let tname = ti
            .and_then(|i| g.teams.get(i))
            .map(|t| t.def.name.clone())
            .unwrap_or_default();
        (g.state, ti, pname, tname)
    }) else {
        return;
    };
    // Waiting / Starting / Ending keep the vanilla instance chat.
    if state != BwMatchState::Playing {
        return;
    }
    ev.cancelled = true;
    if is_living_participant(inst, player) {
        let recipients: Vec<Uuid> = inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
            ti.and_then(|i| g.teams.get(i))
                .map(|t| t.members.iter().copied().collect())
                .unwrap_or_default()
        });
        let msg = Component::text(format!("[팀 {}] {pname}: {}", tname, ev.message));
        for r in recipients {
            inst.send_message(r, &msg);
        }
        return;
    }
    // Dead / eliminated / reconnecting participants talk with spectators only.
    let msg = Component::text(format!("[관전] {pname}: {}", ev.message));
    for u in inst.players() {
        if inst.game_mode(u) == Some(3) {
            inst.send_message(u, &msg);
        }
    }
}

fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    let selected_slot = inst.inventory(player).map(|inv| inv.selected).unwrap_or(0);
    let selected_name = inst
        .inventory(player)
        .map(|inv| inst.item_table().info(inv.selected_item().item).name.clone())
        .unwrap_or_default();

    let Some(state) = inst.resource::<BedWarsGame>().map(|g| g.state) else {
        return;
    };
    if matches!(state, BwMatchState::Waiting | BwMatchState::Starting) {
        if matches!(
            ev.action,
            hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
        ) {
            if selected_slot == 4 && selected_name == "minecraft:white_wool" {
                ev.cancelled = true;
                specials::open_team_selector(inst, player);
            } else if selected_slot == 8 && selected_name == "minecraft:red_bed" {
                ev.cancelled = true;
                inst.transfer(player, "lobby-1");
            }
        }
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
    }

    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) {
        return;
    }

    match selected_name.as_str() {
        "minecraft:fire_charge" => {
            ev.cancelled = true;
            fire_bedwars_fireball(inst, player);
        }
        "minecraft:iron_golem_spawn_egg" => {
            ev.cancelled = true;
            let spawn_pos = ev
                .pos
                .map(|b| [b.x as f64 + 0.5, b.y as f64 + 1.0, b.z as f64 + 0.5])
                .or_else(|| inst.position(player))
                .unwrap_or([0.0, 65.0, 0.0]);
            consume_selected_one(inst, player);
            specials::spawn_dream_defender(inst, player, spawn_pos);
        }
        "minecraft:milk_bucket" => {
            ev.cancelled = true;
            consume_selected_one(inst, player);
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
        "minecraft:compass" if selected_slot == 8 => {
            ev.cancelled = true;
            specials::open_compass_menu(inst, player);
        }
        _ => {}
    }
}

fn consume_selected_one(inst: &mut Instance, player: Uuid) {
    if let Some(inv) = inst.inventory_mut(player) {
        let s = inv.selected;
        if inv.items[s].count > 1 {
            inv.items[s].count -= 1;
        } else {
            inv.items[s] = ItemStack::EMPTY;
        }
    }
}

fn fire_bedwars_fireball(inst: &mut Instance, player: Uuid) {
    let now = inst.ticks();
    let Some((power, cooldown, ok)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        let ps = g.players.get_mut(&player)?;
        if now < ps.last_fireball_tick + g.config.fireball_cooldown_ticks && ps.last_fireball_tick > 0 {
            return Some((
                g.config.fireball_explosion_size,
                g.config.fireball_cooldown_ticks,
                false,
            ));
        }
        ps.last_fireball_tick = now;
        Some((
            g.config.fireball_explosion_size,
            g.config.fireball_cooldown_ticks,
            true,
        ))
    }) else {
        return;
    };
    let _ = cooldown;
    if !ok {
        return;
    }
    consume_selected_one(inst, player);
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
        let ok = g.state == BwMatchState::Playing
            && ev.pos.y < g.arena.max_build_y
            && !g.is_region_protected(ev.pos);
        (ok, g.config.tnt_auto_ignite, g.config.tnt_fuse_ticks)
    }) else {
        return;
    };
    if !allowed {
        ev.cancelled = true;
        return;
    }
    if bname == "minecraft:tnt" && auto_tnt {
        ev.cancelled = true;
        consume_selected_one(inst, player);
        inst.spawn_tnt(
            [ev.pos.x as f64 + 0.5, ev.pos.y as f64, ev.pos.z as f64 + 0.5],
            Some(player),
            Some(fuse),
        );
        return;
    }
    if bname == "minecraft:chest" {
        ev.cancelled = true;
        consume_selected_one(inst, player);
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
        enum BedAction {
            Cancel,
            BreakEnemy(usize, BlockPos),
        }
        let act = inst.resource::<BedWarsGame>().and_then(|g| {
            if g.state != BwMatchState::Playing {
                return Some(BedAction::Cancel);
            }
            let owner_ti = g.bed_owner(ev.pos)?;
            if g.team_of.get(&player).copied() == Some(owner_ti) {
                return Some(BedAction::Cancel);
            }
            Some(BedAction::BreakEnemy(owner_ti, ev.pos))
        });
        match act {
            Some(BedAction::Cancel) => {
                ev.cancelled = true;
                inst.send_message(player, &Component::text("자신의 침대는 파괴할 수 없습니다!"));
            }
            Some(BedAction::BreakEnemy(ti, bpos)) => {
                ev.cancelled = true;
                destroy_bed_at(inst, Some(player), ti, bpos);
            }
            None => {
                // A bed block that does not belong to any arena team stays protected.
                ev.cancelled = true;
            }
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
    }
}

fn destroy_bed_at(inst: &mut Instance, breaker: Option<Uuid>, team_idx: usize, pos: BlockPos) {
    // Destroy both bed halves cleanly (no bed item drops).
    let mut cleared = vec![pos];
    for off in [
        BlockPos::new(pos.x + 1, pos.y, pos.z),
        BlockPos::new(pos.x - 1, pos.y, pos.z),
        BlockPos::new(pos.x, pos.y, pos.z + 1),
        BlockPos::new(pos.x, pos.y, pos.z - 1),
    ] {
        let name = &inst.block_table().block_of(inst.block(off)).name;
        if name.ends_with("_bed") {
            cleared.push(off);
        }
    }
    let mut orig_beds = Vec::new();
    for bp in cleared {
        orig_beds.push((bp, inst.block(bp)));
        inst.place(bp, BlockState::AIR);
    }

    let Some((tname, xp_rew, coin_rew, bname, team_eliminated, coin_grant)) =
        inst.resource_mut::<BedWarsGame>().and_then(|g| {
            let match_id = g.match_id;
            let t = g.teams.get_mut(team_idx)?;
            if t.bed_destroyed {
                return None;
            }
            g.original_beds.extend(orig_beds);
            t.bed_destroyed = true;
            let mut team_eliminated = false;
            if t.alive.is_empty() && !t.eliminated {
                t.eliminated = true;
                g.eliminated_order.push(team_idx);
                team_eliminated = true;
            }
            let tname = t.def.name.clone();
            let xp = g.xp_rewards.bed_destroyed;
            let coin = g.money_rewards.bed_destroyed;
            let mut bname = String::from("이벤트");
            let mut coin_grant = None;
            if let Some(bu) = breaker
                && let Some(ps) = g.players.get_mut(&bu)
            {
                ps.beds_broken += 1;
                ps.xp_earned += xp;
                ps.coins_earned += coin;
                bname = ps.name.clone();
                coin_grant = Some((bu, coin, format!("{match_id}:bed:{team_idx}")));
            }
            Some((tname, xp, coin, bname, team_eliminated, coin_grant))
        })
    else {
        return;
    };
    let _ = (xp_rew, coin_rew);
    apply_hub_coin_changes(inst, coin_grant);
    // `MeteusQuests.onBed`: the breaker reports `bedwars:bed_break`.
    if let Some(bu) = breaker {
        report_quest_event(inst, bu, "bedwars:bed_break", 1);
    }
    inst.broadcast_message(&Component::text(format!(
        "침대 파괴 > {bname}님이 {tname} 팀의 침대를 파괴했습니다!"
    )));
    inst.play_sound(
        [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5],
        "minecraft:entity.ender_dragon.growl",
        7,
        1.0,
        1.0,
    );
    if team_eliminated {
        check_match_winner(inst);
    }
}

fn on_item_drop(inst: &mut Instance, ev: &mut hk::ItemDrop) {
    let state = inst.resource::<BedWarsGame>().map(|g| g.state);
    if state != Some(BwMatchState::Playing) || specials::is_over_void_5_blocks(inst, ev.player) {
        ev.cancelled = true;
    }
}

fn on_item_pickup(inst: &mut Instance, ev: &mut hk::ItemPickup) {
    specials::handle_gen_split(inst, ev.player, &ev.stack);
    if ev.cancelled || ev.stack.count <= 0 {
        return;
    }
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
    let playing = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| g.state == BwMatchState::Playing);
    if playing {
        report_quest_event(
            inst,
            ev.player,
            &format!("bedwars:collect:{material}"),
            ev.stack.count,
        );
    }
}

fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let menu = inst
        .resource::<BedWarsGame>()
        .and_then(|g| g.players.get(&ev.player)?.active_menu);
    let Some(m) = menu else {
        return;
    };
    ev.cancelled = true;
    let slot = ev.slot as usize;
    match m {
        MenuKind::ShopMain => shop::handle_shop_click(inst, ev.player, slot, None),
        MenuKind::ShopCategory(ci) => shop::handle_shop_click(inst, ev.player, slot, Some(ci)),
        MenuKind::UpgradesMain => upgrades::handle_upgrades_click(inst, ev.player, slot),
        MenuKind::Traps => upgrades::handle_traps_click(inst, ev.player, slot),
        MenuKind::TeamSelector => {
            if let Some(ti) = slot.checked_sub(10)
                && let Some(g) = inst.resource_mut::<BedWarsGame>()
                && ti < g.teams.len()
            {
                let taken = g.team_choices.values().filter(|&&c| c == ti).count();
                if taken < g.arena.max_in_team {
                    g.team_choices.insert(ev.player, ti);
                }
            }
        }
        MenuKind::CompassMain if slot == 15 => {
            let first_enemy = inst.resource::<BedWarsGame>().and_then(|g| {
                let own = g.team_of.get(&ev.player).copied();
                g.teams
                    .iter()
                    .enumerate()
                    .find_map(|(i, t)| (Some(i) != own && !t.eliminated).then_some(i))
            });
            if let Some(ti) = first_enemy {
                specials::buy_tracker(inst, ev.player, ti);
            }
        }
        _ => {}
    }
}

fn on_inventory_close(inst: &mut Instance, ev: &mut hk::InventoryClose) {
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&ev.player)
    {
        ps.active_menu = None;
    }
}

fn on_player_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let void_kill = inst.resource::<BedWarsGame>().is_some_and(|g| {
        g.state == BwMatchState::Playing
            && g.teams.iter().any(|t| t.alive.contains(&player))
            && ev.to[1] <= g.arena.y_kill_height
            && inst.game_mode(player) != Some(3)
    });
    if void_kill {
        handle_player_killed(inst, player, None);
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
        if g.state != BwMatchState::Playing {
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

    if let Some(att) = ev.attacker {
        let same_team = inst
            .resource::<BedWarsGame>()
            .is_some_and(|g| g.team_of.get(&att) == g.team_of.get(&ev.victim));
        if !same_team
            && let Some(g) = inst.resource_mut::<BedWarsGame>()
            && let Some(ps) = g.players.get_mut(&ev.victim)
        {
            ps.last_hit = Some((att, now));
        }
        if inst.has_effect(ev.victim, "minecraft:invisibility") {
            inst.remove_effect(ev.victim, "minecraft:invisibility");
            inst.set_hide_armor(ev.victim, false);
        }
    }
}

fn on_death(inst: &mut Instance, ev: &mut hk::PlayerDeath) {
    ev.cancelled = true;
    let state = inst.resource::<BedWarsGame>().map(|g| g.state);
    if state == Some(BwMatchState::Playing) {
        handle_player_killed(inst, ev.player, ev.killer);
    } else if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        // A cancelled death leaves the player at 1 health; restore them next tick.
        g.pending_heal.insert(ev.player);
    }
}

fn on_launch_projectile(inst: &mut Instance, ev: &mut hk::PlayerLaunchProjectile) {
    let item_name = inst.item_table().info(ev.item.item).name.as_str();
    if item_name == "minecraft:egg" {
        specials::start_egg_bridge(inst, ev.player, ev.projectile);
    } else if item_name == "minecraft:snowball"
        && let Some(pos) = inst.position(ev.player)
    {
        specials::spawn_bed_bug(inst, ev.player, [pos[0], pos[1] + 0.5, pos[2]]);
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
        specials::tick_sponges(inst);
        specials::tick_temp_mobs(inst);
        tick_generators(inst);
        if inst.ticks().is_multiple_of(5) {
            specials::tick_compass_tracking(inst);
        }
    }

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
        Some(BwMatchState::Waiting) => {}
        Some(BwMatchState::Starting) => {
            let start_now = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
                if g.everyone.is_empty() || (!g.forced_start && g.everyone.len() < g.arena.min_players) {
                    g.state = BwMatchState::Waiting;
                    g.forced_start = false;
                    g.timer_secs = g.config.countdown_regular;
                    false
                } else {
                    g.timer_secs = g.timer_secs.saturating_sub(1);
                    g.timer_secs == 0
                }
            });
            if start_now {
                start_match(inst, &[]);
                check_match_winner(inst);
            }
        }
        Some(BwMatchState::Playing) => {
            tick_playing_second(inst);
        }
        Some(BwMatchState::Ending) => {
            let close_now = inst.resource_mut::<BedWarsGame>().is_some_and(|g| {
                g.timer_secs = g.timer_secs.saturating_sub(1);
                g.timer_secs == 0
            });
            if close_now {
                for u in inst.players() {
                    inst.transfer(u, "bwlobby");
                }
                inst.resource_scope(|inst, g: &mut BedWarsGame| {
                    g.reset_for_next_match(inst);
                });
            }
        }
        None => {}
    }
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
    let Some((timeline_ev, respawns, minute_grants, any_expired)) =
        inst.resource_mut::<BedWarsGame>().map(|g| {
            g.elapsed_secs += 1;
            let ev = g.gen_rt.check_timeline(g.elapsed_secs);
            let mut respawns = Vec::new();
            for (&u, ps) in &mut g.players {
                if let Some(rem) = &mut ps.respawn_timer_secs {
                    *rem = rem.saturating_sub(1);
                    if *rem == 0 {
                        respawns.push(u);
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
            let mut any_expired = false;
            for (u, ti) in expired {
                any_expired = true;
                g.team_of.remove(&u);
                if let Some(ps) = g.players.get_mut(&u) {
                    ps.respawn_timer_secs = None;
                }
                let mut eliminated_now = false;
                if let Some(t) = g.teams.get_mut(ti) {
                    t.members.remove(&u);
                    t.alive.remove(&u);
                    if t.members.is_empty() && !t.eliminated {
                        t.eliminated = true;
                        eliminated_now = true;
                    }
                }
                if eliminated_now {
                    g.eliminated_order.push(ti);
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
            (ev, respawns, minute_grants, any_expired)
        })
    else {
        return;
    };
    apply_hub_coin_changes(inst, minute_grants);

    for u in respawns {
        respawn_player(inst, u);
    }

    upgrades::tick_upgrades_second(inst);

    if let Some(ev) = timeline_ev {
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
                            .filter(|(_, t)| !t.bed_destroyed && !t.eliminated)
                            .map(|(i, t)| (i, t.def.bed))
                            .collect()
                    });
                for (ti, pos) in beds {
                    destroy_bed_at(inst, None, ti, pos);
                }
            }
            TimelineEvent::SuddenDeath | TimelineEvent::ExtraDragon => {
                spawn_sudden_death_dragons(inst);
            }
            TimelineEvent::GameEnd => {
                finish_match(inst, None);
            }
        }
    }
    if any_expired {
        check_match_winner(inst);
    }
}

pub fn spawn_sudden_death_dragons(inst: &mut Instance) {
    let specs: Vec<(String, [f64; 3], BlockPos, usize)> =
        inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
            let center = g.arena.waiting.block_pos();
            g.teams
                .iter()
                .filter(|t| !t.eliminated && !t.alive.is_empty())
                .map(|t| {
                    let count = 1 + usize::from(t.dragon_buff);
                    (t.def.name.clone(), t.def.spawn.pos(), center, count)
                })
                .collect()
        });
    for (tname, spawn_pos, center, count) in specs {
        for i in 0..count {
            let p = [spawn_pos[0], spawn_pos[1] + 25.0 + (i as f64 * 4.0), spawn_pos[2]];
            inst.spawn_dragon(p, center, Some(&tname));
        }
    }
}

/// Starts a match cleanly (also callable from tests via `resource_scope`).
pub fn start_match(inst: &mut Instance, parties: &[Vec<Uuid>]) {
    let mut spawns = Vec::new();
    let has_game = inst.resource::<BedWarsGame>().is_some();
    if !has_game {
        return;
    }
    inst.resource_scope(|inst, g: &mut BedWarsGame| {
        g.state = BwMatchState::Playing;
        g.match_id = Uuid::new_v4();
        g.forced_start = false;
        g.elapsed_secs = 0;
        g.gen_rt = crate::generators::GeneratorRuntime::default();
        specials::assign_teams(inst, g, parties);
        for t in &mut g.teams {
            if t.members.is_empty() {
                t.eliminated = true;
                continue;
            }
            for &u in &t.members {
                spawns.push((u, t.def.spawn));
            }
        }
    });

    for (u, spawn) in spawns {
        inst.set_game_mode_of(u, 0);
        inst.teleport(u, spawn.pos(), Some((spawn.yaw, spawn.pitch)));
        inst.set_health(u, 20.0);
        inst.set_food(u, 20, 20.0);
        shop::give_spawn_kit(inst, u);
    }
}

pub fn handle_player_killed(inst: &mut Instance, victim: Uuid, direct_killer: Option<Uuid>) {
    let now = inst.ticks();
    let Some((killer, final_kill, wait_loc, coin_grant)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let ti = *g.team_of.get(&victim)?;
        if !g.teams[ti].alive.contains(&victim) {
            return None;
        }
        let match_id = g.match_id;
        let killer = direct_killer.or_else(|| {
            g.players
                .get(&victim)?
                .last_hit
                .filter(|(_, tick)| now.saturating_sub(*tick) <= 200)
                .map(|(k, _)| k)
        });
        let bed_gone = g.teams[ti].bed_destroyed;

        // Tool downgrade on death (Pickaxe & Axe decrease 1 tier, minimum 1).
        let xp_gain = if bed_gone {
            g.xp_rewards.final_kill
        } else {
            g.xp_rewards.regular_kill
        };
        let coin_gain = if bed_gone {
            g.money_rewards.final_kill
        } else {
            g.money_rewards.regular_kill
        };
        if let Some(ps) = g.players.get_mut(&victim) {
            ps.last_hit = None;
            ps.invis_until_tick = 0;
            ps.tracker_team = None;
            if ps.pickaxe_tier > 1 {
                ps.pickaxe_tier -= 1;
            }
            if ps.axe_tier > 1 {
                ps.axe_tier -= 1;
            }
            if bed_gone {
                ps.final_deaths += 1;
                g.teams[ti].alive.remove(&victim);
            } else {
                ps.deaths += 1;
                ps.respawn_timer_secs = Some(g.config.player_respawn_secs.max(1));
            }
        }
        let mut coin_grant = None;
        if let Some(k) = killer
            && k != victim
            && let Some(kps) = g.players.get_mut(&k)
        {
            if bed_gone {
                kps.final_kills += 1;
            } else {
                kps.kills += 1;
            }
            kps.xp_earned += xp_gain;
            kps.coins_earned += coin_gain;
            let kind = if bed_gone { "final_kill" } else { "kill" };
            coin_grant = Some((k, coin_gain, format!("{match_id}:{kind}:{now}:{victim}")));
        }
        if bed_gone && g.teams[ti].alive.is_empty() && !g.teams[ti].eliminated {
            g.teams[ti].eliminated = true;
            g.eliminated_order.push(ti);
        }
        Some((killer, bed_gone, g.arena.waiting, coin_grant))
    }) else {
        return;
    };
    apply_hub_coin_changes(inst, coin_grant);
    cosmetics::on_kill(inst, killer, victim, cosmetics::KillLine::Equipped);

    // `MeteusQuests.onKill`: a kill while the killer's bed stands, near that bed (`island_radius`).
    if let Some(k) = killer
        && k != victim
        && defend_ok(inst, k, victim)
    {
        report_quest_event(inst, k, "bedwars:defend", 1);
    }

    // Transfer BedWars currencies (iron/gold/diamond/emerald) directly to killer and clear victim inventory.
    if let Some(inv) = inst.inventory_mut(victim).map(|inv| {
        let copy = inv.items.clone();
        inv.items.fill(ItemStack::EMPTY);
        copy
    }) && let Some(k) = killer
        && k != victim
    {
        for st in &inv {
            if st.is_empty() {
                continue;
            }
            let name = inst.item_table().info(st.item).name.as_str();
            if matches!(
                name,
                "minecraft:iron_ingot" | "minecraft:gold_ingot" | "minecraft:diamond" | "minecraft:emerald"
            ) {
                let _ = inst.give(k, st.clone());
            }
        }
    }

    inst.clear_player_effects(victim);
    inst.set_hide_armor(victim, false);
    inst.set_game_mode_of(victim, 3);
    inst.teleport(victim, wait_loc.pos(), None);

    if final_kill {
        inst.send_message(victim, &Component::text("최종 사망! 탈락했습니다."));
        check_match_winner(inst);
    } else {
        let respawn_secs = inst
            .resource::<BedWarsGame>()
            .map_or(5, |g| g.config.player_respawn_secs);
        inst.send_message(
            victim,
            &Component::text(format!("사망했습니다. {respawn_secs}초 후 리스폰됩니다.")),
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
}

fn check_match_winner(inst: &mut Instance) {
    let winner = inst.resource::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let remaining: Vec<usize> = g
            .teams
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.members.is_empty() && !t.eliminated)
            .map(|(i, _)| i)
            .collect();
        if remaining.len() == 1 {
            Some(Some(remaining[0]))
        } else if remaining.is_empty() {
            Some(None)
        } else {
            None
        }
    });
    if let Some(win_opt) = winner {
        finish_match(inst, win_opt);
    }
}

fn finish_match(inst: &mut Instance, winner: Option<usize>) {
    let Some((rec, win_grants, player_coins, match_counters)) =
        inst.resource_mut::<BedWarsGame>().and_then(|g| {
            if g.state == BwMatchState::Ending {
                return None;
            }
            g.state = BwMatchState::Ending;
            g.winner_team = winner;
            g.timer_secs = g.config.countdown_restart;
            let match_id = g.match_id;

            let mut win_grants = Vec::new();
            if let Some(wi) = winner {
                let xpw = g.xp_rewards.game_win;
                let cw = g.money_rewards.game_win;
                for &u in &g.teams[wi].members {
                    if let Some(ps) = g.players.get_mut(&u) {
                        ps.xp_earned += xpw;
                        ps.coins_earned += cw;
                        win_grants.push((u, cw, format!("{match_id}:win")));
                    }
                }
            }

            let mut places: Vec<(String, usize, Vec<Uuid>)> = Vec::new();
            let mut next_place = 1usize;
            if let Some(wi) = winner {
                let t = &g.teams[wi];
                places.push((t.def.name.clone(), 1, t.members.iter().copied().collect()));
                next_place = 2;
            } else {
                // Draw / 50-minute GameEnd: surviving teams rank above already-eliminated teams.
                for t in &g.teams {
                    if !t.members.is_empty() && !t.eliminated {
                        places.push((
                            t.def.name.clone(),
                            next_place,
                            t.members.iter().copied().collect(),
                        ));
                        next_place += 1;
                    }
                }
            }
            for &ei in g.eliminated_order.iter().rev() {
                if Some(ei) != winner {
                    let t = &g.teams[ei];
                    if !places.iter().any(|(n, _, _)| n == &t.def.name) {
                        places.push((
                            t.def.name.clone(),
                            next_place,
                            t.members.iter().copied().collect(),
                        ));
                        next_place += 1;
                    }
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
            Some((rec, win_grants, player_coins, match_counters))
        })
    else {
        return;
    };

    apply_hub_coin_changes(inst, win_grants);
    // `MeteusQuests.onEnd` (LOW, before the match is recorded at MONITOR): winners report
    // `bedwars:win`, every online participant `bedwars:play`, then `Quests.gameOver` drops the
    // match's per-game challenge counts.
    let online: HashSet<Uuid> = inst.players().into_iter().collect();
    let game = rec.match_id.to_string();
    for (team, _, members) in &rec.team_places {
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
        let record = build_match_record(
            &rec,
            inst.name(),
            meteus_hub::runtime::now_ms(),
            &player_coins,
            &match_counters,
        );
        hub.lock().record_match(&record);
    }

    for (team, _, members) in &rec.team_places {
        if rec.winner_team.as_deref() == Some(team.as_str()) {
            cosmetics::on_win(inst, members);
        }
    }
    if let Some(wn) = &rec.winner_team {
        inst.broadcast_message(&Component::text(format!("게임 종료! 승리 팀: {wn}")));
    } else {
        inst.broadcast_message(&Component::text("무승부로 게임이 종료되었습니다."));
    }
    for u in inst.players() {
        inst.set_game_mode_of(u, 2);
        inst.set_allow_flight(u, true);
        inst.set_flying(u, true);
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

// Suppress unused warning if LocationDef used only via content
#[allow(dead_code)]
fn _keep_types(_: LocationDef, _: ArenaGroup, _: HashSet<BlockPos>, _: HashMap<String, i32>) {}

// ========================================================================= Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{BedWarsContent, level_from_xp};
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

    fn void_template() -> Arc<Template> {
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

    fn test_instance(arena: &ArenaDef, c: &BedWarsContent) -> Instance {
        let mut inst = Instance::new(
            sim_ctx(),
            &arena.id,
            void_template(),
            (arena.waiting.pos(), 0.0),
            &arena_setup(arena.clone(), c),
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

    fn test_instance_with_services(
        arena: &ArenaDef,
        c: &BedWarsContent,
        services: meteus_sim::Services,
    ) -> Instance {
        let mut inst = Instance::new_with_services(
            sim_ctx(),
            &arena.id,
            void_template(),
            (arena.waiting.pos(), 0.0),
            &arena_setup(arena.clone(), c),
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

    fn test_hub() -> Arc<SharedHub> {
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

    fn attach(inst: &mut Instance, uuid: Uuid, name: &str) {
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
        assert_eq!(places[0].1, 1);
        assert_eq!(places[1].1, 2);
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
