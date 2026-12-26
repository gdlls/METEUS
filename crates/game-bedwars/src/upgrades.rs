//! BedWars Team Upgrades menu, Forge/Sharpness/Protection/Haste/HealPool/DragonBuff,
//! Base Traps (queue limit 3, escalating cost 1/2/3 diamonds, 30s trigger cooldown).

use crate::content::Currency;
use crate::generators::forge_cost;
use crate::lang::lang;
use crate::shop::{take_payment, takes_sharpness};
use crate::state::{BedWarsGame, BwMatchState, MenuKind, TeamState};
use crate::{open_game_menu, sounds, tell};
use mc_text::Component;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use uuid::Uuid;

/// `(slot, id, icon)` of the upgrades menu.
const UPGRADES: [(usize, &str, &str); 6] = [
    (10, "upgrade-swords", "minecraft:iron_sword"),
    (11, "upgrade-armor", "minecraft:iron_chestplate"),
    (12, "upgrade-miner", "minecraft:golden_pickaxe"),
    (13, "upgrade-forge", "minecraft:furnace"),
    (14, "upgrade-heal-pool", "minecraft:beacon"),
    (15, "upgrade-dragon", "minecraft:dragon_egg"),
];
const TRAPS_SLOT: usize = 16;
const TRAPS: [(usize, &str, &str); 5] = [
    (10, "base-trap-1", "minecraft:tripwire_hook"),
    (11, "base-trap-2", "minecraft:feather"),
    (12, "base-trap-3", "minecraft:redstone_torch"),
    (13, "base-trap-4", "minecraft:iron_pickaxe"),
    (14, "base-trap-5", "minecraft:icicle"),
];
const BACK_SLOT: usize = 31;

fn upgrade_name(id: &str, level: u8) -> String {
    let short = id.trim_start_matches("upgrade-");
    let key = format!("upgrades-upgrade-name-{short}-tier-{level}");
    lang().text(&key, &[("color", "")])
}

fn trap_name(id: &str) -> String {
    let n = id.trim_start_matches("base-trap-");
    lang().text(&format!("upgrades-base-trap-name-{n}"), &[("color", "")])
}

fn menu_item(inst: &Instance, icon: &str, name: Component, lore: Vec<Component>) -> ItemStack {
    let Some(id) = inst.item_table().get(icon) else {
        return ItemStack::EMPTY;
    };
    let mut st = ItemStack::new(id, 1);
    st.set(Comp::CustomName(name.italic(false)));
    if !lore.is_empty() {
        st.set(Comp::Lore(lore.into_iter().map(|l| l.italic(false)).collect()));
    }
    st
}

fn price_line(cost: i32) -> Component {
    let diamond = crate::shop::currency_name(Currency::Diamond);
    crate::lang::legacy(&format!("&7가격: &b{cost} {diamond}"))
}

/// Whether the next one can be bought right away.
fn buy_line(affordable: bool) -> Component {
    if affordable {
        return lang().get("upgrades-lore-click-buy", &[("color", "&e")]);
    }
    let diamond = crate::shop::currency_name(Currency::Diamond);
    let args = [("color", "&c"), ("currency", diamond.as_str())];
    lang().get("upgrades-lore-insuff-money", &args)
}

fn lore_lines(key: &str, args: &[(&str, &str)]) -> Vec<Component> {
    let text = lang().text(key, args);
    text.lines().map(crate::lang::legacy).collect()
}

/// What an upgrade does and what each of its tiers costs; the owned tiers are green.
fn upgrade_lore(id: &str, level: u8, costs: &[i32]) -> Vec<Component> {
    let diamond = crate::shop::currency_name(Currency::Diamond);
    let mut args: Vec<(String, String)> = Vec::new();
    for (i, cost) in costs.iter().enumerate() {
        let tier = i + 1;
        let color = if tier <= level as usize { "&a" } else { "&7" };
        args.push((format!("tier_{tier}_color"), color.to_owned()));
        args.push((format!("tier_{tier}_cost"), cost.to_string()));
        args.push((format!("tier_{tier}_currency"), diamond.clone()));
    }
    let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let short = id.trim_start_matches("upgrade-");
    lore_lines(&format!("upgrades-upgrade-lore-{short}"), &args)
}

