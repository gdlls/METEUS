//! BedWars Team Upgrades menu, Forge/Sharpness/Protection/Haste/HealPool/DragonBuff,
//! Base Traps (queue limit 3, escalating cost 1/2/3 diamonds, 30s trigger cooldown).

use crate::generators::forge_cost;
use crate::shop::take_currency;
use crate::state::{BedWarsGame, BwMatchState, MenuKind};
use mc_text::Component;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use uuid::Uuid;

pub fn open_upgrades_menu(inst: &mut Instance, player: Uuid) {
    let mut slots = vec![ItemStack::EMPTY; 45];
    let add = |slots: &mut [ItemStack], inst: &Instance, slot: usize, mat: &str, name: &str| {
        if let Some(id) = inst.item_table().get(mat) {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::ItemName(Component::text(name)));
            slots[slot] = st;
        }
    };
    add(&mut slots, inst, 10, "minecraft:iron_sword", "날카로움 I");
    add(&mut slots, inst, 11, "minecraft:iron_chestplate", "강화된 갑옷");
    add(&mut slots, inst, 12, "minecraft:golden_pickaxe", "미치광이 광부");
    add(&mut slots, inst, 13, "minecraft:furnace", "제련소 강화");
    add(&mut slots, inst, 14, "minecraft:beacon", "치유의 웅덩이");
    add(&mut slots, inst, 15, "minecraft:dragon_egg", "드래곤 버프");
    add(&mut slots, inst, 16, "minecraft:leather", "함정 구매");
    if inst
        .open_display_menu(player, 5, Component::text("팀 업그레이드"), slots)
        .is_some()
        && let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some(MenuKind::UpgradesMain);
    }
}

pub fn open_traps_menu(inst: &mut Instance, player: Uuid) {
    let mut slots = vec![ItemStack::EMPTY; 36];
    let add = |slots: &mut [ItemStack], inst: &Instance, slot: usize, mat: &str, name: &str| {
        if let Some(id) = inst.item_table().get(mat) {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::ItemName(Component::text(name)));
            slots[slot] = st;
        }
    };
    add(
        &mut slots,
        inst,
        10,
        "minecraft:tripwire_hook",
        "함정이다! (실명/구속)",
    );
    add(&mut slots, inst, 11, "minecraft:feather", "역습 함정 (신속)");
    add(
        &mut slots,
        inst,
        12,
        "minecraft:redstone_torch",
        "경보 함정 (투명 해제/발광)",
    );
    add(&mut slots, inst, 13, "minecraft:iron_pickaxe", "채굴 피로 함정");
    add(&mut slots, inst, 31, "minecraft:arrow", "뒤로");
    if inst
        .open_display_menu(player, 4, Component::text("함정 대기열"), slots)
        .is_some()
        && let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some(MenuKind::Traps);
    }
}

pub fn handle_upgrades_click(inst: &mut Instance, player: Uuid, slot: usize) {
    match slot {
        10 => buy_upgrade(inst, player, "upgrade-swords"),
        11 => buy_upgrade(inst, player, "upgrade-armor"),
        12 => buy_upgrade(inst, player, "upgrade-miner"),
        13 => buy_upgrade(inst, player, "upgrade-forge"),
        14 => buy_upgrade(inst, player, "upgrade-heal-pool"),
        15 => buy_upgrade(inst, player, "upgrade-dragon"),
        16 => {
            open_traps_menu(inst, player);
            return;
        }
        _ => return,
    };
    open_upgrades_menu(inst, player);
}

pub fn handle_traps_click(inst: &mut Instance, player: Uuid, slot: usize) {
    match slot {
        10 => {
            buy_trap(inst, player, "base-trap-1");
            open_upgrades_menu(inst, player);
        }
        11 => {
            buy_trap(inst, player, "base-trap-2");
            open_upgrades_menu(inst, player);
        }
        12 => {
            buy_trap(inst, player, "base-trap-3");
            open_upgrades_menu(inst, player);
        }
        13 => {
            buy_trap(inst, player, "base-trap-4");
            open_upgrades_menu(inst, player);
        }
        31 => open_upgrades_menu(inst, player),
        _ => {}
    }
}

pub fn buy_upgrade(inst: &mut Instance, player: Uuid, id: &str) -> bool {
    let Some((ti, cost, group_four, next_level, members)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&player)?;
        let t = &g.teams[ti];
        let is_four = g.arena.group.is_four_team();
        let (cur, max, default_cost) = match id {
            "upgrade-swords" => (t.sharpness, 1, if is_four { 8 } else { 4 }),
            "upgrade-armor" => {
                let costs = [2, 4, 8, 16];
                (t.protection, 4, *costs.get(t.protection as usize).unwrap_or(&16))
            }
            "upgrade-miner" => {
                let costs = [2, 4];
                (t.haste, 2, *costs.get(t.haste as usize).unwrap_or(&4))
            }
            "upgrade-forge" => {
                let next = t.forge + 1;
                (t.forge, 4, forge_cost(g.arena.group, next))
            }
            "upgrade-heal-pool" => (u8::from(t.heal_pool), 1, if is_four { 3 } else { 1 }),
            "upgrade-dragon" => (u8::from(t.dragon_buff), 1, 5),
            _ => return None,
        };
        if cur >= max {
            return None;
        }
        Some((
            ti,
            default_cost,
            is_four,
            cur + 1,
            t.alive.iter().copied().collect::<Vec<_>>(),
        ))
    }) else {
        return false;
    };
    let _ = group_four;
    let Some(diamond_id) = inst.item_table().get("minecraft:diamond") else {
        return false;
    };
    if !take_currency(inst, player, diamond_id, cost) {
        inst.send_message(player, &Component::text("다이아몬드가 부족합니다!"));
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
    true
}

pub fn buy_trap(inst: &mut Instance, player: Uuid, trap_id: &str) -> bool {
    let Some((ti, cost)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&player)?;
        let t = &g.teams[ti];
        if t.traps.len() >= g.upgrades.trap_queue_limit {
            return None;
        }
        let price = g.upgrades.trap_start_price + (t.traps.len() as i32) * g.upgrades.trap_increment_price;
        Some((ti, price))
    }) else {
        return false;
    };
    let Some(diamond_id) = inst.item_table().get("minecraft:diamond") else {
        return false;
    };
    if !take_currency(inst, player, diamond_id, cost) {
        inst.send_message(player, &Component::text("다이아몬드가 부족합니다!"));
        return false;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.teams[ti].traps.push_back(trap_id.to_owned());
    }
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
            .filter(|(_, s)| !s.is_empty() && table.info(s.item).name.ends_with("_sword"))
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
            if !t.traps.is_empty() && t.last_trap_secs.is_none_or(|prev| now >= prev + 30) {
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
    for u in heal_targets {
        inst.add_effect(u, "minecraft:regeneration", 0, 60);
    }

    for (ti, enemy) in triggers {
        let Some((trap_id, defenders)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
            let now = g.elapsed_secs;
            let t = &mut g.teams[ti];
            let trap = t.traps.pop_front()?;
            t.last_trap_secs = Some(now);
            let defs: Vec<Uuid> = t.alive.iter().copied().collect();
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
                for d in &defenders {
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
            _ => {}
        }
        for d in defenders {
            inst.send_message(
                d,
                &Component::text(format!("기지 함정({trap_id})이 발동되었습니다!")),
            );
        }
    }
}
