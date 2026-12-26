//! WorldEdit region editing operations, procedural shapes, and raycast brushes.

use crate::pattern::{BlockMask, BlockPattern};
use crate::region::{Direction, EditDelta, MAX_EDIT_BLOCKS, checked_dims};
use mc_data::blocks::BlockState;
use mc_types::BlockPos;
use meteus_sim::instance::Instance;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum BrushKind {
    Sphere {
        pattern: BlockPattern,
        radius: i32,
    },
    Cylinder {
        pattern: BlockPattern,
        radius: i32,
        height: i32,
    },
    Smooth {
        radius: i32,
    },
}

#[derive(Clone, Debug)]
pub struct BrushTool {
    pub kind: BrushKind,
    pub mask: Option<BlockMask>,
}

fn check_shape_bounds(min: [i64; 3], max: [i64; 3]) -> Result<(), String> {
    let lo = i64::from(i32::MIN);
    let hi = i64::from(i32::MAX);
    if min.iter().chain(max.iter()).any(|&v| v < lo || v > hi) {
        return Err("shape bounds overflow".into());
    }
    Ok(())
}

fn check_bounds(bounds: (BlockPos, BlockPos)) -> Result<usize, String> {
    let (min, max) = bounds;
    let [w, h, l] = checked_dims(min, max).ok_or("volume overflow")?;
    let vol = w
        .checked_mul(h)
        .and_then(|v| v.checked_mul(l))
        .ok_or("volume overflow")?;
    if vol > MAX_EDIT_BLOCKS {
        return Err(format!("selection volume {vol} exceeds max {MAX_EDIT_BLOCKS}"));
    }
    Ok(vol)
}

pub fn set_region(
    inst: &mut Instance,
    bounds: (BlockPos, BlockPos),
    pattern: &BlockPattern,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_bounds(bounds)?;
    let (min, max) = bounds;
    let mut changes = Vec::new();
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let pos = BlockPos::new(x, y, z);
                let old = inst.block(pos);
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

pub fn replace_region(
    inst: &mut Instance,
    bounds: (BlockPos, BlockPos),
    mask: &BlockMask,
    pattern: &BlockPattern,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_bounds(bounds)?;
    let (min, max) = bounds;
    let mut changes = Vec::new();
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let pos = BlockPos::new(x, y, z);
                let old = inst.block(pos);
                if !mask.matches(old, inst.block_table()) {
                    continue;
                }
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

pub fn walls_region(
    inst: &mut Instance,
    bounds: (BlockPos, BlockPos),
    pattern: &BlockPattern,
    faces: bool,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_bounds(bounds)?;
    let (min, max) = bounds;
    let mut changes = Vec::new();
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let on_wall = x == min.x || x == max.x || z == min.z || z == max.z;
                let on_cap = faces && (y == min.y || y == max.y);
                if !on_wall && !on_cap {
                    continue;
                }
                let pos = BlockPos::new(x, y, z);
                let old = inst.block(pos);
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

pub fn move_region(
    inst: &mut Instance,
    bounds: (BlockPos, BlockPos),
    count: i32,
    dir: Direction,
    skip_air: bool,
) -> Result<EditDelta, String> {
    check_bounds(bounds)?;
    let (min, max) = bounds;
    let (dx, dy, dz) = dir.delta();
    let ox = dx.checked_mul(count).ok_or("move offset overflow")?;
    let oy = dy.checked_mul(count).ok_or("move offset overflow")?;
    let oz = dz.checked_mul(count).ok_or("move offset overflow")?;

    let mut captured = Vec::new();
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let pos = BlockPos::new(x, y, z);
                captured.push((pos, inst.block(pos)));
            }
        }
    }

    let mut final_states: HashMap<BlockPos, BlockState> = HashMap::new();
    for &(pos, _) in &captured {
        final_states.entry(pos).or_insert(BlockState::AIR);
    }
    for &(pos, st) in &captured {
        if skip_air && st == BlockState::AIR {
            continue;
        }
        let dst = BlockPos::new(
            pos.x.checked_add(ox).ok_or("move destination overflow")?,
            pos.y.checked_add(oy).ok_or("move destination overflow")?,
            pos.z.checked_add(oz).ok_or("move destination overflow")?,
        );
        final_states.insert(dst, st);
    }

    let mut changes = Vec::with_capacity(final_states.len());
    for (pos, next) in final_states {
        let old = inst.block(pos);
        if old != next && inst.place(pos, next) {
            changes.push((pos, old, next));
        }
    }
    Ok(EditDelta { changes })
}