pub fn open_upgrades_menu(inst: &mut Instance, player: Uuid) {
    let Some(slots) = inst.resource::<BedWarsGame>().and_then(|g| {
        let t = &g.teams[*g.team_of.get(&player)?];
        let mut slots = vec![ItemStack::EMPTY; 45];
        let diamonds = inst
            .item_table()
            .get(Currency::Diamond.item_id())
            .map_or(0, |id| crate::shop::count_currency(inst, player, id));
        for (slot, id, icon) in UPGRADES {
            let (level, costs) = upgrade_state(g, t, id)?;
            let next = costs.get(level as usize);
            let code = match next {
                None => "&a",
                Some(&cost) if cost <= diamonds => "&e",
                Some(_) => "&c",
            };
            let shown = upgrade_name(id, (level + 1).min(costs.len() as u8));
            let name = crate::lang::legacy(&format!("{code}{shown}"));
            let mut lore = upgrade_lore(id, level, &costs);
            lore.push(match next {
                None => lang().get("upgrades-lore-unlocked", &[("color", code)]),
                Some(&cost) => buy_line(cost <= diamonds),
            });
            slots[slot] = menu_item(inst, icon, name, lore);
        }
        let mut lore: Vec<Component> = t
            .traps
            .iter()
            .enumerate()
            .map(|(i, id)| crate::lang::legacy(&format!("&7#{} &f{}", i + 1, trap_name(id))))
            .collect();
        if !lore.is_empty() {
            lore.push(Component::empty());
        }
        lore.extend(lore_lines("upgrades-category-item-lore-traps", &[]));
        slots[TRAPS_SLOT] = menu_item(
            inst,
            "minecraft:leather",
            lang().get("upgrades-category-item-name-traps", &[]),
            lore,
        );
        Some(slots)
    }) else {
        return;
    };
    let title = Component::text("팀 업그레이드");
    open_game_menu(inst, player, MenuKind::UpgradesMain, title, slots);
}

pub fn open_traps_menu(inst: &mut Instance, player: Uuid) {
    let Some(slots) = inst.resource::<BedWarsGame>().and_then(|g| {
        let t = &g.teams[*g.team_of.get(&player)?];
        let mut slots = vec![ItemStack::EMPTY; 36];
        for (slot, id, icon) in TRAPS {
            let name = crate::lang::legacy(&format!("&e{}", trap_name(id)));
            let mut lore = crate::lang::description(&format!("upgrades-base-trap-lore-{}", &id[10..]));
            if !lore.is_empty() {
                lore.push(Component::empty());
            }
            lore.push(price_line(trap_price(g, t)));
            slots[slot] = menu_item(inst, icon, name, lore);
        }
        slots[BACK_SLOT] = menu_item(inst, "minecraft:arrow", Component::text("뒤로"), Vec::new());
        Some(slots)
    }) else {
        return;
    };
    open_game_menu(inst, player, MenuKind::Traps, Component::text("함정 구매"), slots);
}

pub fn handle_upgrades_click(inst: &mut Instance, player: Uuid, slot: usize) {
    if slot == TRAPS_SLOT {
        open_traps_menu(inst, player);
    } else if let Some((_, id, _)) = UPGRADES.iter().find(|u| u.0 == slot)
        && buy_upgrade(inst, player, id)
    {
        open_upgrades_menu(inst, player);
    }
}

pub fn handle_traps_click(inst: &mut Instance, player: Uuid, slot: usize) {
    if slot == BACK_SLOT {
        open_upgrades_menu(inst, player);
    } else if let Some((_, id, _)) = TRAPS.iter().find(|t| t.0 == slot)
        && buy_trap(inst, player, id)
    {
        open_upgrades_menu(inst, player);
    }
}

