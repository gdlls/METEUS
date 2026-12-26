//! Entity movement against block collision shapes (`Entity.collide` without step-up):
//! the movement is clipped axis by axis, Y first, then the larger horizontal axis.
//! The full client physics (players, step-up, special blocks) is the `mc-physics` work of P4/P7.

use mc_data::blocks::{BlockState, BlockTable};
use mc_world::chunk::World;

/// `LivingEntity.updateFallFlyingMovement`. Gravity is already adjusted for slow
/// falling by the caller. Vanilla's final drag constants are floats promoted to double.
pub fn gliding_velocity(mut velocity: [f64; 3], yaw: f32, pitch: f32, gravity: f64) -> [f64; 3] {
    let look = mc_types::mth::view_vector(yaw, pitch);
    let pitch = (pitch * mc_types::mth::DEG_TO_RAD) as f64;
    let horizontal_look = (look[0] * look[0] + look[2] * look[2]).sqrt();
    let speed = (velocity[0] * velocity[0] + velocity[2] * velocity[2]).sqrt();
    let cosine = pitch.cos();
    let lift = cosine * cosine;
    velocity[1] += gravity * (-1.0 + lift * 0.75);
    if velocity[1] < 0.0 && horizontal_look > 0.0 {
        let descent = velocity[1] * -0.1 * lift;
        velocity[0] += look[0] * descent / horizontal_look;
        velocity[1] += descent;
        velocity[2] += look[2] * descent / horizontal_look;
    }
    if pitch < 0.0 && horizontal_look > 0.0 {
        let climb = speed * -mc_types::mth::sin(pitch) as f64 * 0.04;
        velocity[0] += -look[0] * climb / horizontal_look;
        velocity[1] += climb * 3.2;
        velocity[2] += -look[2] * climb / horizontal_look;
    }
    if horizontal_look > 0.0 {
        velocity[0] += (look[0] / horizontal_look * speed - velocity[0]) * 0.1;
        velocity[2] += (look[2] / horizontal_look * speed - velocity[2]) * 0.1;
    }
    [
        velocity[0] * 0.99f32 as f64,
        velocity[1] * 0.98f32 as f64,
        velocity[2] * 0.99f32 as f64,
    ]
}

/// Attached firework acceleration; clients also simulate this from rocket metadata.
pub fn firework_boost(velocity: [f64; 3], look: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| {
        velocity[axis] + (look[axis] * 0.1 + (look[axis] * 1.5 - velocity[axis]) * 0.5)
    })
}

/// `FlowingFluid.getFlow`: horizontal surface-height gradient plus the downward pull of a
/// falling stream. This is shared by every entity's `updateFluidHeightAndDoFluidPushing`.
pub fn fluid_flow(world: &World, blocks: &BlockTable, pos: [f64; 3]) -> Option<([f64; 3], bool)> {
    let p = mc_types::BlockPos::new(
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    );
    let state = world.block(p.x, p.y, p.z);
    let fluid = blocks.info(state).fluid?;
    let stacked = blocks
        .info(world.block(p.x, p.y + 1, p.z))
        .fluid
        .is_some_and(|above| above.lava == fluid.lava);
    if pos[1] - p.y as f64 >= if stacked { 1.0 } else { fluid.height as f64 } {
        return None;
    }
    let same = |q: mc_types::BlockPos| {
        blocks
            .info(world.block(q.x, q.y, q.z))
            .fluid
            .filter(|other| other.lava == fluid.lava)
    };
    let mut flow = [0.0, 0.0, 0.0];
    for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        let q = mc_types::BlockPos::new(p.x + dx, p.y, p.z + dz);
        let neighbour = world.block(q.x, q.y, q.z);
        if blocks
            .info(neighbour)
            .fluid
            .is_some_and(|other| other.lava != fluid.lava)
        {
            continue;
        }
        let delta = if let Some(other) = same(q) {
            fluid.height as f64 - other.height as f64
        } else if !blocks.info(neighbour).blocks_motion {
            let below = mc_types::BlockPos::new(q.x, q.y - 1, q.z);
            same(below).map_or(0.0, |other| {
                fluid.height as f64 - (other.height as f64 - 8.0 / 9.0)
            })
        } else {
            0.0
        };
        flow[0] += dx as f64 * delta;
        flow[2] += dz as f64 * delta;
    }
    let horizontal = (flow[0] * flow[0] + flow[2] * flow[2]).sqrt();
    if horizontal > 1.0E-7 {
        flow[0] /= horizontal;
        flow[2] /= horizontal;
    }
    if fluid.falling {
        // The neighbour's sturdy bit is the face pointing back at the fluid:
        // `isFaceSturdy(level, pos.relative(dir), dir.getOpposite())`.
        let wall = [(0, -1, 3), (1, 0, 4), (0, 1, 2), (-1, 0, 5)]
            .into_iter()
            .any(|(dx, dz, face)| {
                [p.y, p.y + 1].into_iter().any(|y| {
                    let state = world.block(p.x + dx, y, p.z + dz);
                    let info = blocks.info(state);
                    !info.fluid.is_some_and(|other| other.lava == fluid.lava)
                        && blocks.block_of(state).name != "minecraft:ice"
                        && info.sturdy & (1 << face) != 0
                })
            });
        if wall {
            flow[1] = -6.0;
            let len = (flow[0] * flow[0] + flow[1] * flow[1] + flow[2] * flow[2]).sqrt();
            flow = [flow[0] / len, flow[1] / len, flow[2] / len];
        }
    }
    Some((flow, fluid.lava))
}

/// Adds vanilla fluid current acceleration, including the 0.0045 minimum current used for
/// nearly stationary entities.
pub fn push_by_fluid(velocity: &mut [f64; 3], flow: [f64; 3], lava: bool) {
    // Every current METEUS instance uses an overworld dimension (FAST_LAVA is false).
    let amount = if lava { 0.0023333333333333335 } else { 0.014 };
    let mut push = [flow[0] * amount, flow[1] * amount, flow[2] * amount];
    let speed = (push[0] * push[0] + push[1] * push[1] + push[2] * push[2]).sqrt();
    if velocity[0].abs() < 0.003 && velocity[2].abs() < 0.003 && speed > 0.0 && speed < 0.0045 {
        let scale = 0.0045 / speed;
        push = [push[0] * scale, push[1] * scale, push[2] * scale];
    }
    for axis in 0..3 {
        velocity[axis] += push[axis];
    }
}

/// Fluid types actually touched by an entity box (`isInWater` / `isInLava`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FluidContact {
    pub water: bool,
    pub lava: bool,
}