pub fn stack_region(
    inst: &mut Instance,
    bounds: (BlockPos, BlockPos),
    count: i32,
    dir: Direction,
    skip_air: bool,
) -> Result<EditDelta, String> {
    if count <= 0 {
        return Err("stack count must be >= 1".into());
    }
    let vol = check_bounds(bounds)?;
    let total = vol.checked_mul(count as usize).ok_or("stacked volume overflow")?;
    if total > MAX_EDIT_BLOCKS {
        return Err(format!("stacked volume exceeds {MAX_EDIT_BLOCKS}"));
    }
    let (min, max) = bounds;
    let [sx, sy, sz] = checked_dims(min, max).ok_or("volume overflow")?;
    let (dx, dy, dz) = dir.delta();
    let step = (dx * sx as i32, dy * sy as i32, dz * sz as i32);

    let mut snapshot = Vec::with_capacity(vol);
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let pos = BlockPos::new(x, y, z);
                snapshot.push((pos, inst.block(pos)));
            }
        }
    }

    let mut changes = Vec::new();
    for k in 1..=count {
        let kx = step.0.checked_mul(k).ok_or("stack destination overflow")?;
        let ky = step.1.checked_mul(k).ok_or("stack destination overflow")?;
        let kz = step.2.checked_mul(k).ok_or("stack destination overflow")?;
        for &(pos, st) in &snapshot {
            if skip_air && st == BlockState::AIR {
                continue;
            }
            let dst = BlockPos::new(
                pos.x.checked_add(kx).ok_or("stack destination overflow")?,
                pos.y.checked_add(ky).ok_or("stack destination overflow")?,
                pos.z.checked_add(kz).ok_or("stack destination overflow")?,
            );
            let old = inst.block(dst);
            if old != st && inst.place(dst, st) {
                changes.push((dst, old, st));
            }
        }
    }
    Ok(EditDelta { changes })
}

pub fn count_region(
    inst: &Instance,
    bounds: (BlockPos, BlockPos),
    mask: &BlockMask,
) -> Result<usize, String> {
    check_bounds(bounds)?;
    let (min, max) = bounds;
    let mut n = 0usize;
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                if mask.matches(inst.block(BlockPos::new(x, y, z)), inst.block_table()) {
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

pub fn distr_region(
    inst: &Instance,
    bounds: (BlockPos, BlockPos),
) -> Result<Vec<(BlockState, usize, f64)>, String> {
    let total = check_bounds(bounds)?;
    let (min, max) = bounds;
    let mut counts: HashMap<BlockState, usize> = HashMap::new();
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let st = inst.block(BlockPos::new(x, y, z));
                *counts.entry(st).or_insert(0) += 1;
            }
        }
    }
    let mut out: Vec<(BlockState, usize, f64)> = counts
        .into_iter()
        .map(|(s, c)| (s, c, (c as f64 / total.max(1) as f64) * 100.0))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.0.cmp(&b.0.0)));
    Ok(out)
}

pub fn check_sphere_limit(radius: i32, hollow: bool) -> Result<usize, String> {
    if radius < 0 {
        return Err("radius must be >= 0".into());
    }
    if radius > 64 {
        return Err("sphere radius exceeds max 64".into());
    }
    let r = radius;
    let r_outer = (r as f64 + 0.5) * (r as f64 + 0.5);
    let r_inner = ((r - 1).max(0) as f64 + 0.5) * ((r - 1).max(0) as f64 + 0.5);
    let mut count = 0usize;
    for dy in -r..=r {
        for dz in -r..=r {
            for dx in -r..=r {
                let d2 = (dx * dx + dy * dy + dz * dz) as f64;
                if d2 > r_outer || (hollow && r > 0 && d2 < r_inner) {
                    continue;
                }
                count += 1;
                if count > MAX_EDIT_BLOCKS {
                    return Err(format!("sphere volume exceeds max {MAX_EDIT_BLOCKS}"));
                }
            }
        }
    }
    Ok(count)
}