/// The owned level and the diamonds each level costs.
fn upgrade_state(g: &BedWarsGame, t: &TeamState, id: &str) -> Option<(u8, Vec<i32>)> {
    let four = g.arena.group.is_four_team();
    Some(match id {
        "upgrade-swords" => (t.sharpness, vec![if four { 8 } else { 4 }]),
        "upgrade-armor" => (t.protection, vec![2, 4, 8, 16]),
        "upgrade-miner" => (t.haste, vec![2, 4]),
        "upgrade-forge" => {
            let costs = (1..=4).map(|level| forge_cost(g.arena.group, level));
            (t.forge, costs.collect())
        }
        "upgrade-heal-pool" => (u8::from(t.heal_pool), vec![if four { 3 } else { 1 }]),
        "upgrade-dragon" => (u8::from(t.dragon_buff), vec![5]),
        _ => return None,
    })
}

fn trap_price(g: &BedWarsGame, t: &TeamState) -> i32 {
    g.upgrades.trap_start_price + (t.traps.len() as i32) * g.upgrades.trap_increment_price
}

/// Tells the team who bought what.
fn announce_purchase(inst: &Instance, player: Uuid, team: usize, what: &str) {
    let Some((members, name)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let name = g.players.get(&player)?.name.clone();
        Some((g.teams[team].members.clone(), name))
    }) else {
        return;
    };
    for u in members {
        let args = [("player", name.as_str()), ("upgradeName", what)];
        tell(inst, u, "upgrades-new-purchase", &args);
    }
    sounds::play(inst, player, "shop-bought");
}

pub fn buy_upgrade(inst: &mut Instance, player: Uuid, id: &str) -> bool {
    let Some((ti, level, cost, members)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&player)?;
        let t = &g.teams[ti];
        let (level, costs) = upgrade_state(g, t, id)?;
        let cost = costs.get(level as usize).copied();
        Some((ti, level, cost, t.alive.iter().copied().collect::<Vec<_>>()))
    }) else {
        return false;
    };
    let Some(cost) = cost else {
        tell(inst, player, "shop-already-bought", &[]);
        sounds::play(inst, player, "shop-insufficient-money");
        return false;
    };
    let next_level = level + 1;
    let Some(diamond_id) = inst.item_table().get("minecraft:diamond") else {
        return false;
    };
    if !take_payment(inst, player, Currency::Diamond, diamond_id, cost) {
        return false;
    }

    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        let t = &mut g.teams[ti];
        match id {
            "upgrade-swords" => t.sharpness = next_level,
            "upgrade-armor" => t.protection = next_level,
            "upgrade-miner" => t.haste = next_level,
            "upgrade-forge" => t.forge = next_level,
            "upgrade-heal-pool" => t.heal_pool = true,
            "upgrade-dragon" => t.dragon_buff = true,
            _ => {}
        }
    }

    for &m in &members {
        match id {
            "upgrade-swords" => sync_team_enchants(inst, m, Some(next_level), None),
            "upgrade-armor" => sync_team_enchants(inst, m, None, Some(next_level)),
            "upgrade-miner" => {
                inst.add_effect(m, "minecraft:haste", (next_level as i32) - 1, i32::MAX);
            }
            _ => {}
        }
    }
    announce_purchase(inst, player, ti, &upgrade_name(id, next_level));
    true
}

pub fn buy_trap(inst: &mut Instance, player: Uuid, trap_id: &str) -> bool {
    let Some((ti, cost, full)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&player)?;
        let t = &g.teams[ti];
        let full = t.traps.len() >= g.upgrades.trap_queue_limit;
        Some((ti, trap_price(g, t), full))
    }) else {
        return false;
    };
    if full {
        tell(inst, player, "upgrades-trap-queue-full", &[]);
        sounds::play(inst, player, "shop-insufficient-money");
        return false;
    }
    let Some(diamond_id) = inst.item_table().get("minecraft:diamond") else {
        return false;
    };
    if !take_payment(inst, player, Currency::Diamond, diamond_id, cost) {
        return false;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.teams[ti].traps.push_back(trap_id.to_owned());
    }
    announce_purchase(inst, player, ti, &trap_name(trap_id));
    true
}