/// 1.21.11 `Entity.updateFluidHeightAndDoFluidPushing`: sample every fluid cell
/// touched by the deflated entity box. Players receive the average current; other
/// entities receive its normalized direction. A shallow contact scales each sample.
/// Returns the water/lava contact flags even when the fluids are stationary.
pub fn apply_fluid_current_contact(
    world: &World,
    blocks: &BlockTable,
    entity_box: Aabb,
    player: bool,
    velocity: &mut [f64; 3],
) -> FluidContact {
    let area = inflate(entity_box, -0.001, -0.001, -0.001);
    let lo = [
        area[0].floor() as i32,
        area[1].floor() as i32,
        area[2].floor() as i32,
    ];
    let hi = [
        area[3].ceil() as i32 - 1,
        area[4].ceil() as i32 - 1,
        area[5].ceil() as i32 - 1,
    ];
    // Vanilla refuses a partial sample when a neighbouring chunk is not loaded.
    for x in ((entity_box[0] - 1.0).floor() as i32) >> 4..=((entity_box[3] + 1.0).ceil() as i32) >> 4 {
        for z in ((entity_box[2] - 1.0).floor() as i32) >> 4..=((entity_box[5] + 1.0).ceil() as i32) >> 4 {
            if world.chunk(mc_types::ChunkPos::new(x, z)).is_none() {
                return FluidContact::default();
            }
        }
    }
    let mut heights = [0.0f64; 2];
    let mut currents = [[0.0; 3]; 2];
    let mut counts = [0usize; 2];
    let mut contact = FluidContact::default();
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let Some(fluid) = blocks.info(world.block(x, y, z)).fluid else {
                    continue;
                };
                let stacked = blocks
                    .info(world.block(x, y + 1, z))
                    .fluid
                    .is_some_and(|other| other.lava == fluid.lava);
                let top = y as f64 + if stacked { 1.0 } else { fluid.height as f64 };
                if top < area[1] {
                    continue;
                }
                let index = usize::from(fluid.lava);
                if fluid.lava {
                    contact.lava = true;
                } else {
                    contact.water = true;
                }
                heights[index] = heights[index].max(top - area[1]);
                if let Some((flow, _)) = fluid_flow(world, blocks, [x as f64 + 0.5, y as f64, z as f64 + 0.5])
                {
                    let factor = if heights[index] < 0.4 { heights[index] } else { 1.0 };
                    for (sum, value) in currents[index].iter_mut().zip(flow) {
                        *sum += value * factor;
                    }
                    counts[index] += 1;
                }
            }
        }
    }
    for index in 0..2 {
        let sum = currents[index];
        let length2 = sum.iter().map(|value| value * value).sum::<f64>();
        if counts[index] == 0 || length2 == 0.0 {
            continue;
        }
        let divisor = if player {
            counts[index] as f64
        } else {
            // Vec3.normalize returns ZERO for vectors shorter than 1e-4.
            if length2.sqrt() / (counts[index] as f64) < 1.0E-4 {
                continue;
            }
            length2.sqrt()
        };
        push_by_fluid(velocity, sum.map(|value| value / divisor), index == 1);
    }
    contact
}

/// Water-contact flag of [`apply_fluid_current_contact`] (`Entity.wasTouchingWater`).
pub fn apply_fluid_current(
    world: &World,
    blocks: &BlockTable,
    entity_box: Aabb,
    player: bool,
    velocity: &mut [f64; 3],
) -> bool {
    apply_fluid_current_contact(world, blocks, entity_box, player, velocity).water
}

/// `[min x, min y, min z, max x, max y, max z]`.
pub type Aabb = [f64; 6];

/// The moving entity's `CollisionContext` fields that affect block collision shapes
/// (`EntityCollisionContext.of(entity)`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShapeContext {
    /// `Entity.getY()` when the collision shapes are queried (`CollisionContext.isAbove`).
    pub entity_bottom: f64,
    /// `Entity.isDescending()` (sneaking).
    pub descending: bool,
    /// `PowderSnowBlock.canEntityWalkOnPowderSnow`.
    pub can_walk_on_powder_snow: bool,
    /// `Entity.fallDistance` during the move.
    pub fall_distance: f64,
}

const EPS: f64 = 1.0E-7;

fn state_prop_value<'a>(key: &'a str, prop: &str) -> Option<&'a str> {
    let start = key.find('[')?;
    let inner = key[start + 1..].strip_suffix(']')?;
    inner.split(',').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == prop).then_some(value)
    })
}

/// `BlockTags.CLIMBABLE` in 1.21.11.
fn is_climbable_name(name: &str) -> bool {
    matches!(
        name,
        "minecraft:ladder"
            | "minecraft:vine"
            | "minecraft:scaffolding"
            | "minecraft:twisting_vines"
            | "minecraft:twisting_vines_plant"
            | "minecraft:weeping_vines"
            | "minecraft:weeping_vines_plant"
            | "minecraft:cave_vines"
            | "minecraft:cave_vines_plant"
    )
}

/// `BlockTags.CAN_GLIDE_THROUGH` in 1.21.11: not climbable while fall flying.
fn is_can_glide_through(name: &str) -> bool {
    matches!(
        name,
        "minecraft:vine"
            | "minecraft:twisting_vines"
            | "minecraft:twisting_vines_plant"
            | "minecraft:weeping_vines"
            | "minecraft:weeping_vines_plant"
            | "minecraft:cave_vines"
            | "minecraft:cave_vines_plant"
    )
}

/// `LivingEntity.onClimbable()`: the climbable tag (vines do not count while `fall_flying`),
/// or an open trapdoor directly above a matching-facing ladder.
pub fn on_climbable(world: &World, blocks: &BlockTable, pos: [f64; 3], fall_flying: bool) -> bool {
    let bx = pos[0].floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    let state = world.block(bx, by, bz);
    let name = blocks.block_of(state).name.as_str();
    if fall_flying && is_can_glide_through(name) {
        return false;
    }
    if is_climbable_name(name) {
        return true;
    }
    if !name.ends_with("_trapdoor") {
        return false;
    }
    let key = blocks.state_name(state);
    if state_prop_value(key, "open") != Some("true") {
        return false;
    }
    let below = world.block(bx, by - 1, bz);
    if blocks.block_of(below).name != "minecraft:ladder" {
        return false;
    }
    let below_key = blocks.state_name(below);
    state_prop_value(key, "facing").is_some()
        && state_prop_value(key, "facing") == state_prop_value(below_key, "facing")
}

/// `Entity.isInWater()` (`Entity.updateFluidHeightAndDoFluidPushing` water contact): the
/// deflated entity box reaches a water cell whose surface is at or above the box bottom.
/// Vanilla refuses the sample when the 1-block-inflated box touches an unloaded chunk.
pub fn in_water(world: &World, blocks: &BlockTable, entity_box: Aabb) -> bool {
    for x in ((entity_box[0] - 1.0).floor() as i32) >> 4..=((entity_box[3] + 1.0).ceil() as i32) >> 4 {
        for z in ((entity_box[2] - 1.0).floor() as i32) >> 4..=((entity_box[5] + 1.0).ceil() as i32) >> 4 {
            if world.chunk(mc_types::ChunkPos::new(x, z)).is_none() {
                return false;
            }
        }
    }
    let area = inflate(entity_box, -0.001, -0.001, -0.001);
    let lo = [
        area[0].floor() as i32,
        area[1].floor() as i32,
        area[2].floor() as i32,
    ];
    let hi = [
        area[3].ceil() as i32 - 1,
        area[4].ceil() as i32 - 1,
        area[5].ceil() as i32 - 1,
    ];
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let Some(fluid) = blocks.info(world.block(x, y, z)).fluid else {
                    continue;
                };
                if fluid.lava {
                    continue;
                }
                let stacked = blocks
                    .info(world.block(x, y + 1, z))
                    .fluid
                    .is_some_and(|other| other.lava == fluid.lava);
                let top = y as f64 + if stacked { 1.0 } else { fluid.height as f64 };
                if top >= area[1] {
                    return true;
                }
            }
        }
    }
    false
}

