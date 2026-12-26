//! BedWars special items (Pop-Up Tower, Egg Bridge, Bed Bug, Dream Defender, Fireball)
//! and network addons (GenSplit, Sponge, AntiDrop, TeamSelector, Compass).

use crate::content::TeamColor;
use crate::state::{
    BedWarsGame, BwMatchState, EggBridgeTask, MenuKind, SpongeTask, TempMob, TowerFacing, TowerTask,
};
use mc_text::Component;
use mc_types::BlockPos;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use uuid::Uuid;

/// Exact 150-block Pop-Up Tower layout (`TowerNorth.java`).
/// `(dx, dy, dz, is_ladder)` relative to chest placed facing North (-Z).
const TOWER_NORTH_BLOCKS: [(i32, i32, i32, bool); 150] = [
    (-1, 0, -2, false),
    (-2, 0, -1, false),
    (-2, 0, 0, false),
    (-1, 0, 1, false),
    (0, 0, 1, false),
    (1, 0, 1, false),
    (2, 0, 0, false),
    (2, 0, -1, false),
    (1, 0, -2, false),
    (0, 0, 0, true),
    (-1, 1, -2, false),
    (-2, 1, -1, false),
    (-2, 1, 0, false),
    (-1, 1, 1, false),
    (0, 1, 1, false),
    (1, 1, 1, false),
    (2, 1, 0, false),
    (2, 1, -1, false),
    (1, 1, -2, false),
    (0, 1, 0, true),
    (-1, 2, -2, false),
    (-2, 2, -1, false),
    (-2, 2, 0, false),
    (-1, 2, 1, false),
    (0, 2, 1, false),
    (1, 2, 1, false),
    (2, 2, 0, false),
    (2, 2, -1, false),
    (1, 2, -2, false),
    (0, 2, 0, true),
    (0, 3, -2, false),
    (-1, 3, -2, false),
    (-2, 3, -1, false),
    (-2, 3, 0, false),
    (-1, 3, 1, false),
    (0, 3, 1, false),
    (1, 3, 1, false),
    (2, 3, 0, false),
    (2, 3, -1, false),
    (1, 3, -2, false),
    (0, 3, 0, true),
    (0, 4, -2, false),
    (-1, 4, -2, false),
    (-2, 4, -1, false),
    (-2, 4, 0, false),
    (-1, 4, 1, false),
    (0, 4, 1, false),
    (1, 4, 1, false),
    (2, 4, 0, false),
    (2, 4, -1, false),
    (1, 4, -2, false),
    (0, 4, 0, true),
    (-2, 5, 1, false),
    (-2, 5, 0, false),
    (-2, 5, -1, false),
    (-2, 5, -2, false),
    (-1, 5, 1, false),
    (-1, 5, 0, false),
    (-1, 5, -1, false),
    (-1, 5, -2, false),
    (0, 5, 1, false),
    (0, 5, -1, false),
    (0, 5, -2, false),
    (1, 5, 1, false),
    (0, 5, 0, true),
    (1, 5, 0, false),
    (1, 5, -1, false),
    (1, 5, -2, false),
    (2, 5, 1, false),
    (2, 5, 0, false),
    (2, 5, -1, false),
    (2, 5, -2, false),
    (-3, 5, -2, false),
    (-3, 6, -2, false),
    (-3, 7, -2, false),
    (-3, 6, -1, false),
    (-3, 6, 0, false),
    (-3, 5, 1, false),
    (-3, 6, 1, false),
    (-3, 7, 1, false),
    (-2, 5, 2, false),
    (-2, 6, 2, false),
    (-2, 7, 2, false),
    (-1, 6, 2, false),
    (0, 5, 2, false),
    (0, 6, 2, false),
    (0, 7, 2, false),
    (1, 6, 2, false),
    (2, 5, 2, false),
    (2, 6, 2, false),
    (2, 7, 2, false),
    (3, 5, -2, false),
    (3, 6, -2, false),
    (3, 7, -2, false),
    (3, 6, -1, false),
    (3, 6, 0, false),
    (3, 5, 1, false),
    (3, 6, 1, false),
    (3, 7, 1, false),
    (-2, 5, -3, false),
    (-2, 6, -3, false),
    (-2, 7, -3, false),
    (-1, 6, -3, false),
    (0, 5, -3, false),
    (0, 6, -3, false),
    (0, 7, -3, false),
    (1, 6, -3, false),
    (2, 5, -3, false),
    (2, 6, -3, false),
    (2, 7, -3, false),
    (-2, 6, -2, false),
    (2, 6, -2, false),
    (-2, 6, 1, false),
    (2, 6, 1, false),
    (-2, 7, 0, false),
    (-2, 7, -1, false),
    (2, 7, 0, false),
    (2, 7, -1, false),
    (-1, 7, -2, false),
    (0, 7, -2, false),
    (1, 7, -2, false),
    (-1, 7, 1, false),
    (0, 7, 1, false),
    (1, 7, 1, false),
    (-3, 7, -1, false),
    (-3, 7, 0, false),
    (3, 7, -1, false),
    (3, 7, 0, false),
    (-1, 7, -3, false),
    (0, 7, -3, false),
    (1, 7, -3, false),
    (-1, 7, 2, false),
    (0, 7, 2, false),
    (1, 7, 2, false),
    (-3, 5, 0, false),
    (-3, 5, -1, false),
    (3, 5, 0, false),
    (3, 5, -1, false),
    (-1, 5, -3, false),
    (0, 5, -3, false),
    (1, 5, -3, false),
    (-1, 5, 2, false),
    (0, 5, 2, false),
    (1, 5, 2, false),
    (-2, 5, -2, false),
    (-2, 5, 1, false),
    (2, 5, -2, false),
    (2, 5, 1, false),
    (0, 6, 0, false),
    (0, 7, 0, false),
];