pub fn sync_team_enchants(inst: &mut Instance, player: Uuid, sharpness: Option<u8>, protection: Option<u8>) {
    let sword_slots: Vec<usize> = {
        let Some(inv) = inst.inventory(player) else {
            return;
        };
        let table = inst.item_table();
        inv.items
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty() && takes_sharpness(&table.info(s.item).name))
            .map(|(i, _)| i)
            .collect()
    };
    let Some(inv) = inst.inventory_mut(player) else {
        return;
    };
    if let Some(sh) = sharpness {
        for idx in sword_slots {
            set_enchant(&mut inv.items[idx], "minecraft:sharpness", sh as i32);
        }
    }
    if let Some(pr) = protection {
        for idx in 36..=39 {
            if !inv.items[idx].is_empty() {
                set_enchant(&mut inv.items[idx], "minecraft:protection", pr as i32);
            }
        }
    }
}

fn set_enchant(st: &mut ItemStack, key: &str, level: i32) {
    let mut list = match st.get(CompKind::Enchantments) {
        Some(Comp::Enchantments(v)) => v.clone(),
        _ => Vec::new(),
    };
    list.retain(|(k, _)| k != key);
    if level > 0 {
        list.push((key.to_owned(), level));
    }
    if list.is_empty() {
        st.remove(CompKind::Enchantments);
    } else {
        st.set(Comp::Enchantments(list));
    }
}