/// `Entity.checkInsideBlocks` powder snow `entityInside` detection: the swept entity box
/// from `from` to `to` touches the full-block `getEntityInsideCollisionShape`
/// (`AABB.collidedAlongVector`).
pub fn inside_powder_snow(
    world: &World,
    blocks: &BlockTable,
    from: [f64; 3],
    to: [f64; 3],
    width: f64,
    height: f64,
) -> bool {
    let box_from = entity_box(from, width, height);
    let box_to = entity_box(to, width, height);
    let lo = [
        box_from[0].min(box_to[0]).floor() as i32,
        box_from[1].min(box_to[1]).floor() as i32,
        box_from[2].min(box_to[2]).floor() as i32,
    ];
    let hi = [
        box_from[3].max(box_to[3]).ceil() as i32 - 1,
        box_from[4].max(box_to[4]).ceil() as i32 - 1,
        box_from[5].max(box_to[5]).ceil() as i32 - 1,
    ];
    let center_from = [from[0], from[1] + height * 0.5, from[2]];
    let center_to = [to[0], to[1] + height * 0.5, to[2]];
    let half = [width * 0.5 - 1.0e-7, height * 0.5 - 1.0e-7, width * 0.5 - 1.0e-7];
    let contains = |b: &Aabb, p: [f64; 3]| {
        p[0] >= b[0] && p[0] < b[3] && p[1] >= b[1] && p[1] < b[4] && p[2] >= b[2] && p[2] < b[5]
    };
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let state = world.block(x, y, z);
                if state == BlockState::AIR || blocks.block_of(state).name != "minecraft:powder_snow" {
                    continue;
                }
                let inflated = [
                    x as f64 - half[0],
                    y as f64 - half[1],
                    z as f64 - half[2],
                    x as f64 + 1.0 + half[0],
                    y as f64 + 1.0 + half[1],
                    z as f64 + 1.0 + half[2],
                ];
                if contains(&inflated, center_from)
                    || contains(&inflated, center_to)
                    || segment_box(center_from, center_to, &inflated).is_some()
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn entity_box(pos: [f64; 3], width: f64, height: f64) -> Aabb {
    let h = width / 2.0;
    [
        pos[0] - h,
        pos[1],
        pos[2] - h,
        pos[0] + h,
        pos[1] + height,
        pos[2] + h,
    ]
}

pub fn inflate(b: Aabb, x: f64, y: f64, z: f64) -> Aabb {
    [b[0] - x, b[1] - y, b[2] - z, b[3] + x, b[4] + y, b[5] + z]
}

pub fn intersects(a: &Aabb, b: &Aabb) -> bool {
    a[0] < b[3] && a[3] > b[0] && a[1] < b[4] && a[4] > b[1] && a[2] < b[5] && a[5] > b[2]
}

/// Reads the block at `(x, y, z)` from a chunk column fetched once per `(x, z)`.
#[inline]
fn column_block(chunk: &mc_world::chunk::Chunk, min_section: i32, x: i32, y: i32, z: i32) -> BlockState {
    let si = (y >> 4) - min_section;
    if si < 0 || si as usize >= chunk.sections.len() {
        return BlockState::AIR;
    }
    let idx = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
    BlockState(chunk.sections[si as usize].blocks.get(idx))
}

/// Visits the collision boxes of the blocks around `area` (one extra block below for
/// tall shapes) until `visit` returns false. No allocation per call.
fn visit_block_boxes(
    world: &World,
    t: &BlockTable,
    area: Aabb,
    shape: Option<&ShapeContext>,
    mut visit: impl FnMut(Aabb) -> bool,
) {
    let lo = [
        (area[0] - EPS).floor() as i32 - 1,
        (area[1] - EPS).floor() as i32 - 1,
        (area[2] - EPS).floor() as i32 - 1,
    ];
    let hi = [
        (area[3] + EPS).floor() as i32 + 1,
        (area[4] + EPS).floor() as i32 + 1,
        (area[5] + EPS).floor() as i32 + 1,
    ];
    let min_section = world.dim.min_section;
    for x in lo[0]..=hi[0] {
        let cx = x >> 4;
        for z in lo[2]..=hi[2] {
            // One hash lookup per chunk column instead of one per block cell.
            let Some(chunk) = world.chunks.get(&mc_types::ChunkPos::new(cx, z >> 4)) else {
                continue;
            };
            for y in lo[1]..=hi[1] {
                let s = column_block(chunk, min_section, x, y, z);
                if s == BlockState::AIR {
                    continue;
                }
                let info = t.info(s);
                // `PowderSnowBlock.getCollisionShape`: context-dependent, empty in the
                // context-free block table.
                const POWDER_FALLING: [[f64; 6]; 1] = [[0.0, 0.0, 0.0, 1.0, 0.9_f32 as f64, 1.0]];
                const POWDER_FULL: [[f64; 6]; 1] = [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
                let boxes: &[[f64; 6]] = if let Some(sc) = shape
                    && t.block_of(s).name == "minecraft:powder_snow"
                {
                    if sc.fall_distance > 2.5 {
                        &POWDER_FALLING
                    } else if sc.can_walk_on_powder_snow
                        && sc.entity_bottom > y as f64 + 1.0 - 1.0e-5_f32 as f64
                        && !sc.descending
                    {
                        &POWDER_FULL
                    } else {
                        &[]
                    }
                } else {
                    &t.shapes[info.collision as usize]
                };
                let [sx, sz] = t.shape_shift(s, x, z);
                for b in boxes {
                    let bb = [
                        x as f64 + sx + b[0],
                        y as f64 + b[1],
                        z as f64 + sz + b[2],
                        x as f64 + sx + b[3],
                        y as f64 + b[4],
                        z as f64 + sz + b[5],
                    ];
                    if intersects(&bb, &area) && !visit(bb) {
                        return;
                    }
                }
            }
        }
    }
}

/// `Shapes.collide` for one axis (0 x, 1 y, 2 z).
fn clip<'a>(axis: usize, b: &Aabb, boxes: impl Iterator<Item = &'a Aabb>, mut d: f64) -> f64 {
    if d.abs() < EPS {
        return 0.0;
    }
    let (o1, o2) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    for s in boxes {
        let overlap = |k: usize| b[k] < s[k + 3] - EPS && b[k + 3] > s[k] + EPS;
        if !overlap(o1) || !overlap(o2) {
            continue;
        }
        if d > 0.0 && s[axis] >= b[axis + 3] - EPS {
            d = d.min(s[axis] - b[axis + 3]);
        } else if d < 0.0 && s[axis + 3] <= b[axis] + EPS {
            d = d.max(s[axis + 3] - b[axis]);
        }
    }
    if d.abs() < EPS { 0.0 } else { d }
}

fn offset(b: Aabb, axis: usize, d: f64) -> Aabb {
    let mut b = b;
    b[axis] += d;
    b[axis + 3] += d;
    b
}

/// The part of `mv` the box can travel.
pub fn collide(world: &World, t: &BlockTable, bb: Aabb, mv: [f64; 3]) -> [f64; 3] {
    collide_with_shape(world, t, bb, mv, None)
}

/// [`collide`] with the moving entity's collision context (`CollisionContext.of(entity)`), so
/// powder snow can expose its context-dependent collision shape.
pub fn collide_ctx(world: &World, t: &BlockTable, bb: Aabb, mv: [f64; 3], shape: &ShapeContext) -> [f64; 3] {
    collide_with_shape(world, t, bb, mv, Some(shape))
}

fn collide_with_shape(
    world: &World,
    t: &BlockTable,
    bb: Aabb,
    mv: [f64; 3],
    shape: Option<&ShapeContext>,
) -> [f64; 3] {
    if mv == [0.0; 3] {
        return mv;
    }
    let sweep = [
        bb[0] + mv[0].min(0.0),
        bb[1] + mv[1].min(0.0),
        bb[2] + mv[2].min(0.0),
        bb[3] + mv[0].max(0.0),
        bb[4] + mv[1].max(0.0),
        bb[5] + mv[2].max(0.0),
    ];
    // Entities normally touch only a handful of shapes; keep those inline and spill
    // to the heap only for unusually large sweeps.
    let mut inline = [[0.0; 6]; 16];
    let mut count = 0usize;
    let mut spill = Vec::new();
    visit_block_boxes(world, t, inflate(sweep, EPS, EPS, EPS), shape, |b| {
        if count < inline.len() {
            inline[count] = b;
            count += 1;
        } else {
            spill.push(b);
        }
        true
    });
    let mut out = [0.0; 3];
    let mut b = bb;
    let order = if mv[0].abs() < mv[2].abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    for axis in order {
        let d = clip(axis, &b, inline[..count].iter().chain(spill.iter()), mv[axis]);
        out[axis] = d;
        b = offset(b, axis, d);
    }
    out
}

/// Whether the box overlaps any block collision shape.
pub fn colliding(world: &World, t: &BlockTable, bb: Aabb) -> bool {
    colliding_with_shape(world, t, bb, None)
}

/// [`colliding`] with the moving entity's collision context.
pub fn colliding_ctx(world: &World, t: &BlockTable, bb: Aabb, shape: &ShapeContext) -> bool {
    colliding_with_shape(world, t, bb, Some(shape))
}

fn colliding_with_shape(world: &World, t: &BlockTable, bb: Aabb, shape: Option<&ShapeContext>) -> bool {
    let inner = inflate(bb, -EPS, -EPS, -EPS);
    let mut hit = false;
    // `visit_block_boxes` only reports shapes intersecting `inner`, so the first one is a hit.
    visit_block_boxes(world, t, inner, shape, |_| {
        hit = true;
        false
    });
    hit
}

/// Where a segment enters a box: (fraction 0..1 along the segment, face 0-5 as
/// `Direction` 3D data value: down, up, north, south, west, east).
pub fn segment_box(from: [f64; 3], to: [f64; 3], b: &Aabb) -> Option<(f64, u8)> {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let mut face = 0u8;
    // Faces hit when entering through the min / max side of each axis.
    const MIN_FACE: [u8; 3] = [4, 0, 2];
    const MAX_FACE: [u8; 3] = [5, 1, 3];
    for k in 0..3 {
        if d[k].abs() < 1.0E-12 {
            if from[k] < b[k] || from[k] > b[k + 3] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d[k];
        let (mut a, mut c) = ((b[k] - from[k]) * inv, (b[k + 3] - from[k]) * inv);
        let mut f = MIN_FACE[k];
        if a > c {
            std::mem::swap(&mut a, &mut c);
            f = MAX_FACE[k];
        }
        if a > t0 {
            t0 = a;
            face = f;
        }
        t1 = t1.min(c);
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, face))
}

/// Records a candidate block for [`clip_blocks`]. Ties keep the old scan's order:
/// first shape inside a block, then the smallest `(x, y, z)` block position.
fn consider_clip_block(
    world: &World,
    t: &BlockTable,
    from: [f64; 3],
    to: [f64; 3],
    pos: mc_types::BlockPos,
    best: &mut Option<(f64, mc_types::BlockPos, u8)>,
) {
    let s = world.block(pos.x, pos.y, pos.z);
    if s == BlockState::AIR {
        return;
    }
    for b in &t.shapes[t.info(s).collision as usize] {
        let bb = [
            pos.x as f64 + b[0],
            pos.y as f64 + b[1],
            pos.z as f64 + b[2],
            pos.x as f64 + b[3],
            pos.y as f64 + b[4],
            pos.z as f64 + b[5],
        ];
        if let Some((f, face)) = segment_box(from, to, &bb) {
            let better = match best {
                None => true,
                Some((bf, bp, _)) => f < *bf || (f == *bf && (pos.x, pos.y, pos.z) < (bp.x, bp.y, bp.z)),
            };
            if better {
                *best = Some((f, pos, face));
            }
        }
    }
}

/// `Level.clip` with collision shapes: the first block shape a segment touches.
/// Walks the blocks touched by the closed segment (spatial DDA, including boundary
/// cells) instead of scanning the whole segment bounding box.
pub fn clip_blocks(
    world: &World,
    t: &BlockTable,
    from: [f64; 3],
    to: [f64; 3],
) -> Option<([f64; 3], mc_types::BlockPos, u8)> {
    const TIE: f64 = 1.0E-12;
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let floor = [
        from[0].floor() as i32,
        from[1].floor() as i32,
        from[2].floor() as i32,
    ];
    let step: [i32; 3] = std::array::from_fn(|k| {
        if d[k] > 0.0 {
            1
        } else if d[k] < 0.0 {
            -1
        } else {
            0
        }
    });
    // Cell containing the segment for t > 0 (moving down from an integer starts below).
    let mut cell: [i32; 3] = std::array::from_fn(|k| {
        if d[k] < 0.0 && from[k] == from[k].floor() {
            floor[k] - 1
        } else {
            floor[k]
        }
    });
    // `d == 0` on a grid plane: the closed segment touches both neighbouring cells.
    let straddle: [bool; 3] = std::array::from_fn(|k| d[k] == 0.0 && from[k] == from[k].floor());
    let mut best: Option<(f64, mc_types::BlockPos, u8)> = None;
    let visit = |base: [i32; 3], best: &mut Option<(f64, mc_types::BlockPos, u8)>| {
        let xs = if straddle[0] {
            [base[0], base[0] - 1]
        } else {
            [base[0], base[0]]
        };
        let ys = if straddle[1] {
            [base[1], base[1] - 1]
        } else {
            [base[1], base[1]]
        };
        let zs = if straddle[2] {
            [base[2], base[2] - 1]
        } else {
            [base[2], base[2]]
        };
        for x in xs {
            for y in ys {
                for z in zs {
                    consider_clip_block(world, t, from, to, mc_types::BlockPos::new(x, y, z), best);
                }
            }
        }
    };
    // Starting exactly on a grid plane also touches the cell behind `t > 0` cell.
    let start_boundary: [bool; 3] = std::array::from_fn(|k| d[k] != 0.0 && from[k] == from[k].floor());
    let xs = if start_boundary[0] {
        [cell[0], cell[0] - step[0]]
    } else {
        [cell[0], cell[0]]
    };
    let ys = if start_boundary[1] {
        [cell[1], cell[1] - step[1]]
    } else {
        [cell[1], cell[1]]
    };
    let zs = if start_boundary[2] {
        [cell[2], cell[2] - step[2]]
    } else {
        [cell[2], cell[2]]
    };
    for x in xs {
        for y in ys {
            for z in zs {
                visit([x, y, z], &mut best);
            }
        }
    }
    let mut next_t: [f64; 3] = std::array::from_fn(|k| {
        if d[k] > 0.0 {
            (cell[k] as f64 + 1.0 - from[k]) / d[k]
        } else if d[k] < 0.0 {
            (cell[k] as f64 - from[k]) / d[k]
        } else {
            f64::INFINITY
        }
    });
    let delta_t: [f64; 3] = std::array::from_fn(|k| {
        if d[k] == 0.0 {
            f64::INFINITY
        } else {
            1.0 / d[k].abs()
        }
    });
    loop {
        let min_t = next_t.iter().copied().fold(f64::INFINITY, f64::min);
        if min_t > 1.0 + TIE {
            break;
        }
        let tied: [bool; 3] = std::array::from_fn(|k| next_t[k] <= min_t + TIE);
        // At an edge/vertex crossing the closed segment touches every combination of
        // the cells across the tied planes.
        for mask in 1..8u8 {
            let mut c = cell;
            let mut valid = true;
            for (k, c_k) in c.iter_mut().enumerate() {
                if mask & (1 << k) != 0 {
                    if !tied[k] {
                        valid = false;
                        break;
                    }
                    *c_k += step[k];
                }
            }
            if valid {
                visit(c, &mut best);
            }
        }
        for (k, tied_k) in tied.iter().enumerate() {
            if *tied_k {
                cell[k] += step[k];
                next_t[k] += delta_t[k];
            }
        }
    }
    best.map(|(f, pos, face)| {
        (
            [
                from[0] + (to[0] - from[0]) * f,
                from[1] + (to[1] - from[1]) * f,
                from[2] + (to[2] - from[2]) * f,
            ],
            pos,
            face,
        )
    })
}

/// Paper `ServerExplosion.clipsAnything`: whether the segment touches any block collision
/// shape, walking the blocks it crosses (DDA) instead of the whole bounding box.
pub fn clips_anything(world: &World, t: &BlockTable, from: [f64; 3], to: [f64; 3]) -> bool {
    const EPS: f64 = 1.0E-7;
    let adj = [
        EPS * (from[0] - to[0]),
        EPS * (from[1] - to[1]),
        EPS * (from[2] - to[2]),
    ];
    if adj == [0.0; 3] {
        return false;
    }
    let to_adj = [to[0] - adj[0], to[1] - adj[1], to[2] - adj[2]];
    let from_adj = [from[0] + adj[0], from[1] + adj[1], from[2] + adj[2]];
    let mut cur = [
        from_adj[0].floor() as i32,
        from_adj[1].floor() as i32,
        from_adj[2].floor() as i32,
    ];
    let diff = [
        to_adj[0] - from_adj[0],
        to_adj[1] - from_adj[1],
        to_adj[2] - from_adj[2],
    ];
    let step = [
        if diff[0] > 0.0 {
            1
        } else if diff[0] < 0.0 {
            -1
        } else {
            0
        },
        if diff[1] > 0.0 {
            1
        } else if diff[1] < 0.0 {
            -1
        } else {
            0
        },
        if diff[2] > 0.0 {
            1
        } else if diff[2] < 0.0 {
            -1
        } else {
            0
        },
    ];
    let nd = [
        if step[0] == 0 {
            f64::INFINITY
        } else {
            step[0] as f64 / diff[0]
        },
        if step[1] == 0 {
            f64::INFINITY
        } else {
            step[1] as f64 / diff[1]
        },
        if step[2] == 0 {
            f64::INFINITY
        } else {
            step[2] as f64 / diff[2]
        },
    ];
    let frac = |v: f64| v - v.floor();
    let mut nc = [0.0; 3];
    for k in 0..3 {
        nc[k] = if step[k] == 0 {
            f64::INFINITY
        } else {
            nd[k]
                * if step[k] > 0 {
                    1.0 - frac(from_adj[k])
                } else {
                    frac(from_adj[k])
                }
        };
    }
    let len2 = (to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + (to[2] - from[2]).powi(2);
    loop {
        let s = world.block(cur[0], cur[1], cur[2]);
        if s != BlockState::AIR && len2 >= 1.0E-7 {
            let shape = &t.shapes[t.info(s).collision as usize];
            // `VoxelShape.clip`: a start inside a full block counts as a hit.
            let full = shape.len() == 1 && shape[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            for b in shape {
                let bb = [
                    cur[0] as f64 + b[0],
                    cur[1] as f64 + b[1],
                    cur[2] as f64 + b[2],
                    cur[0] as f64 + b[3],
                    cur[1] as f64 + b[4],
                    cur[2] as f64 + b[5],
                ];
                let inside = (0..3).all(|k| from[k] > bb[k] && from[k] < bb[k + 3]);
                if inside && !full {
                    continue;
                }
                if segment_box(from, to, &bb).is_some() {
                    return true;
                }
            }
        }
        if (nc[0] > 1.0 && nc[1] > 1.0 && nc[2] > 1.0) || nc.iter().any(|v| v.is_nan()) {
            return false;
        }
        if nc[0] < nc[1] {
            if nc[0] < nc[2] {
                cur[0] += step[0];
                nc[0] += nd[0];
            } else {
                cur[2] += step[2];
                nc[2] += nd[2];
            }
        } else if nc[1] < nc[2] {
            cur[1] += step[1];
            nc[1] += nd[1];
        } else {
            cur[2] += step[2];
            nc[2] += nd[2];
        }
    }
}

/// What a player's look ray hits (`BlockHitResult`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub pos: mc_types::BlockPos,
    /// `Direction` 3D data value of the face hit (0 down .. 5 east).
    pub face: u8,
    pub point: [f64; 3],
}

/// `BlockGetter.clip` with `ClipContext.Block.OUTLINE`: walks the blocks along the segment
/// and returns the first outline shape (or, with `source_fluids`, fluid source surface) hit.
pub fn clip_outline(
    world: &World,
    t: &BlockTable,
    from: [f64; 3],
    to: [f64; 3],
    source_fluids: bool,
) -> Option<RayHit> {
    if from == to {
        return None;
    }
    const EPS: f64 = 1.0E-7;
    let to_adj = [
        to[0] + EPS * (from[0] - to[0]),
        to[1] + EPS * (from[1] - to[1]),
        to[2] + EPS * (from[2] - to[2]),
    ];
    let from_adj = [
        from[0] - EPS * (from[0] - to[0]),
        from[1] - EPS * (from[1] - to[1]),
        from[2] - EPS * (from[2] - to[2]),
    ];
    let mut cur = [
        from_adj[0].floor() as i32,
        from_adj[1].floor() as i32,
        from_adj[2].floor() as i32,
    ];
    let diff = [
        to_adj[0] - from_adj[0],
        to_adj[1] - from_adj[1],
        to_adj[2] - from_adj[2],
    ];
    let step = [
        if diff[0] > 0.0 {
            1
        } else if diff[0] < 0.0 {
            -1
        } else {
            0
        },
        if diff[1] > 0.0 {
            1
        } else if diff[1] < 0.0 {
            -1
        } else {
            0
        },
        if diff[2] > 0.0 {
            1
        } else if diff[2] < 0.0 {
            -1
        } else {
            0
        },
    ];
    let nd = [
        if step[0] == 0 {
            f64::INFINITY
        } else {
            step[0] as f64 / diff[0]
        },
        if step[1] == 0 {
            f64::INFINITY
        } else {
            step[1] as f64 / diff[1]
        },
        if step[2] == 0 {
            f64::INFINITY
        } else {
            step[2] as f64 / diff[2]
        },
    ];
    let frac = |v: f64| v - v.floor();
    let mut nc = [0.0; 3];
    for k in 0..3 {
        nc[k] = if step[k] == 0 {
            f64::INFINITY
        } else {
            nd[k]
                * if step[k] > 0 {
                    1.0 - frac(from_adj[k])
                } else {
                    frac(from_adj[k])
                }
        };
    }
    loop {
        let s = world.block(cur[0], cur[1], cur[2]);
        let mut best: Option<(f64, u8)> = None;
        if s != BlockState::AIR {
            let info = t.info(s);
            let mut boxes: Vec<[f64; 6]> = t.shapes[info.outline as usize].clone();
            if source_fluids
                && let Some(f) = info.fluid
                && f.source
            {
                let above = world.block(cur[0], cur[1] + 1, cur[2]);
                let same = t.info(above).fluid.is_some_and(|g| g.lava == f.lava);
                boxes.push([0.0, 0.0, 0.0, 1.0, if same { 1.0 } else { 8.0 / 9.0 }, 1.0]);
            }
            for b in &boxes {
                let bb = [
                    cur[0] as f64 + b[0],
                    cur[1] as f64 + b[1],
                    cur[2] as f64 + b[2],
                    cur[0] as f64 + b[3],
                    cur[1] as f64 + b[4],
                    cur[2] as f64 + b[5],
                ];
                if let Some((f, face)) = segment_box(from, to, &bb)
                    && best.is_none_or(|(bf, _)| f < bf)
                {
                    best = Some((f, face));
                }
            }
        }
        if let Some((f, face)) = best {
            return Some(RayHit {
                pos: mc_types::BlockPos::new(cur[0], cur[1], cur[2]),
                face,
                point: [
                    from[0] + (to[0] - from[0]) * f,
                    from[1] + (to[1] - from[1]) * f,
                    from[2] + (to[2] - from[2]) * f,
                ],
            });
        }
        if (nc[0] > 1.0 && nc[1] > 1.0 && nc[2] > 1.0) || nc.iter().any(|v| v.is_nan()) {
            return None;
        }
        if nc[0] < nc[1] {
            if nc[0] < nc[2] {
                cur[0] += step[0];
                nc[0] += nd[0];
            } else {
                cur[2] += step[2];
                nc[2] += nd[2];
            }
        } else if nc[1] < nc[2] {
            cur[1] += step[1];
            nc[1] += nd[1];
        } else {
            cur[2] += step[2];
            nc[2] += nd[2];
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn gliding_matches_actual_living_entity_movement() {
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../../data/vanilla-26.4.1/extracted/mth_vectors.json"
        ))
        .unwrap();
        for sample in golden["gliding"].as_array().unwrap() {
            let yaw = f32::from_bits(sample["yaw_bits"].as_u64().unwrap() as u32);
            let pitch = f32::from_bits(sample["pitch_bits"].as_u64().unwrap() as u32);
            let read = |key: &str| {
                std::array::from_fn(|axis| {
                    f64::from_bits(sample[key][axis].as_str().unwrap().parse::<u64>().unwrap())
                })
            };
            let expected: [f64; 3] = read("result");
            let actual =
                super::gliding_velocity(read("velocity"), yaw, pitch, sample["gravity"].as_f64().unwrap());
            for axis in 0..3 {
                assert!(
                    (actual[axis] - expected[axis]).abs() < 1e-14,
                    "{yaw} {pitch}, axis {axis}: {actual:?} != {expected:?}"
                );
            }
        }
    }

    use super::*;

    #[test]
    fn fluid_box_averages_player_current_and_normalizes_item_current() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let source = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        let lower = blocks
            .state("minecraft:water", &[("level".into(), "7".into())])
            .unwrap();
        for (x, state) in [(7, source), (8, lower), (9, source)] {
            world.set_block(x, 64, 8, state, &blocks);
        }
        let area = entity_box([7.9, 64.01, 8.5], 0.6, 1.8);
        let mut player = [0.0; 3];
        let mut item = [0.0; 3];
        apply_fluid_current(&world, &blocks, area, true, &mut player);
        apply_fluid_current(&world, &blocks, area, false, &mut item);
        assert!((player[0] - 0.007).abs() < 1e-10, "{player:?}");
        assert!((item[0] - 0.014).abs() < 1e-10, "{item:?}");
        let mut shallow_velocity = [0.1, 0.0, 0.0];
        apply_fluid_current(
            &world,
            &blocks,
            entity_box([7.5, 64.8, 8.5], 0.6, 1.8),
            true,
            &mut shallow_velocity,
        );
        let depth = 64.0 + blocks.info(source).fluid.unwrap().height as f64 - 64.801;
        assert!(
            (shallow_velocity[0] - (0.1 + 0.014 * depth)).abs() < 1e-10,
            "{shallow_velocity:?}"
        );
        let mut falling = [0.0, -1.0, 0.0];
        push_by_fluid(&mut falling, [1.0, 0.0, 0.0], true);
        assert!((falling[0] - 0.0045).abs() < 1e-12);
        let mut moving = [0.1, 0.0, 0.0];
        push_by_fluid(&mut moving, [1.0, 0.0, 0.0], true);
        assert!((moving[0] - 0.10233333333333333).abs() < 1e-12);
    }

    #[test]
    fn segment_enters_box_through_the_right_face() {
        let b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let (f, face) = segment_box([-1.0, 0.5, 0.5], [2.0, 0.5, 0.5], &b).unwrap();
        assert!((f - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(face, 4, "west face");
        assert_eq!(
            segment_box([0.5, 2.0, 0.5], [0.5, 0.5, 0.5], &b).unwrap().1,
            1,
            "from above: up face"
        );
        assert!(segment_box([-1.0, 2.0, 0.5], [2.0, 2.0, 0.5], &b).is_none());
    }

    #[test]
    fn fluid_height_gradient_pushes_toward_the_lower_surface() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let source = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        let lower = blocks
            .state("minecraft:water", &[("level".into(), "7".into())])
            .unwrap();
        world.set_block(0, 64, 0, source, &blocks);
        world.set_block(1, 64, 0, lower, &blocks);
        let (flow, lava) = fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap();
        assert!(!lava);
        assert!(flow[0] > 0.99, "{flow:?}");
        let mut velocity = [0.0; 3];
        push_by_fluid(&mut velocity, flow, false);
        assert!(velocity[0] >= 0.0045, "{velocity:?}");

        // With another water block above, the occupied height is a full block even
        // though the own height used for the flow gradient remains 8/9.
        assert!(fluid_flow(&world, &blocks, [0.5, 64.95, 0.5]).is_none());
        world.set_block(0, 65, 0, source, &blocks);
        assert!(fluid_flow(&world, &blocks, [0.5, 64.95, 0.5]).is_some());

        // A falling stream is pulled downward by a sturdy face at its own height OR
        // the height above it. Ice is specifically excluded by FlowingFluid.
        let falling = blocks
            .state("minecraft:water", &[("level".into(), "8".into())])
            .unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let ice = blocks.state("minecraft:ice", &[]).unwrap();
        world.set_block(0, 64, 0, falling, &blocks);
        world.set_block(-1, 65, 0, stone, &blocks);
        assert!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1] < -0.9);
        world.set_block(-1, 65, 0, ice, &blocks);
        assert_eq!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1], 0.0);
    }

    #[test]
    fn axis_aligned_ray_near_zero_does_not_hang_or_step_orthogonally() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        world.set_block(1, 64, 0, stone, &blocks);
        // Trigger `from_adj` near -0.0 along Z and X with zero delta in X/Y.
        assert!(clip_outline(&world, &blocks, [0.5, -1e-17, 0.5], [0.5, -1e-17, 5.5], false).is_none());
        // Exact integer Y=64.0 axis-aligned segment in X=0 column should not hit stone in X=1.
        assert!(!clips_anything(
            &world,
            &blocks,
            [0.0, 64.0, 0.0],
            [0.0, 64.0, 4.0]
        ));
    }

    #[test]
    fn falling_fluid_wall_checks_the_face_toward_the_fluid() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let falling = blocks
            .state("minecraft:water", &[("level".into(), "8".into())])
            .unwrap();
        let stairs = blocks.state("minecraft:oak_stairs", &[]).unwrap();
        let trapdoor = blocks
            .state(
                "minecraft:oak_trapdoor",
                &[
                    ("open".into(), "true".into()),
                    ("waterlogged".into(), "false".into()),
                ],
            )
            .unwrap();
        let slab = blocks.state("minecraft:oak_slab", &[]).unwrap();
        // Data convention: sturdy bit = Direction 3D data value (DOWN 0 .. EAST 5).
        let stairs_info = blocks.info(stairs);
        assert!(stairs_info.sturdy & (1 << 2) != 0, "stairs stout NORTH");
        assert_eq!(stairs_info.sturdy & (1 << 3), 0, "stairs not stout SOUTH");
        let trapdoor_info = blocks.info(trapdoor);
        assert!(trapdoor_info.sturdy & (1 << 3) != 0, "trapdoor stout SOUTH");
        assert_eq!(trapdoor_info.sturdy & (1 << 2), 0, "trapdoor not stout NORTH");
        assert_eq!(blocks.info(slab).sturdy & 0b111100, 0, "slab has no side faces");

        world.set_block(0, 64, 0, falling, &blocks);
        // South neighbour (z + 1) faces the fluid with its NORTH side, which stairs support.
        world.set_block(0, 64, 1, stairs, &blocks);
        assert!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1] < -0.9);
        // North neighbour (z - 1) faces the fluid with its SOUTH side, which stairs do not.
        world.set_block(0, 64, 1, BlockState::AIR, &blocks);
        world.set_block(0, 64, -1, stairs, &blocks);
        assert_eq!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1], 0.0);
        // Trapdoors support only SOUTH, so only the north neighbour pulls the stream down.
        world.set_block(0, 64, -1, trapdoor, &blocks);
        assert!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1] < -0.9);
        world.set_block(0, 64, -1, BlockState::AIR, &blocks);
        world.set_block(0, 64, 1, trapdoor, &blocks);
        assert_eq!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1], 0.0);
        // A bottom slab has no sturdy side face.
        world.set_block(0, 64, 1, slab, &blocks);
        assert_eq!(fluid_flow(&world, &blocks, [0.5, 64.2, 0.5]).unwrap().0[1], 0.0);
    }

    fn clip_blocks_bruteforce(
        world: &World,
        t: &BlockTable,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Option<([f64; 3], mc_types::BlockPos, u8)> {
        let lo = [from[0].min(to[0]), from[1].min(to[1]), from[2].min(to[2])];
        let hi = [from[0].max(to[0]), from[1].max(to[1]), from[2].max(to[2])];
        let mut best: Option<(f64, mc_types::BlockPos, u8)> = None;
        for x in lo[0].floor() as i32 - 1..=hi[0].floor() as i32 + 1 {
            for y in lo[1].floor() as i32 - 1..=hi[1].floor() as i32 + 1 {
                for z in lo[2].floor() as i32 - 1..=hi[2].floor() as i32 + 1 {
                    let s = world.block(x, y, z);
                    if s == BlockState::AIR {
                        continue;
                    }
                    for b in &t.shapes[t.info(s).collision as usize] {
                        let bb = [
                            x as f64 + b[0],
                            y as f64 + b[1],
                            z as f64 + b[2],
                            x as f64 + b[3],
                            y as f64 + b[4],
                            z as f64 + b[5],
                        ];
                        if let Some((f, face)) = segment_box(from, to, &bb)
                            && best.is_none_or(|(bf, _, _)| f < bf)
                        {
                            best = Some((f, mc_types::BlockPos::new(x, y, z), face));
                        }
                    }
                }
            }
        }
        best.map(|(f, pos, face)| {
            (
                [
                    from[0] + (to[0] - from[0]) * f,
                    from[1] + (to[1] - from[1]) * f,
                    from[2] + (to[2] - from[2]) * f,
                ],
                pos,
                face,
            )
        })
    }

    fn block_boxes_bruteforce(world: &World, t: &BlockTable, area: Aabb) -> Vec<Aabb> {
        let mut out = Vec::new();
        let lo = [
            (area[0] - EPS).floor() as i32 - 1,
            (area[1] - EPS).floor() as i32 - 1,
            (area[2] - EPS).floor() as i32 - 1,
        ];
        let hi = [
            (area[3] + EPS).floor() as i32 + 1,
            (area[4] + EPS).floor() as i32 + 1,
            (area[5] + EPS).floor() as i32 + 1,
        ];
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    let s = world.block(x, y, z);
                    if s == BlockState::AIR {
                        continue;
                    }
                    for b in &t.shapes[t.info(s).collision as usize] {
                        let bb = [
                            x as f64 + b[0],
                            y as f64 + b[1],
                            z as f64 + b[2],
                            x as f64 + b[3],
                            y as f64 + b[4],
                            z as f64 + b[5],
                        ];
                        if intersects(&bb, &area) {
                            out.push(bb);
                        }
                    }
                }
            }
        }
        out
    }

    fn clip_bruteforce(axis: usize, b: &Aabb, boxes: &[Aabb], mut d: f64) -> f64 {
        if d.abs() < EPS {
            return 0.0;
        }
        let (o1, o2) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        for s in boxes {
            let overlap = |k: usize| b[k] < s[k + 3] - EPS && b[k + 3] > s[k] + EPS;
            if !overlap(o1) || !overlap(o2) {
                continue;
            }
            if d > 0.0 && s[axis] >= b[axis + 3] - EPS {
                d = d.min(s[axis] - b[axis + 3]);
            } else if d < 0.0 && s[axis + 3] <= b[axis] + EPS {
                d = d.max(s[axis + 3] - b[axis]);
            }
        }
        if d.abs() < EPS { 0.0 } else { d }
    }

    fn collide_bruteforce(world: &World, t: &BlockTable, bb: Aabb, mv: [f64; 3]) -> [f64; 3] {
        if mv == [0.0; 3] {
            return mv;
        }
        let sweep = [
            bb[0] + mv[0].min(0.0),
            bb[1] + mv[1].min(0.0),
            bb[2] + mv[2].min(0.0),
            bb[3] + mv[0].max(0.0),
            bb[4] + mv[1].max(0.0),
            bb[5] + mv[2].max(0.0),
        ];
        let boxes = block_boxes_bruteforce(world, t, inflate(sweep, EPS, EPS, EPS));
        let mut out = [0.0; 3];
        let mut b = bb;
        let order = if mv[0].abs() < mv[2].abs() {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        };
        for axis in order {
            let d = clip_bruteforce(axis, &b, &boxes, mv[axis]);
            out[axis] = d;
            b = offset(b, axis, d);
        }
        out
    }

    fn mixed_world(blocks: &BlockTable) -> World {
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let states = [
            BlockState::AIR,
            blocks.state("minecraft:stone", &[]).unwrap(),
            blocks.state("minecraft:oak_stairs", &[]).unwrap(),
            blocks.state("minecraft:oak_slab", &[]).unwrap(),
            blocks.state("minecraft:oak_fence", &[]).unwrap(),
            blocks
                .state(
                    "minecraft:oak_trapdoor",
                    &[("waterlogged".into(), "false".into())],
                )
                .unwrap(),
        ];
        for x in 0..5 {
            for y in 64..68 {
                for z in 0..5 {
                    let s = states[((x * 7 + y * 3 + z * 5) as usize) % states.len()];
                    if s != BlockState::AIR {
                        world.set_block(x, y, z, s, blocks);
                    }
                }
            }
        }
        world
    }

    #[test]
    fn clip_blocks_dda_matches_bounding_box_scan_at_boundaries() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let world = mixed_world(&blocks);
        let explicit = [
            ([0.5, 64.5, 0.5], [3.5, 66.5, 3.5]),
            ([1.0, 64.5, 0.5], [1.0, 64.5, 3.5]),
            ([2.0, 66.0, 0.5], [2.0, 64.0, 3.5]),
            ([0.5, 64.5, 0.5], [2.5, 66.5, 2.5]),
            ([0.51, 64.51, 0.51], [2.49, 66.49, 2.49]),
            ([0.5, 64.5, 0.5], [0.5, 64.5, 0.5]),
            ([1.0, 65.0, 1.0], [1.0, 65.0, 1.0]),
            ([0.0, 64.0, 0.0], [0.0, 64.0, 0.0]),
            ([0.5, 64.5, 0.5], [2.0, 64.5, 0.5]),
            ([0.5, 64.5, 0.5], [3.0, 64.5, 0.5]),
            ([2.0, 64.5, 0.5], [3.5, 64.5, 0.5]),
            ([2.0, 64.5, 0.5], [0.5, 64.5, 0.5]),
            ([2.0, 64.5, 0.5], [2.0, 66.0, 0.5]),
        ];
        for (from, to) in explicit {
            assert_eq!(
                clip_blocks(&world, &blocks, from, to),
                clip_blocks_bruteforce(&world, &blocks, from, to),
                "segment {from:?} -> {to:?}"
            );
        }
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..400 {
            let mut endpoint = || {
                let x = (next() % 21) as f64 / 4.0;
                let y = 64.0 + (next() % 13) as f64 / 4.0;
                let z = (next() % 21) as f64 / 4.0;
                [x, y, z]
            };
            let from = endpoint();
            let to = endpoint();
            assert_eq!(
                clip_blocks(&world, &blocks, from, to),
                clip_blocks_bruteforce(&world, &blocks, from, to),
                "random segment {from:?} -> {to:?}"
            );
        }
    }

    #[test]
    fn collide_and_colliding_match_the_allocating_reference() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mixed = mixed_world(&blocks);
        for x in [0.5, 1.2, 2.0, 3.7] {
            for y in [64.0, 65.1, 66.5] {
                for z in [0.5, 1.8, 3.2] {
                    let bb = entity_box([x, y, z], 0.6, 1.8);
                    for mv in [
                        [0.0, 0.0, 0.0],
                        [0.4, -0.7, 0.2],
                        [-1.5, 0.3, 2.2],
                        [0.0, -3.0, 0.0],
                    ] {
                        assert_eq!(
                            collide(&mixed, &blocks, bb, mv),
                            collide_bruteforce(&mixed, &blocks, bb, mv),
                            "bb {bb:?} mv {mv:?}"
                        );
                    }
                    assert_eq!(
                        colliding(&mixed, &blocks, bb),
                        block_boxes_bruteforce(&mixed, &blocks, inflate(bb, -EPS, -EPS, -EPS))
                            .iter()
                            .any(|s| intersects(s, &inflate(bb, -EPS, -EPS, -EPS))),
                        "colliding bb {bb:?}"
                    );
                }
            }
        }
        // Dense sweep with more than the inline buffer's 16 boxes.
        let mut dense = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        for x in 0..8 {
            for y in 64..68 {
                for z in 0..8 {
                    dense.set_block(x, y, z, stone, &blocks);
                }
            }
        }
        let bb = entity_box([0.5, 64.0, 0.5], 0.6, 1.8);
        let mv = [4.0, 0.5, 3.0];
        assert_eq!(
            collide(&dense, &blocks, bb, mv),
            collide_bruteforce(&dense, &blocks, bb, mv)
        );
        assert!(colliding(&dense, &blocks, bb));
    }

    #[test]
    fn in_water_uses_the_deflated_entity_box() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let water = blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        world.set_block(8, 64, 8, water, &blocks);
        let top = 64.0 + blocks.info(water).fluid.unwrap().height as f64;

        // Feet block is air (x = 7), but the deflated box overlaps the water column at x = 8.
        assert!(in_water(&world, &blocks, entity_box([7.9, 64.01, 8.5], 0.6, 1.8)));
        // The surface must reach the deflated box bottom.
        assert!(in_water(
            &world,
            &blocks,
            entity_box([8.5, top - 0.002, 8.5], 0.6, 1.8)
        ));
        assert!(!in_water(&world, &blocks, entity_box([8.5, top, 8.5], 0.6, 1.8)));
        // Entirely above the surface is dry even when the feet block is water.
        assert!(!in_water(&world, &blocks, entity_box([8.5, 64.9, 8.5], 0.6, 1.8)));
    }

    #[test]
    fn powder_snow_collision_shape_depends_on_entity_context() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let powder = blocks.state("minecraft:powder_snow", &[]).unwrap();
        world.set_block(0, 64, 0, powder, &blocks);

        let bb = entity_box([0.5, 65.5, 0.5], 0.6, 1.8);
        // Context-free collision shape is empty (the block table value).
        assert_eq!(collide(&world, &blocks, bb, [0.0, -1.0, 0.0])[1], -1.0);

        // Leather boots on top: `isAbove(Shapes.block(), pos, false)` returns the full block.
        let walking = ShapeContext {
            entity_bottom: 65.5,
            can_walk_on_powder_snow: true,
            ..ShapeContext::default()
        };
        let mv = collide_ctx(&world, &blocks, bb, [0.0, -1.0, 0.0], &walking);
        assert!((mv[1] + 0.5).abs() < 1.0e-12, "walk onto powder snow top: {mv:?}");
        assert!(colliding_ctx(
            &world,
            &blocks,
            entity_box([0.5, 64.5, 0.5], 0.6, 1.8),
            &walking
        ));
        assert!(!colliding_ctx(
            &world,
            &blocks,
            entity_box([0.5, 65.0, 0.5], 0.6, 1.8),
            &walking
        ));

        // Descending (`isDescending()` = sneaking) or no boots: empty collision.
        let sneaking = ShapeContext {
            descending: true,
            ..walking
        };
        assert_eq!(
            collide_ctx(&world, &blocks, bb, [0.0, -1.0, 0.0], &sneaking)[1],
            -1.0
        );
        let no_boots = ShapeContext {
            can_walk_on_powder_snow: false,
            ..walking
        };
        assert_eq!(
            collide_ctx(&world, &blocks, bb, [0.0, -1.0, 0.0], &no_boots)[1],
            -1.0
        );

        // `fallDistance > 2.5` uses the 0.9-high falling shape.
        let falling = ShapeContext {
            fall_distance: 3.0,
            ..ShapeContext::default()
        };
        let mv = collide_ctx(&world, &blocks, bb, [0.0, -1.0, 0.0], &falling);
        let expected = 64.0 + 0.9_f32 as f64 - 65.5;
        assert!((mv[1] - expected).abs() < 1.0e-12, "falling shape: {mv:?}");
    }

    #[test]
    fn powder_snow_entity_inside_uses_the_swept_box() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let mut world = World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
        let powder = blocks.state("minecraft:powder_snow", &[]).unwrap();
        world.set_block(0, 64, 0, powder, &blocks);
        // Moving into the block's volume marks `isInPowderSnow`.
        assert!(inside_powder_snow(
            &world,
            &blocks,
            [0.5, 65.5, 0.5],
            [0.5, 64.5, 0.5],
            0.6,
            1.8
        ));
        // Standing on the top face stays outside (the 1e-7 inflated AABB is max-exclusive).
        assert!(!inside_powder_snow(
            &world,
            &blocks,
            [0.5, 66.0, 0.5],
            [0.5, 65.0, 0.5],
            0.6,
            1.8
        ));
        // Stationary inside.
        assert!(inside_powder_snow(
            &world,
            &blocks,
            [0.5, 64.5, 0.5],
            [0.5, 64.5, 0.5],
            0.6,
            1.8
        ));
    }
}