pub fn start_popup_tower(inst: &mut Instance, player: Uuid, origin: BlockPos) {
    let yaw = inst.rotation(player).map(|(y, _)| y).unwrap_or(0.0);
    let mut rot = (yaw - 90.0) % 360.0;
    if rot < 0.0 {
        rot += 360.0;
    }
    let facing = if (45.0..135.0).contains(&rot) {
        TowerFacing::South
    } else if (225.0..315.0).contains(&rot) {
        TowerFacing::North
    } else if (135.0..225.0).contains(&rot) {
        TowerFacing::West
    } else {
        TowerFacing::East
    };
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        let color = g
            .team_of
            .get(&player)
            .and_then(|&ti| g.teams.get(ti))
            .map_or(TeamColor::Red, |t| t.def.color);
        g.towers.push(TowerTask {
            origin,
            facing,
            color,
            step: 0,
        });
    }
}

pub fn tick_towers(inst: &mut Instance) {
    let active = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| !g.towers.is_empty());
    if !active {
        return;
    }
    let Some(mut tasks) = inst
        .resource_mut::<BedWarsGame>()
        .map(|g| std::mem::take(&mut g.towers))
    else {
        return;
    };
    let mut kept = Vec::new();
    for mut t in tasks.drain(..) {
        let wool_state = inst.block_table().state(t.color.wool_block(), &[]);
        let ladder_dir = match t.facing {
            TowerFacing::North => "north",
            TowerFacing::South => "south",
            TowerFacing::East => "east",
            TowerFacing::West => "west",
        };
        let ladder_state = inst.block_table().state(
            "minecraft:ladder",
            &[("facing".to_owned(), ladder_dir.to_owned())],
        );

        for _ in 0..2 {
            if t.step >= TOWER_NORTH_BLOCKS.len() {
                break;
            }
            let (dx, dy, dz, is_ladder) = TOWER_NORTH_BLOCKS[t.step];
            t.step += 1;
            let (rx, rz) = match t.facing {
                TowerFacing::North => (dx, dz),
                TowerFacing::South => (-dx, -dz),
                TowerFacing::East => (-dz, dx),
                TowerFacing::West => (dz, -dx),
            };
            let pos = BlockPos::new(t.origin.x + rx, t.origin.y + dy, t.origin.z + rz);
            let allowed = inst
                .resource::<BedWarsGame>()
                .is_some_and(|g| pos.y < g.arena.max_build_y && !g.is_region_protected(pos));
            if !allowed || !inst.block_table().info(inst.block(pos)).is_air {
                continue;
            }
            let st = if is_ladder { ladder_state } else { wool_state };
            if let Some(st) = st {
                inst.place(pos, st);
                if let Some(g) = inst.resource_mut::<BedWarsGame>() {
                    g.placed_blocks.insert(pos);
                }
            }
        }
        if t.step < TOWER_NORTH_BLOCKS.len() {
            kept.push(t);
        }
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.towers = kept;
    }
}