/// Runs once per second during Playing: applies Heal Pool regeneration & triggers enemy base traps.
pub fn tick_upgrades_second(inst: &mut Instance) {
    let positions: std::collections::HashMap<Uuid, [f64; 3]> = inst
        .players()
        .into_iter()
        .filter_map(|u| inst.position(u).map(|p| (u, p)))
        .collect();
    let Some((heal_targets, triggers)) = inst.resource::<BedWarsGame>().and_then(|g| {
        if g.state != BwMatchState::Playing {
            return None;
        }
        let r2 = g.arena.island_radius * g.arena.island_radius;
        let now = g.elapsed_secs;
        let mut heals = Vec::new();
        let mut trig = Vec::new();

        for (ti, t) in g.teams.iter().enumerate() {
            if t.eliminated {
                continue;
            }
            let bed = [
                t.def.bed.x as f64 + 0.5,
                t.def.bed.y as f64 + 0.5,
                t.def.bed.z as f64 + 0.5,
            ];
            if t.heal_pool {
                for &u in &t.alive {
                    if let Some(p) = positions.get(&u) {
                        let d2 = (p[0] - bed[0]).powi(2) + (p[1] - bed[1]).powi(2) + (p[2] - bed[2]).powi(2);
                        if d2 <= r2 {
                            heals.push(u);
                        }
                    }
                }
            }
            // Without a bed there is no base left to guard.
            if !t.traps.is_empty() && !t.bed_destroyed && t.last_trap_secs.is_none_or(|prev| now >= prev + 30)
            {
                for (oi, other) in g.teams.iter().enumerate() {
                    if oi == ti || other.eliminated {
                        continue;
                    }
                    for &enemy in &other.alive {
                        if g.players
                            .get(&enemy)
                            .is_some_and(|ps| now < ps.milk_until_secs || ps.respawn_timer_secs.is_some())
                            || inst.game_mode(enemy) == Some(3)
                        {
                            continue;
                        }
                        if let Some(p) = positions.get(&enemy) {
                            let d2 =
                                (p[0] - bed[0]).powi(2) + (p[1] - bed[1]).powi(2) + (p[2] - bed[2]).powi(2);
                            if d2 <= r2 {
                                trig.push((ti, enemy));
                                break;
                            }
                        }
                    }
                    if trig.last().is_some_and(|(x, _)| *x == ti) {
                        break;
                    }
                }
            }
        }
        Some((heals, trig))
    }) else {
        return;
    };
    // Renewing a running effect restarts its rhythm and would heal twice as fast.
    for u in heal_targets {
        if !inst.has_effect(u, "minecraft:regeneration") {
            inst.add_effect(u, "minecraft:regeneration", 0, 101);
        }
    }

    for (ti, enemy) in triggers {
        let Some((trap_id, defenders)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
            let now = g.elapsed_secs;
            let t = &mut g.teams[ti];
            let trap = t.traps.pop_front()?;
            t.last_trap_secs = Some(now);
            let bed = [t.def.bed.x, t.def.bed.y, t.def.bed.z].map(|v| f64::from(v) + 0.5);
            let r2 = g.arena.island_radius * g.arena.island_radius;
            let in_base = |u: &Uuid| {
                positions
                    .get(u)
                    .is_some_and(|p| (0..3).map(|a| (p[a] - bed[a]).powi(2)).sum::<f64>() <= r2)
            };
            let defs: Vec<(Uuid, bool)> = t.alive.iter().map(|&u| (u, in_base(&u))).collect();
            Some((trap, defs))
        }) else {
            continue;
        };
        match trap_id.as_str() {
            "base-trap-1" => {
                inst.add_effect(enemy, "minecraft:blindness", 1, 5 * 20);
                inst.add_effect(enemy, "minecraft:slowness", 1, 5 * 20);
            }
            "base-trap-2" => {
                for (d, _) in defenders.iter().filter(|(_, in_base)| *in_base) {
                    inst.add_effect(*d, "minecraft:speed", 1, 15 * 20);
                }
            }
            "base-trap-3" => {
                inst.remove_effect(enemy, "minecraft:invisibility");
                inst.set_hide_armor(enemy, false);
                inst.add_effect(enemy, "minecraft:glowing", 0, 10 * 20);
                if let Some(g) = inst.resource_mut::<BedWarsGame>()
                    && let Some(ps) = g.players.get_mut(&enemy)
                {
                    ps.invis_until_tick = 0;
                }
            }
            "base-trap-4" => {
                inst.add_effect(enemy, "minecraft:mining_fatigue", 1, 15 * 20);
            }
            "base-trap-5" => {
                inst.add_effect(enemy, "minecraft:freezing", 0, 12 * 20);
            }
            _ => {}
        }
        let name = trap_name(&trap_id);
        for (d, _) in defenders {
            let args = [("trap", name.as_str())];
            tell(inst, d, "upgrades-trap-default-msg", &args);
            crate::title(
                inst,
                d,
                ("upgrades-trap-default-title", &[]),
                ("upgrades-trap-default-subtitle", &args),
                (0, 40, 10),
            );
            sounds::play(inst, d, "trap-sound");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_upgrade_says_what_it_does_and_what_its_tiers_cost() {
        for (id, costs) in [
            ("upgrade-swords", vec![4]),
            ("upgrade-armor", vec![2, 4, 8, 16]),
            ("upgrade-miner", vec![2, 4]),
            ("upgrade-forge", vec![2, 4, 6, 8]),
            ("upgrade-heal-pool", vec![1]),
            ("upgrade-dragon", vec![5]),
        ] {
            let lore: Vec<String> = upgrade_lore(id, 0, &costs).iter().map(Component::plain).collect();
            let text = lore.join("\n");
            assert!(!text.contains(['{', '&']) && !lore[0].is_empty(), "{id}: {text}");
            for cost in costs {
                assert!(text.contains(&format!("{cost} 다이아몬드")), "{id}: {text}");
            }
        }
        assert_eq!(buy_line(false).plain(), "다이아몬드가 부족합니다");
        let gold = lang().get("shop-lore-status-cant-afford", &[("currency", "금")]);
        assert_eq!(gold.plain(), "금이 부족합니다!");
        let wool = lang().get("shop-new-purchase", &[("item", "양털")]);
        assert!(wool.plain().ends_with("양털을 구매했습니다"));
    }
}
