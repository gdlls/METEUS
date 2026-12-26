//! BedWars special items (Pop-Up Tower, Egg Bridge, Bed Bug, Dream Defender, Fireball)
//! and network addons (GenSplit, Sponge, AntiDrop, TeamSelector, Compass).

use crate::content::{Currency, TeamColor};
use crate::lang::{lang, messages};
use crate::npc::Body;
use crate::state::{
    BedWarsGame, BwMatchState, EggBridgeTask, MenuKind, SpongeTask, TempMob, ThrownTask, TowerFacing,
    TowerTask,
};
use crate::{is_living_participant, open_game_menu, sounds, tell};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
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

        let mut placed = false;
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
            let allowed = inst.resource::<BedWarsGame>().is_some_and(|g| g.may_build(pos));
            if !allowed || !inst.block_table().info(inst.block(pos)).is_air {
                continue;
            }
            let st = if is_ladder { ladder_state } else { wool_state };
            if let Some(st) = st {
                inst.place(pos, st);
                placed = true;
                if let Some(g) = inst.resource_mut::<BedWarsGame>() {
                    g.placed_blocks.insert(pos);
                }
            }
        }
        if placed {
            let at = [t.origin.x, t.origin.y, t.origin.z].map(|v| f64::from(v) + 0.5);
            sounds::play_at(inst, at, "pop-up-tower-build");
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
                let ok = inst.resource::<BedWarsGame>().is_some_and(|g| g.may_build(bp));
                if ok && inst.block_table().info(inst.block(bp)).is_air {
                    inst.place(bp, wool);
                    sounds::play(inst, task.player, "egg-bridge-block");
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

/// Follows a thrown snowball (bed bug) or ender pearl to where it lands.
pub fn track_thrown(inst: &mut Instance, player: Uuid, projectile_id: i32, bed_bug: bool) {
    let Some(pos) = inst.position(player) else {
        return;
    };
    if is_living_participant(inst, player)
        && let Some(g) = inst.resource_mut::<BedWarsGame>()
    {
        g.thrown.push(ThrownTask {
            player,
            projectile_id,
            pos,
            bed_bug,
        });
    }
}

pub fn tick_thrown(inst: &mut Instance) {
    let tasks = match inst.resource_mut::<BedWarsGame>() {
        Some(g) if !g.thrown.is_empty() => std::mem::take(&mut g.thrown),
        _ => return,
    };
    let (mut flying, mut landed) = (Vec::new(), Vec::new());
    for mut t in tasks {
        match inst.entity_position(t.projectile_id) {
            Some(pos) => {
                t.pos = pos;
                flying.push(t);
            }
            None => landed.push(t),
        }
    }
    let floor = inst.resource_mut::<BedWarsGame>().map_or(0.0, |g| {
        g.thrown = flying;
        g.arena.y_kill_height
    });
    // What fell into the void never landed.
    for t in landed.into_iter().filter(|t| t.pos[1] > floor) {
        if t.bed_bug {
            spawn_bed_bug(inst, t.player, t.pos);
        } else {
            sounds::play_everyone(inst, "ender-pearl-landed");
        }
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

    // 1. Honor explicit team selector choices within capacity, but never an all-in-one-team match.
    let one_sided = {
        let mut chosen = g.join_order.iter().map(|u| g.team_choices.get(u));
        let first = chosen.next().flatten();
        g.join_order.len() > 1 && first.is_some() && chosen.all(|c| c == first)
    };
    for &u in g.join_order.iter().filter(|_| !one_sided) {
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
            // A party that would leave nobody to play against is spread like everyone else.
            if free.len() < 2 || free.len() == g.everyone.len() {
                continue;
            }
            // A party larger than a team fills whole teams.
            for free in free.chunks(max_in_team) {
                let Some((ti, _)) = g
                    .teams
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| max_in_team - t.members.len() >= free.len())
                    .min_by_key(|(_, t)| t.members.len())
                else {
                    continue;
                };
                for &u in free {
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

/// The team selector item (`MeteusTeamSelector.giveItem`): wool of the chosen team.
pub fn give_team_selector(inst: &mut Instance, player: Uuid) {
    let Some(color) = inst
        .resource::<BedWarsGame>()
        .filter(|g| g.arena.max_in_team >= 2)
        .map(|g| g.team_choices.get(&player).map(|&t| g.teams[t].def.color))
    else {
        return;
    };
    let wool = color.map_or("minecraft:white_wool", TeamColor::wool_block);
    let (name, lore) = match messages(inst) {
        Some(m) => (
            m.get_in("bedwars", "team.item", &[]),
            vec![m.get_in("bedwars", "team.item.lore", &[])],
        ),
        None => (Component::text("팀 선택"), Vec::new()),
    };
    if let Some(id) = inst.item_table().get(wool)
        && let Some(inv) = inst.inventory_mut(player)
    {
        let mut st = ItemStack::new(id, 1);
        st.set(Comp::ItemName(name));
        st.set(Comp::Lore(lore));
        inv.items[4] = st;
    }
}

const FIRST_TEAM_SLOT: usize = 10;

pub fn open_team_selector(inst: &mut Instance, player: Uuid) {
    let (Some(g), Some(m)) = (inst.resource::<BedWarsGame>(), messages(inst)) else {
        return;
    };
    let mut slots = vec![ItemStack::EMPTY; 27];
    for (idx, t) in g.teams.iter().enumerate() {
        let mine = g.team_choices.get(&player) == Some(&idx);
        let count = g.team_choices.values().filter(|&&c| c == idx).count();
        let name = m.get_in(
            "bedwars",
            if mine { "team.entry.mine" } else { "team.entry" },
            &[
                ("team", Placeholder::Component(t.def.color.name())),
                ("count", Placeholder::text(count)),
                ("max", Placeholder::text(g.arena.max_in_team)),
            ],
        );
        slots[FIRST_TEAM_SLOT + idx] = icon(inst, t.def.color.wool_block(), name);
    }
    let title = m.get_in("bedwars", "team.title", &[]);
    open_game_menu(inst, player, MenuKind::TeamSelector, title, slots);
}

/// `MeteusTeamSelector.choose`: teams fill evenly, so nobody can pile everyone into one.
pub fn choose_team(inst: &mut Instance, player: Uuid, slot: usize) {
    let Some(m) = messages(inst) else { return };
    let Some((key, color)) = inst.resource_mut::<BedWarsGame>().and_then(|g| {
        let ti = slot.checked_sub(FIRST_TEAM_SLOT).filter(|&t| t < g.teams.len())?;
        let waiting = matches!(g.state, BwMatchState::Waiting | BwMatchState::Starting);
        if !waiting || !g.everyone.contains(&player) {
            return None;
        }
        let count = |t: usize| {
            let others = g.team_choices.iter().filter(|(u, _)| **u != player);
            others.filter(|(_, c)| **c == t).count()
        };
        let least = (0..g.teams.len()).map(count).min().unwrap_or(0);
        let key = if count(ti) >= g.arena.max_in_team {
            "team.full"
        } else if count(ti) > least {
            "team.unbalanced"
        } else {
            g.team_choices.insert(player, ti);
            "team.chosen"
        };
        Some((key, g.teams[ti].def.color))
    }) else {
        return;
    };
    let team = ("team", Placeholder::Component(color.name()));
    inst.send_message(player, &m.get_in("bedwars", key, &[team]));
    if key == "team.chosen" {
        give_team_selector(inst, player);
        open_team_selector(inst, player);
    }
}

fn icon(inst: &Instance, item: &str, name: Component) -> ItemStack {
    let Some(id) = inst.item_table().get(item) else {
        return ItemStack::EMPTY;
    };
    let mut st = ItemStack::new(id, 1);
    st.set(Comp::ItemName(name));
    st
}

/// Shop and upgrade keepers of every team (`disable-npcs-for-empty-teams: false`).
pub fn spawn_keepers(g: &mut BedWarsGame) {
    let kind = if g.arena.max_in_team > 1 { "team" } else { "solo" };
    for t in &g.teams {
        for (at, what, menu) in [
            (t.def.shop, "shop", MenuKind::ShopMain),
            (t.def.upgrade, "upgrades", MenuKind::UpgradesMain),
        ] {
            let id = g.npcs.add_npc(
                &format!("{}:{what}", t.def.name),
                at.pos(),
                at.yaw,
                Body::Villager,
            );
            g.npc_menus.insert(id, menu);
            let lines = lang().text(&format!("npc-{kind}-{what}"), &[]);
            for (i, line) in lines.split(',').rev().enumerate() {
                let pos = [at.x, at.y + 2.05 + 0.3 * i as f64, at.z];
                g.npcs.add_text(pos, crate::lang::legacy(line));
            }
        }
    }
}

const COMPASS: &str = "addons.compass";
const RESOURCES: [Currency; 4] = [
    Currency::Iron,
    Currency::Gold,
    Currency::Diamond,
    Currency::Emerald,
];

fn resource_name(c: Currency) -> String {
    let id = c
        .item_id()
        .trim_start_matches("minecraft:")
        .trim_end_matches("_ingot");
    lang().text(
        &format!("{COMPASS}.communication-menus.resources.{id}.resource-name"),
        &[],
    )
}

pub fn open_compass_menu(inst: &mut Instance, player: Uuid) {
    let mut slots = vec![ItemStack::EMPTY; 27];
    let main = |key: &str| lang().get(&format!("{COMPASS}.menus.main-menu.{key}"), &[]);
    slots[11] = icon(inst, "minecraft:paper", main("communications.display-name"));
    slots[15] = icon(inst, "minecraft:compass", main("tracker.display-name"));
    open_game_menu(inst, player, MenuKind::CompassMain, main("title"), slots);
}

/// Enemy teams that still have players here, for the tracker and quick messages.
fn enemy_teams(inst: &Instance, player: Uuid) -> Vec<usize> {
    inst.resource::<BedWarsGame>().map_or_else(Vec::new, |g| {
        let own = g.team_of.get(&player).copied();
        (0..g.teams.len())
            .filter(|&i| Some(i) != own && !g.teams[i].alive.is_empty())
            .collect()
    })
}

fn team_icons(inst: &Instance, player: Uuid) -> Vec<ItemStack> {
    let mut slots = vec![ItemStack::EMPTY; 27];
    if let Some(g) = inst.resource::<BedWarsGame>() {
        for (i, ti) in enemy_teams(inst, player).into_iter().enumerate() {
            let color = g.teams[ti].def.color;
            slots[FIRST_TEAM_SLOT + i] = icon(inst, color.wool_block(), color.name());
        }
    }
    slots
}

pub fn handle_compass_click(inst: &mut Instance, player: Uuid, menu: MenuKind, slot: usize) {
    let picked = slot.checked_sub(FIRST_TEAM_SLOT);
    match menu {
        MenuKind::CompassMain if slot == 11 => {
            let mut slots = vec![ItemStack::EMPTY; 27];
            for n in 1..=12usize {
                let key = format!("{COMPASS}.menus.communications.items.{n}.display-name");
                slots[quick_message_slot(n)] = icon(inst, "minecraft:paper", lang().get(&key, &[]));
            }
            let title = lang().get(&format!("{COMPASS}.menus.communications.title"), &[]);
            open_game_menu(inst, player, MenuKind::CompassComms, title, slots);
        }
        MenuKind::CompassMain if slot == 15 => {
            let slots = team_icons(inst, player);
            let title = lang().get(&format!("{COMPASS}.menus.tracker-menu.title"), &[]);
            open_game_menu(inst, player, MenuKind::CompassTracker, title, slots);
        }
        MenuKind::CompassTracker => {
            if let Some(&ti) = picked
                .and_then(|i| enemy_teams(inst, player).get(i).copied())
                .as_ref()
                && buy_tracker(inst, player, ti)
            {
                inst.close_inventory(player);
            }
        }
        MenuKind::CompassComms => {
            let Some(n) = (1..=12).find(|&n| quick_message_slot(n) == slot) else {
                return;
            };
            let slots = match n {
                4 | 10 => team_icons(inst, player),
                5 | 6 | 11 => {
                    let mut slots = vec![ItemStack::EMPTY; 27];
                    for (i, c) in RESOURCES.into_iter().enumerate() {
                        let name = crate::lang::legacy(&resource_name(c));
                        slots[FIRST_TEAM_SLOT + i] = icon(inst, c.item_id(), name);
                    }
                    slots
                }
                _ => return send_quick_message(inst, player, n, ""),
            };
            let title = lang().get(&format!("{COMPASS}.communication-menus.teams.title"), &[]);
            open_game_menu(inst, player, MenuKind::CompassPick(n), title, slots);
        }
        MenuKind::CompassPick(n) => {
            let arg = picked.and_then(|i| match n {
                4 | 10 => {
                    let ti = enemy_teams(inst, player).get(i).copied()?;
                    let color = inst.resource::<BedWarsGame>()?.teams[ti].def.color;
                    Some(format!("{}{}&a", color.code(), color.korean()))
                }
                _ => RESOURCES.get(i).map(|&c| format!("{}&a", resource_name(c))),
            });
            if let Some(arg) = arg {
                send_quick_message(inst, player, n, &arg);
            }
        }
        _ => {}
    }
}

/// Twelve messages in two rows of six.
fn quick_message_slot(n: usize) -> usize {
    let i = n - 1;
    (i / 6) * 9 + 1 + i % 6
}

fn send_quick_message(inst: &mut Instance, player: Uuid, n: usize, arg: &str) {
    inst.close_inventory(player);
    let args = [("team", arg), ("resource", arg)];
    let text = lang().text(
        &format!("{COMPASS}.menus.communications.items.{n}.message"),
        &args,
    );
    let Some((members, name)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let team = &g.teams[*g.team_of.get(&player)?];
        Some((team.members.clone(), g.players.get(&player)?.name.clone()))
    }) else {
        return;
    };
    let line = [("player", name.as_str()), ("message", text.as_str())];
    for u in members {
        tell(inst, u, &format!("{COMPASS}.team-message-format"), &line);
        inst.sound_to(u, "minecraft:entity.arrow.hit_player", 1.0, 1.0);
    }
}

pub fn buy_tracker(inst: &mut Instance, player: Uuid, target_team_idx: usize) -> bool {
    let emerald_id = match inst.item_table().get("minecraft:emerald") {
        Some(id) => id,
        None => return false,
    };
    let tracking = inst
        .resource::<BedWarsGame>()
        .and_then(|g| g.players.get(&player)?.tracker_team);
    if tracking == Some(target_team_idx) {
        tell(inst, player, "addons.compass.messages.already-tracking", &[]);
        return false;
    }
    let all_enemy_beds_gone = inst.resource::<BedWarsGame>().is_some_and(|g| {
        let own = g.team_of.get(&player).copied();
        g.teams
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != own)
            .all(|(_, t)| t.bed_destroyed)
    });
    if !all_enemy_beds_gone {
        tell(
            inst,
            player,
            "addons.compass.messages.not-all-beds-destroyed",
            &[],
        );
        return false;
    }
    if !crate::shop::take_currency(inst, player, emerald_id, 2) {
        tell(inst, player, "addons.compass.messages.not-enough-resource", &[]);
        return false;
    }
    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.tracker_team = Some(target_team_idx);
    }
    tell(inst, player, "addons.compass.messages.purchase-message", &[]);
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