pub fn start_egg_bridge(inst: &mut Instance, player: Uuid, projectile_id: i32) {
    let Some(origin) = inst.position(player) else {
        return;
    };
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && g.state == BwMatchState::Playing
    {
        let color = g
            .team_of
            .get(&player)
            .and_then(|&ti| g.teams.get(ti))
            .map_or(TeamColor::Red, |t| t.def.color);
        g.egg_bridges.push(EggBridgeTask {
            player,
            projectile_id,
            color,
            origin,
        });
    }
}

pub fn tick_egg_bridges(inst: &mut Instance) {
    let active = inst
        .resource::<BedWarsGame>()
        .is_some_and(|g| !g.egg_bridges.is_empty());
    if !active {
        return;
    }
    let Some(tasks) = inst
        .resource_mut::<BedWarsGame>()
        .map(|g| std::mem::take(&mut g.egg_bridges))
    else {
        return;
    };
    let mut kept = Vec::new();
    for task in tasks {
        if !inst.is_entity_alive(task.projectile_id) {
            continue;
        }
        let Some(egg_pos) = inst.entity_position(task.projectile_id) else {
            continue;
        };
        let Some(player_pos) = inst.position(task.player) else {
            continue;
        };
        let dx = player_pos[0] - egg_pos[0];
        let dy = player_pos[1] - egg_pos[1];
        let dz = player_pos[2] - egg_pos[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 > 729.0 || dy > 9.0 {
            continue;
        }
        if d2 > 16.0
            && let Some(wool) = inst.block_table().state(task.color.wool_block(), &[])
        {
            for off in [[0.0, -2.0, 0.0], [-1.0, -2.0, 0.0], [0.0, -2.0, -1.0]] {
                let bp = BlockPos::new(
                    (egg_pos[0] + off[0]).floor() as i32,
                    (egg_pos[1] + off[1]).floor() as i32,
                    (egg_pos[2] + off[2]).floor() as i32,
                );
                let ok = inst
                    .resource::<BedWarsGame>()
                    .is_some_and(|g| bp.y < g.arena.max_build_y && !g.is_region_protected(bp));
                if ok && inst.block_table().info(inst.block(bp)).is_air {
                    inst.place(bp, wool);
                    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
                        g.placed_blocks.insert(bp);
                    }
                }
            }
        }
        kept.push(task);
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.egg_bridges = kept;
    }
}

pub fn spawn_bed_bug(inst: &mut Instance, owner: Uuid, pos: [f64; 3]) {
    let Some((team_name, hp, despawn_secs)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&owner)?;
        Some((
            g.teams[ti].def.name.clone(),
            g.shop.silverfish_health,
            g.shop.silverfish_despawn_secs,
        ))
    }) else {
        return;
    };
    let id = inst.spawn_silverfish(pos, Some(owner), Some(&team_name));
    inst.set_mob_max_health(id, hp);
    let despawn_tick = inst.ticks() + despawn_secs * 20;
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.temp_mobs.push(TempMob { id, despawn_tick });
    }
}

