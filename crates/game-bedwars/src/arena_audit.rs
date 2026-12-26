//! Every arena file checked against its real map: a wrong coordinate shows in play only as a
//! generator that drops into the void or a waiting room that hangs over the match.

use crate::content::{ArenaDef, LocationDef};
use crate::match_tests::real_arena;
use crate::tests::test_hub;
use crate::*;

fn solid(inst: &Instance, p: BlockPos) -> bool {
    inst.block_table().info(inst.block(p)).blocks_motion
}

fn name(inst: &Instance, p: BlockPos) -> &str {
    &inst.block_table().block_of(inst.block(p)).name
}

fn at(l: &LocationDef, up: i32) -> BlockPos {
    let b = l.block_pos();
    BlockPos::new(b.x, b.y + up, b.z)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

fn bed_center(t: &content::TeamDef) -> [f64; 3] {
    [t.bed.x, t.bed.y, t.bed.z].map(|v| f64::from(v) + 0.5)
}

/// Free space for a body and a floor right below. A half slab holds what stands at `y.5`.
fn standing(inst: &Instance, what: &str, l: &LocationDef, out: &mut Vec<String>) {
    let on_slab = l.y.fract() >= 0.4 && name(inst, at(l, 0)).ends_with("_slab");
    if (solid(inst, at(l, 0)) && !on_slab) || solid(inst, at(l, 1)) {
        out.push(format!("{what} is inside {}", name(inst, at(l, 0))));
    } else if !on_slab && !solid(inst, at(l, -1)) {
        out.push(format!("{what} has no floor"));
    }
}

/// Everything that hangs together with the floor of the waiting room, gaps of one included.
fn waiting_room(inst: &Instance, a: &ArenaDef) -> HashSet<BlockPos> {
    let mut todo = vec![at(&a.waiting, -1)];
    let mut seen: HashSet<_> = todo.iter().copied().collect();
    while let Some(p) = todo.pop() {
        for (x, y, z) in (-2..=2).flat_map(|x| (-2..=2).flat_map(move |y| (-2..=2).map(move |z| (x, y, z)))) {
            let q = BlockPos::new(p.x + x, p.y + y, p.z + z);
            if !inst.block_table().info(inst.block(q)).is_air && seen.insert(q) {
                todo.push(q);
            }
        }
        assert!(seen.len() < 20_000, "{}: the waiting room touches the map", a.id);
    }
    seen
}

fn problems(inst: &Instance, a: &ArenaDef) -> Vec<String> {
    let mut out = Vec::new();
    standing(inst, "the waiting point", &a.waiting, &mut out);
    for t in &a.teams {
        for (what, l) in [("spawn", &t.spawn), ("shop", &t.shop), ("upgrades", &t.upgrade)]
            .into_iter()
            .chain(
                t.iron
                    .iter()
                    .chain(&t.gold)
                    .chain(&t.emerald)
                    .map(|g| ("generator", g)),
            )
        {
            let what = format!("{} {what}", t.name);
            standing(inst, &what, l, &mut out);
            // Traps, the heal pool and chests work within this distance of the bed.
            if distance(l.pos(), bed_center(t)) > a.island_radius {
                out.push(format!("{what} is outside its island"));
            }
            for o in a.teams.iter().filter(|o| o.name != t.name) {
                if distance(l.pos(), bed_center(o)) <= a.island_radius {
                    out.push(format!("{what} is on the island of {}", o.name));
                }
            }
            let border = a.world_border / 2.0 - 10.0;
            if (l.x - a.waiting.x).abs() > border || (l.z - a.waiting.z).abs() > border {
                out.push(format!("{what} is at the border"));
            }
            if l.y + 10.0 > f64::from(a.max_build_y) || l.y - 20.0 < a.y_kill_height {
                out.push(format!("{what} is too close to the build limit or the void"));
            }
        }
        if t.iron.is_empty() || t.gold.is_empty() || t.emerald.is_empty() {
            out.push(format!("{} lacks a generator", t.name));
        }
        // The match places the one bed that is missing.
        if !name(inst, t.bed).ends_with("_bed") && !a.id.starts_with("christmas") {
            out.push(format!("{} bed is {}", t.name, name(inst, t.bed)));
        }
    }
    for (gens, block) in [(&a.diamond_gens, "diamond"), (&a.emerald_gens, "emerald")] {
        if gens.is_empty() {
            out.push(format!("no {block} generator"));
        }
        for g in gens {
            let marked = (-2..=0).any(|d| name(inst, at(g, d)) == format!("minecraft:{block}_block"));
            if !marked {
                out.push(format!(
                    "{block} generator at {:?} is not over its block",
                    g.pos()
                ));
            }
        }
    }
    match a.waiting_room {
        None => out.push("the waiting room is not configured and stays".into()),
        Some((p, q)) => {
            let inside = |b: &BlockPos| {
                (p.x.min(q.x)..=p.x.max(q.x)).contains(&b.x)
                    && (p.y.min(q.y)..=p.y.max(q.y)).contains(&b.y)
                    && (p.z.min(q.z)..=p.z.max(q.z)).contains(&b.z)
            };
            let left = waiting_room(inst, a).iter().filter(|b| !inside(b)).count();
            if left > 0 {
                out.push(format!("{left} blocks of the waiting room stay"));
            }
            for t in &a.teams {
                if inside(&t.bed) || inside(&t.spawn.block_pos()) {
                    out.push(format!("removing the waiting room takes {} away", t.name));
                }
            }
        }
    }
    if a.min_players < 2 || a.min_players > a.teams.len() * a.max_in_team {
        out.push(format!("{} players to start", a.min_players));
    }
    if a.display_name.starts_with(|c: char| c.is_ascii_lowercase()) {
        out.push(format!("the name {} is not capitalized", a.display_name));
    }
    out
}

#[test]
fn every_arena_fits_its_map() {
    let hub = test_hub();
    let mut bad = Vec::new();
    for def in &cached_content().unwrap().arenas {
        let inst = real_arena(&def.id, &hub);
        bad.extend(
            problems(&inst, def)
                .into_iter()
                .map(|p| format!("{}: {p}", def.id)),
        );
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
