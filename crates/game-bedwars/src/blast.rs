//! BedWars blast-protection rays (glass + unbreakable map shield), fireball & TNT block
//! breaking (Decision 5), Sudden Death dragon placed-block breaking, and TNT/fireball physics.

use crate::state::{BedWarsGame, BwMatchState};
use mc_types::BlockPos;
use meteus_sim::hooks::{EntityBreakBlock, Explode, ExplosionCause};
use meteus_sim::instance::Instance;
use std::collections::HashSet;
use uuid::Uuid;

/// Exact port of `BlastProtectionUtil::isProtected`:
/// Traces 27 rays from `pov + {-0.73, 0, +0.73}^3` toward `block` at `step` increments;
/// a block is protected if fewer than 6 rays reach it without hitting glass or an
/// unbreakable (map) block.
pub fn is_protected(
    inst: &Instance,
    g: &BedWarsGame,
    pov: [f64; 3],
    target_pos: BlockPos,
    step: f64,
) -> bool {
    if g.is_region_protected(target_pos)
        || g.bed_owner(target_pos).is_some() && g.is_bed_block(inst, target_pos)
    {
        return true;
    }
    let ray_blocked_by_glass = g.config.ray_blocked_by_glass;
    let allow_map_break = g.arena.allow_map_break;
    let bt = inst.block_table();
    let pov_block = [pov[0].floor(), pov[1].floor(), pov[2].floor()];
    let target = [target_pos.x as f64, target_pos.y as f64, target_pos.z as f64];

    let altered_step = 0.73f64;
    let mut protected_times = 0usize;
    let mut total_rays = 0usize;

    for xi in [-1.0, 0.0, 1.0] {
        for yi in [-1.0, 0.0, 1.0] {
            for zi in [-1.0, 0.0, 1.0] {
                total_rays += 1;
                let origin = [
                    pov_block[0] + xi * altered_step,
                    pov_block[1] + yi * altered_step,
                    pov_block[2] + zi * altered_step,
                ];
                let dir = [
                    target[0] - origin[0],
                    target[1] - origin[1],
                    target[2] - origin[2],
                ];
                let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                if len <= 1.0e-6 {
                    continue;
                }
                let max_steps = (len / step).ceil() as usize;
                let unit = [dir[0] / len * step, dir[1] / len * step, dir[2] / len * step];
                let mut cur = origin;
                for _ in 0..max_steps {
                    cur[0] += unit[0];
                    cur[1] += unit[1];
                    cur[2] += unit[2];
                    let bp = BlockPos::new(
                        cur[0].floor() as i32,
                        cur[1].floor() as i32,
                        cur[2].floor() as i32,
                    );
                    let st = inst.block(bp);
                    let info = bt.info(st);
                    if info.is_air {
                        continue;
                    }
                    let name = &bt.block_of(st).name;
                    if ray_blocked_by_glass && is_glass(name) {
                        protected_times += 1;
                        break;
                    }
                    if !g.placed_blocks.contains(&bp) && !allow_map_break {
                        protected_times += 1;
                        break;
                    }
                }
            }
        }
    }

    total_rays.saturating_sub(protected_times) < 6
}

pub fn is_glass(name: &str) -> bool {
    name == "minecraft:glass" || name == "minecraft:tinted_glass" || name.ends_with("_stained_glass")
}

type BlastCtx = (
    HashSet<BlockPos>,
    crate::content::BedWarsConfig,
    Option<usize>,
    Vec<(Uuid, [f64; 3], Option<usize>, bool)>,
);

/// Filters `Explode` blocks + applies BedWars TNT Jump and Fireball knockback/damage (Decision 5).
pub fn on_explode(inst: &mut Instance, ev: &mut Explode) {
    let is_mob = ev.cause == ExplosionCause::Mob;
    let is_player_blast = matches!(
        ev.cause,
        ExplosionCause::Tnt | ExplosionCause::Fireball | ExplosionCause::Custom
    );

    let (allowed, cfg, owner_team, players_info): BlastCtx = {
        let Some(g) = inst.resource::<BedWarsGame>() else {
            return;
        };
        if g.state != BwMatchState::Playing {
            ev.cancelled = true;
            return;
        }
        if ev.cause == ExplosionCause::WindCharge {
            // Wind charges only push; their block list is what they would touch, not break.
            ev.blocks.clear();
            return;
        }
        let mut allowed = HashSet::new();
        for &bp in &ev.blocks {
            if !g.placed_blocks.contains(&bp) && !g.arena.allow_map_break {
                continue;
            }
            if g.is_bed_block(inst, bp) {
                continue;
            }
            if is_mob {
                allowed.insert(bp);
                continue;
            }
            if is_player_blast && !is_protected(inst, g, ev.center, bp, 0.25) {
                allowed.insert(bp);
            }
        }
        let owner_team = ev.owner.and_then(|u| g.team_of.get(&u).copied());
        let pinfo = inst
            .players()
            .into_iter()
            .filter_map(|u| {
                let pos = inst.position(u)?;
                let alive = crate::is_living_participant(inst, u);
                let tm = g.team_of.get(&u).copied();
                Some((u, pos, tm, alive))
            })
            .collect();
        (allowed, g.config.clone(), owner_team, pinfo)
    };

    ev.blocks.retain(|b| allowed.contains(b));

    if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        for b in &ev.blocks {
            g.placed_blocks.remove(b);
        }
    }

    match ev.cause {
        ExplosionCause::Fireball => {
            apply_fireball_blast(inst, ev.center, ev.owner, owner_team, &cfg, &players_info);
        }
        ExplosionCause::Tnt => {
            apply_tnt_jump(inst, ev.center, ev.owner, owner_team, &cfg, &players_info);
        }
        _ => {}
    }
}