pub fn spawn_dream_defender(inst: &mut Instance, owner: Uuid, pos: [f64; 3]) {
    let Some((team_name, hp, despawn_secs)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let ti = *g.team_of.get(&owner)?;
        Some((
            g.teams[ti].def.name.clone(),
            g.shop.iron_golem_health,
            g.shop.iron_golem_despawn_secs,
        ))
    }) else {
        return;
    };
    let id = inst.spawn_iron_golem(pos, Some(owner), Some(&team_name));
    inst.set_mob_max_health(id, hp);
    let despawn_tick = inst.ticks() + despawn_secs * 20;
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.temp_mobs.push(TempMob { id, despawn_tick });
    }
}

pub fn tick_temp_mobs(inst: &mut Instance) {
    let now = inst.ticks();
    let Some(mut expired) = inst.resource_mut::<BedWarsGame>().map(|g| {
        let mut exp = Vec::new();
        g.temp_mobs.retain(|m| {
            if now >= m.despawn_tick {
                exp.push(m.id);
                false
            } else {
                true
            }
        });
        exp
    }) else {
        return;
    };
    for id in expired.drain(..) {
        inst.remove_mob(id);
    }
}

/// GenSplit addon: shared iron/gold picked up within 2 blocks goes to teammates too.
pub fn handle_gen_split(inst: &mut Instance, collector: Uuid, stack: &ItemStack) {
    let item_name = inst.item_table().info(stack.item).name.as_str();
    if item_name != "minecraft:iron_ingot" && item_name != "minecraft:gold_ingot" {
        return;
    }
    let Some(cpos) = inst.position(collector) else {
        return;
    };
    let teammates: Vec<Uuid> = {
        let Some(g) = inst.resource::<BedWarsGame>() else {
            return;
        };
        if !g.config.enable_gen_split || g.state != BwMatchState::Playing {
            return;
        }
        let Some(&ti) = g.team_of.get(&collector) else {
            return;
        };
        if !g.teams[ti].alive.contains(&collector)
            || g.players
                .get(&collector)
                .is_some_and(|ps| ps.respawn_timer_secs.is_some())
            || inst.game_mode(collector) == Some(3)
        {
            return;
        }
        g.teams[ti]
            .alive
            .iter()
            .copied()
            .filter(|&u| {
                u != collector
                    && inst.game_mode(u) != Some(3)
                    && g.players.get(&u).is_none_or(|ps| ps.respawn_timer_secs.is_none())
            })
            .collect()
    };
    for mate in teammates {
        let Some(mpos) = inst.position(mate) else { continue };
        if (mpos[0] - cpos[0]).abs() <= 2.0
            && (mpos[1] - cpos[1]).abs() <= 2.0
            && (mpos[2] - cpos[2]).abs() <= 2.0
        {
            let overflow = inst.give(mate, ItemStack::new(stack.item, stack.count));
            if !overflow.is_empty() {
                inst.spawn_item(mpos, [0.0; 3], overflow, 20);
            }
        }
    }
}

/// Sponge addon: 4 puff stages every 8 ticks, then vanish with splash sound.
pub fn start_sponge(inst: &mut Instance, pos: BlockPos) {
    let now = inst.ticks();
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.sponges.retain(|s| s.pos != pos);
        g.sponges.push(SpongeTask {
            pos,
            radius: 1,
            next_tick: now,
        });
    }
}