pub fn check_cylinder_limit(radius: i32, height: i32, hollow: bool) -> Result<usize, String> {
    if radius < 0 {
        return Err("radius must be >= 0".into());
    }
    if height < 1 {
        return Err("height must be >= 1".into());
    }
    if radius > 64 || height > 128 {
        return Err("cylinder dimensions exceed max (radius 64, height 128)".into());
    }
    let r = radius;
    let r_outer = (r as f64 + 0.5) * (r as f64 + 0.5);
    let r_inner = ((r - 1).max(0) as f64 + 0.5) * ((r - 1).max(0) as f64 + 0.5);
    let mut slice = 0usize;
    for dz in -r..=r {
        for dx in -r..=r {
            let d2 = (dx * dx + dz * dz) as f64;
            if d2 <= r_outer && !(hollow && r > 0 && d2 < r_inner) {
                slice += 1;
            }
        }
    }
    let total = slice
        .checked_mul(height as usize)
        .ok_or("cylinder volume overflow")?;
    if total > MAX_EDIT_BLOCKS {
        return Err(format!("cylinder volume {total} exceeds max {MAX_EDIT_BLOCKS}"));
    }
    Ok(total)
}

pub fn check_pyramid_limit(size: i32, hollow: bool) -> Result<usize, String> {
    if size < 1 {
        return Err("size must be >= 1".into());
    }
    if size > 64 {
        return Err("pyramid size exceeds max 64".into());
    }
    let mut total = 0usize;
    for y in 0..size {
        let half = (size - 1 - y) as usize;
        let full_side = 2 * half + 1;
        let mut layer = full_side * full_side;
        if hollow && y > 0 && half > 0 {
            let inner_side = 2 * (half - 1) + 1;
            layer -= inner_side * inner_side;
        }
        total += layer;
        if total > MAX_EDIT_BLOCKS {
            return Err(format!("pyramid volume exceeds max {MAX_EDIT_BLOCKS}"));
        }
    }
    Ok(total)
}