/// Allows Sudden Death dragons (`EntityBreakBlock`) to break ONLY player-placed blocks (Decision 5).
pub fn on_entity_break_block(inst: &mut Instance, ev: &mut EntityBreakBlock) {
    let allow = {
        let Some(g) = inst.resource::<BedWarsGame>() else {
            return;
        };
        g.state == BwMatchState::Playing
            && (g.placed_blocks.contains(&ev.pos) || g.arena.allow_map_break)
            && !g.is_bed_block(inst, ev.pos)
    };
    if !allow {
        ev.cancelled = true;
    } else if let Some(g) = inst.resource_mut::<BedWarsGame>() {
        g.placed_blocks.remove(&ev.pos);
    }
}

fn apply_fireball_blast(
    inst: &mut Instance,
    center: [f64; 3],
    owner: Option<Uuid>,
    owner_team: Option<usize>,
    cfg: &crate::content::BedWarsConfig,
    players: &[(Uuid, [f64; 3], Option<usize>, bool)],
) {
    let r = cfg.fireball_explosion_size as f64;
    let kb_h = -cfg.fireball_kb_h;
    let kb_v = cfg.fireball_kb_v;
    let now = inst.ticks();
    for &(u, pos, tm, alive) in players {
        if !alive {
            continue;
        }
        let dx = center[0] - pos[0];
        let dy = center[1] - pos[1];
        let dz = center[2] - pos[2];
        if dx.abs() > r || dy.abs() > r || dz.abs() > r {
            continue;
        }
        let mag = (dx * dx + dy * dy + dz * dz).sqrt();
        if mag < 1.0e-6 {
            continue;
        }
        let nx = dx / mag;
        let mut ny = dy / mag;
        let nz = dz / mag;
        let vx = nx * kb_h;
        let vz = nz * kb_h;
        if ny < 0.0 {
            ny += 1.5;
        }
        let vy = if ny <= 0.5 { kb_v * 1.5 } else { ny * kb_v * 1.5 };
        inst.set_velocity(u, [vx, vy, vz]);

        let is_enemy = owner_team.is_none() || owner_team != tm;
        if is_enemy
            && owner != Some(u)
            && let (Some(own), Some(g)) = (owner, inst.resource_mut::<BedWarsGame>())
            && let Some(ps) = g.players.get_mut(&u)
        {
            ps.last_hit = Some((own, now));
        }

        let dmg = if owner == Some(u) {
            cfg.fireball_damage_self
        } else if owner_team.is_some() && owner_team == tm {
            cfg.fireball_damage_teammate
        } else {
            cfg.fireball_damage_enemy
        };
        if dmg > 0.0 {
            let src = if owner == Some(u) { None } else { owner };
            inst.damage_player(u, src, "minecraft:magic", dmg);
        }
    }
}

fn apply_tnt_jump(
    inst: &mut Instance,
    center: [f64; 3],
    owner: Option<Uuid>,
    owner_team: Option<usize>,
    cfg: &crate::content::BedWarsConfig,
    players: &[(Uuid, [f64; 3], Option<usize>, bool)],
) {
    let max_dist = 8.0;
    let now = inst.ticks();
    for &(u, pos, tm, alive) in players {
        if !alive {
            continue;
        }
        let dx = pos[0] - center[0];
        let dy = (pos[1] + cfg.tnt_barycenter_y) - center[1];
        let dz = pos[2] - center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist > max_dist || dist < 1.0e-6 {
            continue;
        }
        let exposure = (1.0 - dist / max_dist).max(0.0);
        let strength = (exposure / cfg.tnt_strength_reduction.max(1.0)) * 4.5;
        let vy = (dy / dist) * (exposure / cfg.tnt_y_reduction.max(1.0)) * 2.2;
        inst.set_velocity(u, [dx / dist * strength, vy.max(0.4), dz / dist * strength]);

        let is_enemy = owner_team.is_none() || owner_team != tm;
        if is_enemy
            && owner != Some(u)
            && let (Some(own), Some(g)) = (owner, inst.resource_mut::<BedWarsGame>())
            && let Some(ps) = g.players.get_mut(&u)
        {
            ps.last_hit = Some((own, now));
        }

        let dmg = if owner == Some(u) {
            cfg.tnt_damage_self
        } else if owner_team.is_some() && owner_team == tm {
            cfg.tnt_damage_teammate
        } else {
            cfg.tnt_damage_other
        };
        if dmg > 0.0 {
            let src = if owner == Some(u) { None } else { owner };
            inst.damage_player(u, src, "minecraft:magic", dmg);
        }
    }
}