pub fn tick_sponges(inst: &mut Instance) {
    let now = inst.ticks();
    let Some(tasks) = inst
        .resource_mut::<BedWarsGame>()
        .map(|g| std::mem::take(&mut g.sponges))
    else {
        return;
    };
    let mut kept = Vec::new();
    for mut s in tasks {
        if now < s.next_tick {
            kept.push(s);
            continue;
        }
        let st = inst.block(s.pos);
        if inst.block_table().block_of(st).name != "minecraft:sponge" {
            continue;
        }
        let world_pos = [s.pos.x as f64 + 0.5, s.pos.y as f64 + 0.5, s.pos.z as f64 + 0.5];
        if s.radius > 4 {
            inst.place(s.pos, mc_data::blocks::BlockState::AIR);
            if let Some(g) = inst.resource_mut::<BedWarsGame>() {
                g.placed_blocks.remove(&s.pos);
            }
            inst.play_sound(world_pos, "minecraft:entity.player.splash", 7, 1.0, 1.0);
        } else {
            let pitch = (16 + s.radius) as f32 / 10.0;
            inst.play_sound(world_pos, "minecraft:block.wooden_button.click_on", 7, 1.0, pitch);
            s.radius += 1;
            s.next_tick = now + 8;
            kept.push(s);
        }
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.sponges = kept;
    }
}

/// AntiDrop addon: disallow dropping items when all 5 sampled blocks below are air.
pub fn is_over_void_5_blocks(inst: &Instance, player: Uuid) -> bool {
    let Some(pos) = inst.position(player) else {
        return false;
    };
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let bt = inst.block_table();
    for down in [0.1, 1.0, 2.0, 3.0, 4.0] {
        let by = (pos[1] - down).floor() as i32;
        if !bt.info(inst.block(BlockPos::new(bx, by, bz))).is_air {
            return false;
        }
    }
    true
}

/// TeamSelector addon: balanced assignment (chosen team -> parties -> remaining).
pub fn assign_teams(inst: &mut Instance, g: &mut BedWarsGame, parties: &[Vec<Uuid>]) {
    let mut assigned = std::collections::HashSet::new();
    let max_in_team = g.arena.max_in_team;

    // 1. Honor explicit team selector choices within capacity.
    for &u in &g.join_order {
        if let Some(&ti) = g.team_choices.get(&u)
            && ti < g.teams.len()
            && g.teams[ti].members.len() < max_in_team
        {
            g.teams[ti].members.insert(u);
            g.teams[ti].alive.insert(u);
            g.team_of.insert(u, ti);
            assigned.insert(u);
        }
    }
    g.team_choices.clear();

    // 2. Keep party members together where a team has enough free slots.
    if max_in_team > 1 {
        for party in parties {
            let free: Vec<Uuid> = party
                .iter()
                .copied()
                .filter(|u| g.everyone.contains(u) && !assigned.contains(u))
                .collect();
            if free.len() < 2 {
                continue;
            }
            if let Some(ti) = g
                .teams
                .iter()
                .position(|t| max_in_team - t.members.len() >= free.len())
            {
                for u in free {
                    g.teams[ti].members.insert(u);
                    g.teams[ti].alive.insert(u);
                    g.team_of.insert(u, ti);
                    assigned.insert(u);
                }
            }
        }
    }

    // 3. Remaining players into least-populated team.
    for &u in &g.join_order {
        if assigned.contains(&u) {
            continue;
        }
        if let Some((ti, _)) = g
            .teams
            .iter()
            .enumerate()
            .filter(|(_, t)| t.members.len() < max_in_team)
            .min_by_key(|(_, t)| t.members.len())
        {
            g.teams[ti].members.insert(u);
            g.teams[ti].alive.insert(u);
            g.team_of.insert(u, ti);
            assigned.insert(u);
        }
    }

    for (u, ti) in &g.team_of {
        let tname = g.teams[*ti].def.name.clone();
        inst.set_team(*u, Some(tname));
    }
}