pub fn make_sphere(
    inst: &mut Instance,
    center: BlockPos,
    pattern: &BlockPattern,
    radius: i32,
    hollow: bool,
    mask: Option<&BlockMask>,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_sphere_limit(radius, hollow)?;
    let r = radius;
    let r64 = i64::from(r);
    check_shape_bounds(
        [
            i64::from(center.x) - r64,
            i64::from(center.y) - r64,
            i64::from(center.z) - r64,
        ],
        [
            i64::from(center.x) + r64,
            i64::from(center.y) + r64,
            i64::from(center.z) + r64,
        ],
    )?;
    let r_outer = (r as f64 + 0.5) * (r as f64 + 0.5);
    let r_inner = ((r - 1).max(0) as f64 + 0.5) * ((r - 1).max(0) as f64 + 0.5);
    let mut changes = Vec::new();
    for dy in -r..=r {
        for dz in -r..=r {
            for dx in -r..=r {
                let d2 = (dx * dx + dy * dy + dz * dz) as f64;
                if d2 > r_outer || (hollow && r > 0 && d2 < r_inner) {
                    continue;
                }
                let pos = BlockPos::new(center.x + dx, center.y + dy, center.z + dz);
                let old = inst.block(pos);
                if let Some(m) = mask
                    && !m.matches(old, inst.block_table())
                {
                    continue;
                }
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ShapeOpts<'a> {
    pub hollow: bool,
    pub mask: Option<&'a BlockMask>,
}

pub fn make_cylinder(
    inst: &mut Instance,
    center: BlockPos,
    pattern: &BlockPattern,
    radius: i32,
    height: i32,
    opts: ShapeOpts<'_>,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_cylinder_limit(radius, height, opts.hollow)?;
    let r = radius;
    let h = height;
    let r64 = i64::from(r);
    let h64 = i64::from(h);
    check_shape_bounds(
        [
            i64::from(center.x) - r64,
            i64::from(center.y),
            i64::from(center.z) - r64,
        ],
        [
            i64::from(center.x) + r64,
            i64::from(center.y) + h64 - 1,
            i64::from(center.z) + r64,
        ],
    )?;
    let r_outer = (r as f64 + 0.5) * (r as f64 + 0.5);
    let r_inner = ((r - 1).max(0) as f64 + 0.5) * ((r - 1).max(0) as f64 + 0.5);
    let mut changes = Vec::new();
    for dy in 0..h {
        for dz in -r..=r {
            for dx in -r..=r {
                let d2 = (dx * dx + dz * dz) as f64;
                if d2 > r_outer || (opts.hollow && r > 0 && d2 < r_inner) {
                    continue;
                }
                let pos = BlockPos::new(center.x + dx, center.y + dy, center.z + dz);
                let old = inst.block(pos);
                if let Some(m) = opts.mask
                    && !m.matches(old, inst.block_table())
                {
                    continue;
                }
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

pub fn make_pyramid(
    inst: &mut Instance,
    center: BlockPos,
    pattern: &BlockPattern,
    size: i32,
    hollow: bool,
    rng: &mut u64,
) -> Result<EditDelta, String> {
    check_pyramid_limit(size, hollow)?;
    let s = size;
    let span = i64::from(s) - 1;
    check_shape_bounds(
        [
            i64::from(center.x) - span,
            i64::from(center.y),
            i64::from(center.z) - span,
        ],
        [
            i64::from(center.x) + span,
            i64::from(center.y) + span,
            i64::from(center.z) + span,
        ],
    )?;
    let mut changes = Vec::new();
    for y in 0..s {
        let half = s - 1 - y;
        for z in -half..=half {
            for x in -half..=half {
                if hollow && y > 0 && x.abs() < half && z.abs() < half {
                    continue;
                }
                let pos = BlockPos::new(center.x + x, center.y + y, center.z + z);
                let old = inst.block(pos);
                let next = pattern.sample(rng);
                if old != next && inst.place(pos, next) {
                    changes.push((pos, old, next));
                }
            }
        }
    }
    Ok(EditDelta { changes })
}

/// Smooths column surface heights by averaging 3×3 neighbors around `center`.
pub fn apply_smooth(
    inst: &mut Instance,
    center: BlockPos,
    radius: i32,
    mask: Option<&BlockMask>,
) -> EditDelta {
    let r = radius.clamp(1, 16);
    let top_stone = inst
        .block_table()
        .state("minecraft:stone", &[])
        .unwrap_or(BlockState::AIR);
    let mut tops: HashMap<(i32, i32), (i32, BlockState)> = HashMap::new();
    for dz in -(r + 1)..=(r + 1) {
        for dx in -(r + 1)..=(r + 1) {
            let x = center.x.saturating_add(dx);
            let z = center.z.saturating_add(dz);
            let y_lo = center.y.saturating_sub(16);
            let y_hi = center.y.saturating_add(16);
            let mut found = (y_lo, top_stone);
            for y in (y_lo..=y_hi).rev() {
                let st = inst.block(BlockPos::new(x, y, z));
                if !inst.block_table().info(st).is_air {
                    found = (y, st);
                    break;
                }
            }
            tops.insert((x, z), found);
        }
    }

    let mut changes = Vec::new();
    for dz in -r..=r {
        for dx in -r..=r {
            if dx * dx + dz * dz > r * r {
                continue;
            }
            let x = center.x.saturating_add(dx);
            let z = center.z.saturating_add(dz);
            let (cur_y, cur_st) = tops[&(x, z)];
            let mut sum = 0i64;
            for nz in -1..=1 {
                for nx in -1..=1 {
                    sum += i64::from(tops[&(x.saturating_add(nx), z.saturating_add(nz))].0);
                }
            }
            let avg = (sum as f64 / 9.0).round() as i32;
            if avg > cur_y {
                for y in (cur_y + 1)..=avg {
                    let pos = BlockPos::new(x, y, z);
                    let old = inst.block(pos);
                    if let Some(m) = mask
                        && !m.matches(old, inst.block_table())
                    {
                        continue;
                    }
                    if old != cur_st && inst.place(pos, cur_st) {
                        changes.push((pos, old, cur_st));
                    }
                }
            } else if avg < cur_y {
                for y in (avg + 1)..=cur_y {
                    let pos = BlockPos::new(x, y, z);
                    let old = inst.block(pos);
                    if let Some(m) = mask
                        && !m.matches(old, inst.block_table())
                    {
                        continue;
                    }
                    if old != BlockState::AIR && inst.place(pos, BlockState::AIR) {
                        changes.push((pos, old, BlockState::AIR));
                    }
                }
            }
        }
    }
    EditDelta { changes }
}

/// Raycasts from eye position along look angles up to 120 blocks for brush application.
pub fn raycast_block(
    inst: &Instance,
    eye: [f64; 3],
    yaw: f32,
    pitch: f32,
    max_dist: f64,
) -> Option<BlockPos> {
    let yr = (yaw as f64).to_radians();
    let pr = (pitch as f64).to_radians();
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    let steps = (max_dist / 0.25).ceil() as i32;
    for i in 1..=steps {
        let t = i as f64 * 0.25;
        let pos = BlockPos::new(
            (eye[0] + dir[0] * t).floor() as i32,
            (eye[1] + dir[1] * t).floor() as i32,
            (eye[2] + dir[2] * t).floor() as i32,
        );
        let st = inst.block(pos);
        if !inst.block_table().info(st).is_air {
            return Some(pos);
        }
    }
    None
}