pub fn open_team_selector(inst: &mut Instance, player: Uuid) {
    let items = {
        let Some(g) = inst.resource::<BedWarsGame>() else {
            return;
        };
        let mut slots = vec![ItemStack::EMPTY; 27];
        for (idx, t) in g.teams.iter().enumerate() {
            let slot = 10 + idx;
            if slot < 27
                && let Some(id) = inst.item_table().get(t.def.color.wool_block())
            {
                let mut st = ItemStack::new(id, 1);
                st.set(Comp::ItemName(Component::text(format!(
                    "{} ({}/{})",
                    t.def.name,
                    g.team_choices.values().filter(|&&c| c == idx).count(),
                    g.arena.max_in_team
                ))));
                slots[slot] = st;
            }
        }
        slots
    };
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some(MenuKind::TeamSelector);
    }
    inst.open_custom_chest(player, 3, Component::text("팀 선택"), items);
}

pub fn open_compass_menu(inst: &mut Instance, player: Uuid) {
    let mut slots = vec![ItemStack::EMPTY; 27];
    if let Some(id) = inst.item_table().get("minecraft:paper") {
        let mut st = ItemStack::new(id, 1);
        st.set(Comp::ItemName(Component::text("팀 빠른 소통")));
        slots[11] = st;
    }
    if let Some(id) = inst.item_table().get("minecraft:compass") {
        let mut st = ItemStack::new(id, 1);
        st.set(Comp::ItemName(Component::text("적 추적기 (에메랄드 2개)")));
        slots[15] = st;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some(MenuKind::CompassMain);
    }
    inst.open_custom_chest(player, 3, Component::text("추적 및 소통"), slots);
}

pub fn buy_tracker(inst: &mut Instance, player: Uuid, target_team_idx: usize) -> bool {
    let emerald_id = match inst.item_table().get("minecraft:emerald") {
        Some(id) => id,
        None => return false,
    };
    let all_enemy_beds_gone = inst.resource::<BedWarsGame>().is_some_and(|g| {
        let own = g.team_of.get(&player).copied();
        g.teams
            .iter()
            .enumerate()
            .filter(|(i, t)| Some(*i) != own && !t.eliminated)
            .all(|(_, t)| t.bed_destroyed)
    });
    if !all_enemy_beds_gone {
        inst.send_message(
            player,
            &Component::text("모든 적의 침대가 파괴된 후 사용할 수 있습니다."),
        );
        return false;
    }
    if !crate::shop::take_currency(inst, player, emerald_id, 2) {
        inst.send_message(player, &Component::text("에메랄드가 부족합니다."));
        return false;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.tracker_team = Some(target_team_idx);
    }
    true
}

pub fn tick_compass_tracking(inst: &mut Instance) {
    let entries: Vec<(Uuid, Option<[f64; 3]>, String)> = {
        let Some(g) = inst.resource::<BedWarsGame>() else {
            return;
        };
        if g.state != BwMatchState::Playing {
            return;
        }
        g.players
            .iter()
            .filter_map(|(&u, ps)| {
                let ti = ps.tracker_team?;
                let target_team = g.teams.get(ti)?;
                let upos = inst.position(u)?;
                let mut nearest: Option<(f64, String, [f64; 3])> = None;
                for &enemy in &target_team.alive {
                    let Some(epos) = inst.position(enemy) else {
                        continue;
                    };
                    let d = ((epos[0] - upos[0]).powi(2)
                        + (epos[1] - upos[1]).powi(2)
                        + (epos[2] - upos[2]).powi(2))
                    .sqrt();
                    if nearest.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
                        let name = g.players.get(&enemy).map_or("적", |x| x.name.as_str()).to_owned();
                        nearest = Some((d, name, epos));
                    }
                }
                let (d, ename, _epos) = nearest?;
                Some((
                    u,
                    Some(upos),
                    format!("추적 중: {} ({}m)", ename, d.round() as i32),
                ))
            })
            .collect()
    };
    for (u, _, msg) in entries {
        if let Some(mut hud) = inst.hud(u) {
            hud.action_bar(&Component::text(msg));
        }
    }
}
