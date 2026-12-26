//! Vanilla 1.20.3??.21.11 client movement prediction with transaction-confirmed server velocities.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::PlayerInput;
use meteus_sim::guard::MoveContext;
use meteus_sim::physics::{self, Aabb};
use std::collections::VecDeque;

const STEP_HEIGHT: f64 = 0.6;
const GRAVITY: f64 = 0.08;
const SLOW_FALL_GRAVITY: f64 = 0.01;
const JUMP_IMPULSE: f64 = 0.42_f32 as f64;
const VERTICAL_DRAG: f64 = 0.98_f32 as f64;
const BASE_DRAG: f64 = 0.91_f32 as f64;
const SPRINT_AIR_SPEED: f64 = 0.025999999_f32 as f64;
const WALK_AIR_SPEED: f64 = 0.02;
const GROUND_MAGIC: f64 = 0.21600002_f32 as f64;

#[derive(Clone, Debug)]
pub struct PendingVelocity {
    pub vel: [f64; 3],
    pub transaction: Option<i32>,
    pub confirmed: bool,
}

#[derive(Clone, Debug)]
pub struct PlayerPredictState {
    pub vel: [f64; 3],
    pub initialized: bool,
    pub last_input_flags: Option<u8>,
    pub pending_velocities: VecDeque<PendingVelocity>,
    /// Recent server teleport positions awaiting `AcceptTeleportation`.
    pub pending_teleports: VecDeque<(i32, [f64; 3])>,
    /// `LivingEntity.noJumpDelay`: ticks left before `jumpFromGround` can fire again.
    pub no_jump_delay: i32,
}

impl Default for PlayerPredictState {
    fn default() -> Self {
        Self {
            vel: [0.0; 3],
            initialized: false,
            last_input_flags: None,
            pending_velocities: VecDeque::new(),
            pending_teleports: VecDeque::new(),
            no_jump_delay: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PredictResult {
    pub offset: f64,
    pub used_server_velocity: bool,
    pub missed_knockback: bool,
    pub knockback_offset: f64,
    pub max_slowed_horiz: f64,
}

pub fn queue_velocity(state: &mut PlayerPredictState, vel: [f64; 3], tx: Option<i32>) {
    let confirmed = tx.is_none();
    state.pending_velocities.push_back(PendingVelocity {
        vel,
        transaction: tx,
        confirmed,
    });
    if state.pending_velocities.len() > 64 {
        state.pending_velocities.pop_front();
    }
}

pub fn confirm_transaction(state: &mut PlayerPredictState, tx: i32) {
    for pending in &mut state.pending_velocities {
        if pending.transaction == Some(tx) {
            pending.confirmed = true;
        }
    }
}

#[derive(Clone, Copy)]
struct SurfaceProps {
    friction: f64,
    jump_factor: f64,
    /// `makeStuckInBlock` multiplier queued by `entityInside` on the previous tick.
    stuck: Option<[f64; 3]>,
    climbable: bool,
    scaffolding: bool,
}

fn is_climbable(name: &str) -> bool {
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

/// `BlockTags.CAN_GLIDE_THROUGH`: while fall flying, these are not climbable.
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

/// Reads one property from a canonical `name[k=v,...]` state key.
fn state_prop_value<'a>(key: &'a str, prop: &str) -> Option<&'a str> {
    let start = key.find('[')?;
    let inner = key[start + 1..].strip_suffix(']')?;
    inner.split(',').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == prop).then_some(value)
    })
}

/// `LivingEntity.onClimbable()`: climbable tag, or an open trapdoor directly above a
/// matching-facing ladder.
fn on_climbable_at(ctx: &MoveContext<'_>, pos: [f64; 3], fall_flying: bool) -> bool {
    let bx = pos[0].floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    let state = ctx.world.block(bx, by, bz);
    let name = ctx.blocks.block_of(state).name.as_str();
    if fall_flying && is_can_glide_through(name) {
        return false;
    }
    if is_climbable(name) {
        return true;
    }
    if !name.ends_with("_trapdoor") {
        return false;
    }
    let trapdoor_key = ctx.blocks.state_name(state);
    if state_prop_value(trapdoor_key, "open") != Some("true") {
        return false;
    }
    let below_state = ctx.world.block(bx, by - 1, bz);
    if ctx.blocks.block_of(below_state).name != "minecraft:ladder" {
        return false;
    }
    let below_key = ctx.blocks.state_name(below_state);
    state_prop_value(trapdoor_key, "facing").is_some()
        && state_prop_value(trapdoor_key, "facing") == state_prop_value(below_key, "facing")
}

/// `Entity.makeStuckInBlock` multipliers for blocks the entity stands inside.
fn stuck_multiplier(lo_name: &str, hi_name: &str, has_weaving: bool) -> Option<[f64; 3]> {
    if lo_name == "minecraft:cobweb" || hi_name == "minecraft:cobweb" {
        // `WebBlock.entityInside`: WEAVING replaces the base multiplier.
        if has_weaving {
            Some([0.5_f32 as f64, 0.25_f32 as f64, 0.5_f32 as f64])
        } else {
            Some([0.25_f32 as f64, 0.05_f32 as f64, 0.25_f32 as f64])
        }
    } else if lo_name == "minecraft:sweet_berry_bush" || hi_name == "minecraft:sweet_berry_bush" {
        Some([0.8_f32 as f64, 0.75_f32 as f64, 0.8_f32 as f64])
    } else if lo_name == "minecraft:powder_snow" {
        // `PowderSnowBlock.entityInside`: only applies while the entity's own block is powder snow.
        Some([0.9_f32 as f64, 1.5_f32 as f64, 0.9_f32 as f64])
    } else {
        None
    }
}

/// `Entity.getBlockJumpFactor`: the feet block first, then the block below that affects movement.
fn jump_factor_at(ctx: &MoveContext<'_>, pos: [f64; 3]) -> f64 {
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let here = ctx
        .blocks
        .block_of(ctx.world.block(bx, pos[1].floor() as i32, bz))
        .jump_factor as f64;
    if here == 1.0 {
        ctx.blocks
            .block_of(ctx.world.block(bx, (pos[1] - 0.500001).floor() as i32, bz))
            .jump_factor as f64
    } else {
        here
    }
}

/// `Entity.getBlockSpeedFactor` evaluated after movement (new position).
fn speed_factor_at(ctx: &MoveContext<'_>, pos: [f64; 3]) -> f64 {
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let here_block = ctx
        .blocks
        .block_of(ctx.world.block(bx, pos[1].floor() as i32, bz));
    let here = here_block.speed_factor as f64;
    if here_block.name != "minecraft:water" && here_block.name != "minecraft:bubble_column" && here == 1.0 {
        ctx.blocks
            .block_of(ctx.world.block(bx, (pos[1] - 0.500001).floor() as i32, bz))
            .speed_factor as f64
    } else {
        here
    }
}

fn surface_props(ctx: &MoveContext<'_>) -> SurfaceProps {
    let bx = ctx.from[0].floor() as i32;
    let bz = ctx.from[2].floor() as i32;
    let below_y = (ctx.from[1] - 0.500001).floor() as i32;
    let feet_y = ctx.from[1].floor() as i32;

    let below_state = ctx.world.block(bx, below_y, bz);
    let below_block = ctx.blocks.block_of(below_state);
    let friction = (below_block.friction as f64).clamp(0.01, 0.999);
    let jump_factor = jump_factor_at(ctx, ctx.from);

    let body_lo = ctx.world.block(bx, feet_y, bz);
    let body_hi = ctx.world.block(bx, (ctx.from[1] + 0.5).floor() as i32, bz);
    let lo_name = ctx.blocks.block_of(body_lo).name.as_str();
    let hi_name = ctx.blocks.block_of(body_hi).name.as_str();

    let stuck = stuck_multiplier(lo_name, hi_name, ctx.has_weaving);
    let climbable = on_climbable_at(ctx, ctx.from, ctx.gliding);
    let scaffolding = lo_name == "minecraft:scaffolding";

    SurfaceProps {
        friction,
        jump_factor,
        stuck,
        climbable,
        scaffolding,
    }
}

fn effective_gravity(ctx: &MoveContext<'_>, vel_y: f64) -> f64 {
    if vel_y <= 0.0 && ctx.slow_falling {
        SLOW_FALL_GRAVITY
    } else {
        GRAVITY
    }
}

/// `LivingEntity.getFluidFallingAdjustedMovement`: gravity in 1/16 steps while sinking (sprinting skips it).
fn fluid_falling_adjusted(gravity: f64, is_falling: bool, sprinting: bool, movement: [f64; 3]) -> [f64; 3] {
    if gravity == 0.0 || sprinting {
        return movement;
    }
    let y =
        if is_falling && (movement[1] - 0.005).abs() >= 0.003 && (movement[1] - gravity / 16.0).abs() < 0.003
        {
            -0.003
        } else {
            movement[1] - gravity / 16.0
        };
    [movement[0], y, movement[2]]
}

/// `Entity.getFluidHeight(TagKey)`: highest fluid surface touched by the deflated box.
fn fluid_height(ctx: &MoveContext<'_>, entity_box: Aabb, lava: bool) -> f64 {
    let area = physics::inflate(entity_box, -0.001, -0.001, -0.001);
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
    let mut height = 0.0_f64;
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let Some(fluid) = ctx.blocks.info(ctx.world.block(x, y, z)).fluid else {
                    continue;
                };
                if fluid.lava != lava {
                    continue;
                }
                let stacked = ctx
                    .blocks
                    .info(ctx.world.block(x, y + 1, z))
                    .fluid
                    .is_some_and(|other| other.lava == fluid.lava);
                let top = y as f64 + if stacked { 1.0 } else { fluid.height as f64 };
                if top < area[1] {
                    continue;
                }
                height = height.max(top - area[1]);
            }
        }
    }
    height
}

fn box_contains_liquid(ctx: &MoveContext<'_>, b: Aabb) -> bool {
    let lo = [b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32];
    let hi = [
        b[3].ceil() as i32 - 1,
        b[4].ceil() as i32 - 1,
        b[5].ceil() as i32 - 1,
    ];
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                if ctx.blocks.info(ctx.world.block(x, y, z)).fluid.is_some() {
                    return true;
                }
            }
        }
    }
    false
}

/// `CollisionContext.of(entity)` fields that select context-dependent block collision shapes.
fn shape_context(ctx: &MoveContext<'_>) -> physics::ShapeContext {
    physics::ShapeContext {
        entity_bottom: ctx.from[1],
        descending: ctx.sneaking,
        can_walk_on_powder_snow: ctx.can_walk_on_powder_snow,
        fall_distance: ctx.fall_distance,
    }
}

/// `Entity.isFree`: no collision shapes and no liquid in the shifted box (`jumpOutOfFluid`).
fn is_free(ctx: &MoveContext<'_>, b: Aabb) -> bool {
    let shape = shape_context(ctx);
    !physics::colliding_ctx(ctx.world, ctx.blocks, b, &shape) && !box_contains_liquid(ctx, b)
}

fn shifted_box(b: Aabb, d: [f64; 3]) -> Aabb {
    [
        b[0] + d[0],
        b[1] + d[1],
        b[2] + d[2],
        b[3] + d[0],
        b[4] + d[1],
        b[5] + d[2],
    ]
}

/// `SlimeBlock`/`BedBlock.updateEntityMovementAfterFallOn` bounce factors (players are `LivingEntity`).
fn fall_on_bounce(block: &str) -> Option<f64> {
    if block == "minecraft:slime_block" {
        Some(1.0)
    } else if block.ends_with("_bed") {
        Some(0.66_f32 as f64)
    } else {
        None
    }
}

struct MoveState {
    /// Position delta after `Entity.collide` (including step-up).
    movement: [f64; 3],
    /// `getDeltaMovement()` after `Entity.move` (horizontal zeroing, fall-on, block speed factor).
    entity_delta: [f64; 3],
    horizontal_collision: bool,
    /// `verticalCollisionBelow` from `Entity.move`.
    on_ground: bool,
}

/// `Entity.collide` with the step-up attempt (max 0.6 blocks).
fn collide_step(ctx: &MoveContext<'_>, bb: Aabb, mv: [f64; 3]) -> [f64; 3] {
    let shape = shape_context(ctx);
    let plain = physics::collide_ctx(ctx.world, ctx.blocks, bb, mv, &shape);
    let x_blocked = mv[0] != plain[0];
    let z_blocked = mv[2] != plain[2];
    let on_ground_after = mv[1] < 0.0 && mv[1] != plain[1];
    if !(ctx.was_on_ground || on_ground_after) || !(x_blocked || z_blocked) {
        return plain;
    }

    let ground_shift = if on_ground_after { plain[1] } else { 0.0 };
    let grounded = [
        bb[0],
        bb[1] + ground_shift,
        bb[2],
        bb[3],
        bb[4] + ground_shift,
        bb[5],
    ];
    let up = physics::collide_ctx(ctx.world, ctx.blocks, grounded, [0.0, STEP_HEIGHT, 0.0], &shape);
    let raised = [
        grounded[0],
        grounded[1] + up[1],
        grounded[2],
        grounded[3],
        grounded[4] + up[1],
        grounded[5],
    ];
    let across = physics::collide_ctx(ctx.world, ctx.blocks, raised, [mv[0], 0.0, mv[2]], &shape);
    let shifted = [
        raised[0] + across[0],
        raised[1],
        raised[2] + across[2],
        raised[3] + across[0],
        raised[4],
        raised[5] + across[2],
    ];
    let down = physics::collide_ctx(ctx.world, ctx.blocks, shifted, [0.0, -up[1], 0.0], &shape);
    let step_mv = [across[0], up[1] + down[1] + ground_shift, across[2]];
    let plain_h = plain[0] * plain[0] + plain[2] * plain[2];
    let step_h = step_mv[0] * step_mv[0] + step_mv[2] * step_mv[2];
    if step_h > plain_h { step_mv } else { plain }
}

/// `Entity.move`: stuck multiplier, collide/step, horizontal zeroing, fall-on bounce, speed factor.
fn apply_move(ctx: &MoveContext<'_>, bb: Aabb, delta: [f64; 3], surface: &SurfaceProps) -> MoveState {
    let (applied, mut cur) = match surface.stuck {
        Some(m) => ([delta[0] * m[0], delta[1] * m[1], delta[2] * m[2]], [0.0; 3]),
        None => (delta, delta),
    };
    let movement = collide_step(ctx, bb, applied);
    // `Mth.equal` tolerance for the horizontal collision flags; vertical is exact.
    let eq = 1.0e-5_f32 as f64;
    let x_flag = (applied[0] - movement[0]).abs() >= eq;
    let z_flag = (applied[2] - movement[2]).abs() >= eq;
    let horizontal_collision = x_flag || z_flag;
    if horizontal_collision {
        if x_flag {
            cur[0] = 0.0;
        }
        if z_flag {
            cur[2] = 0.0;
        }
    }
    if applied[1] != movement[1] {
        let next = [
            ctx.from[0] + movement[0],
            ctx.from[1] + movement[1],
            ctx.from[2] + movement[2],
        ];
        let on_block = ctx.blocks.block_of(ctx.world.block(
            next[0].floor() as i32,
            (next[1] - 0.2).floor() as i32,
            next[2].floor() as i32,
        ));
        match fall_on_bounce(on_block.name.as_str()) {
            Some(factor) if !ctx.sneaking => {
                if cur[1] < 0.0 {
                    cur[1] = -cur[1] * factor;
                }
            }
            _ => cur[1] = 0.0,
        }
    }
    let new_pos = [
        ctx.from[0] + movement[0],
        ctx.from[1] + movement[1],
        ctx.from[2] + movement[2],
    ];
    let sf = speed_factor_at(ctx, new_pos);
    cur[0] *= sf;
    cur[2] *= sf;
    MoveState {
        movement,
        entity_delta: cur,
        horizontal_collision,
        on_ground: applied[1] != movement[1] && applied[1] < 0.0,
    }
}

/// Vanilla `Entity.getInputVector` rotated by `yaw` (degrees).
fn input_vector(strafe: f64, forward: f64, speed: f64, yaw: f32) -> [f64; 3] {
    let len_sq = forward * forward + strafe * strafe;
    if len_sq < 1.0E-7 {
        return [0.0; 3];
    }
    let (mut s, mut f) = (strafe, forward);
    if len_sq > 1.0 {
        let inv = 1.0 / len_sq.sqrt();
        s *= inv;
        f *= inv;
    }
    s *= speed;
    f *= speed;
    let rad = (yaw * mc_types::mth::DEG_TO_RAD) as f64;
    let sin = rad.sin();
    let cos = rad.cos();
    [s * cos - f * sin, 0.0, f * cos + s * sin]
}

#[derive(Clone, Copy)]
struct InputChoice {
    /// `LocalPlayer.xxa` / `zza` after `modifyInput` (already scaled; fed to `getInputVector`).
    forward: f64,
    strafe: f64,
    jump: bool,
    sprint: bool,
}

const INPUT_FRICTION: f64 = 0.98_f32 as f64;
const ITEM_USE_SPEED_MULTIPLIER: f64 = 0.2_f32 as f64;
const SNEAKING_SPEED: f64 = 0.3_f32 as f64;

/// `LocalPlayer.modifyInputSpeedForSquareMovement` (1.21.2+).
fn square_movement_input(x: f64, y: f64) -> (f64, f64) {
    let len = (x * x + y * y).sqrt();
    if len <= 0.0 {
        return (x, y);
    }
    let dir_x = x / len;
    let dir_y = y / len;
    let ax = dir_x.abs();
    let ay = dir_y.abs();
    let tan = if ay > ax { ax / ay } else { ay / ax };
    let distance_to_unit_square = (1.0 + tan * tan).sqrt();
    let modified_length = (len * distance_to_unit_square).min(1.0);
    (dir_x * modified_length, dir_y * modified_length)
}

/// `LocalPlayer.modifyInput`: 0.98 input friction, item-use factor, sneaking factor, and
/// on 1.21.2+ the square-movement normalization (in that order).
fn modify_input(
    strafe: f64,
    forward: f64,
    base: f64,
    using_item: bool,
    sneaking: bool,
    square_movement: bool,
) -> (f64, f64) {
    if strafe * strafe + forward * forward == 0.0 {
        return (0.0, 0.0);
    }
    let mut x = strafe * base;
    let mut y = forward * base;
    if using_item {
        x *= ITEM_USE_SPEED_MULTIPLIER;
        y *= ITEM_USE_SPEED_MULTIPLIER;
    }
    if sneaking {
        x *= SNEAKING_SPEED;
        y *= SNEAKING_SPEED;
    }
    if square_movement {
        square_movement_input(x, y)
    } else {
        (x, y)
    }
}

fn build_input_choices(
    state: &PlayerPredictState,
    ctx: &MoveContext<'_>,
    surface: &SurfaceProps,
) -> Vec<InputChoice> {
    let can_sprint = !ctx.using_item && !ctx.sneaking;

    if ctx.version >= ProtocolVersion::V768
        && let Some(flags) = state.last_input_flags
    {
        let raw_f = ((flags & 1 != 0) as i32 - (flags & 2 != 0) as i32) as f64;
        let raw_s = ((flags & 4 != 0) as i32 - (flags & 8 != 0) as i32) as f64;
        let jumping = flags & 16 != 0;
        let want_sprint = ((flags & PlayerInput::SPRINT != 0) || ctx.sprinting) && can_sprint && raw_f > 0.0;
        let jumps: &[bool] = if surface.climbable && (raw_f != 0.0 || raw_s != 0.0) {
            if jumping { &[true, false] } else { &[false, true] }
        } else if jumping {
            &[true]
        } else {
            &[false]
        };
        let sprints: &[bool] = if want_sprint { &[true, false] } else { &[false] };

        let mut out = Vec::with_capacity(10);
        for &jump in jumps {
            for &sprint in sprints {
                for base in [INPUT_FRICTION, 1.0] {
                    let (strafe, forward) =
                        modify_input(raw_s, raw_f, base, ctx.using_item, ctx.sneaking, true);
                    out.push(InputChoice {
                        forward,
                        strafe,
                        jump,
                        sprint,
                    });
                }
            }
        }
        // Neutral fallback in case `PlayerInput` arrived a tick adjacent to `MovePlayer`.
        out.push(InputChoice {
            forward: 0.0,
            strafe: 0.0,
            jump: false,
            sprint: false,
        });
        return out;
    }

    let can_jump = ctx.was_on_ground || ctx.in_water || ctx.in_lava || surface.climbable;
    let mut out = Vec::with_capacity(32);
    let sprints: &[bool] = if can_sprint && ctx.sprinting {
        &[true, false]
    } else {
        &[false]
    };
    let jumps: &[bool] = if can_jump { &[false, true] } else { &[false] };

    for &f_dir in &[-1.0_f64, 0.0, 1.0] {
        for &s_dir in &[-1.0_f64, 0.0, 1.0] {
            for &jump in jumps {
                for &sprint in sprints {
                    if sprint && f_dir <= 0.0 {
                        continue;
                    }
                    let bases: &[f64] = if f_dir != 0.0 || s_dir != 0.0 {
                        &[INPUT_FRICTION, 1.0]
                    } else {
                        &[1.0]
                    };
                    for &base in bases {
                        let (strafe, forward) =
                            modify_input(s_dir, f_dir, base, ctx.using_item, ctx.sneaking, false);
                        out.push(InputChoice {
                            forward,
                            strafe,
                            jump,
                            sprint,
                        });
                    }
                }
            }
        }
    }
    out
}

/// `HoneyBlock.entityInside` after `LivingEntity.travel`: sliding down the outside of a
/// honey block throttles vertical speed and scales horizontal speed on fast falls.
fn apply_honey_slide(ctx: &MoveContext<'_>, to: [f64; 3], mut vel: [f64; 3], on_ground: bool) -> [f64; 3] {
    if on_ground {
        return vel;
    }
    let from_bb = physics::entity_box(ctx.from, 0.6, ctx.height);
    let to_bb = physics::entity_box(to, 0.6, ctx.height);
    let sweep = [
        from_bb[0].min(to_bb[0]),
        from_bb[1].min(to_bb[1]),
        from_bb[2].min(to_bb[2]),
        from_bb[3].max(to_bb[3]),
        from_bb[4].max(to_bb[4]),
        from_bb[5].max(to_bb[5]),
    ];
    let lo = [
        (sweep[0] + 1.0e-5).floor() as i32,
        (sweep[1] + 1.0e-5).floor() as i32,
        (sweep[2] + 1.0e-5).floor() as i32,
    ];
    let hi = [
        (sweep[3] - 1.0e-5).ceil() as i32 - 1,
        (sweep[4] - 1.0e-5).ceil() as i32 - 1,
        (sweep[5] - 1.0e-5).ceil() as i32 - 1,
    ];
    let overlap_distance = 0.4375 + 0.6 / 2.0;
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let state = ctx.world.block(x, y, z);
                if ctx.blocks.block_of(state).name != "minecraft:honey_block" {
                    continue;
                }
                if to[1] > y as f64 + 0.9375 - 1.0e-7 {
                    continue;
                }
                let dx = ((x as f64 + 0.5) - to[0]).abs();
                let dz = ((z as f64 + 0.5) - to[2]).abs();
                if !(dx + 1.0e-7 > overlap_distance || dz + 1.0e-7 > overlap_distance) {
                    continue;
                }
                let old_dy = vel[1] / (0.98_f32 as f64) + 0.08;
                if old_dy >= -0.08 {
                    continue;
                }
                if old_dy < -0.13 {
                    let factor = -0.05 / old_dy;
                    vel[0] *= factor;
                    vel[2] *= factor;
                }
                vel[1] = (-0.05 - 0.08) * (0.98_f32 as f64);
            }
        }
    }
    vel
}

fn simulate_candidate(
    ctx: &MoveContext<'_>,
    surface: &SurfaceProps,
    base_vel: [f64; 3],
    choice: InputChoice,
    no_jump_delay: i32,
) -> ([f64; 3], [f64; 3], i32) {
    let mut v = base_vel;
    // `LivingEntity.aiStep`: players zero both horizontal axes by combined horizontal speed.
    if v[0] * v[0] + v[2] * v[2] < 9.0E-6 {
        v[0] = 0.0;
        v[2] = 0.0;
    }
    if v[1].abs() < 0.003 {
        v[1] = 0.0;
    }

    // `LivingEntity.aiStep`: decrement the jump cooldown before consuming input.
    let mut jump_delay = if no_jump_delay > 0 { no_jump_delay - 1 } else { 0 };
    let (f, s) = (choice.forward, choice.strafe);

    let bb = physics::entity_box(ctx.from, 0.6, ctx.height);
    let threshold = if ctx.eye_height < 0.4 { 0.0 } else { 0.4 };

    // `LivingEntity.aiStep` jump handling (`jumpFromGround` / `jumpInLiquid`).
    if choice.jump {
        let water_h = fluid_height(ctx, bb, false);
        let lava_h = fluid_height(ctx, bb, true);
        let jump_fluid_h = if ctx.in_lava { lava_h } else { water_h };
        let in_water_and_h = ctx.in_water && water_h > 0.0;
        if !in_water_and_h || (ctx.was_on_ground && jump_fluid_h <= threshold) {
            if !ctx.in_lava || (ctx.was_on_ground && jump_fluid_h <= threshold) {
                if (ctx.was_on_ground || (in_water_and_h && jump_fluid_h <= threshold)) && jump_delay == 0 {
                    let jump_boost = ctx.jump_boost_amp.map(|a| 0.1 * (a as f64 + 1.0)).unwrap_or(0.0);
                    let jump_power = JUMP_IMPULSE * surface.jump_factor + jump_boost;
                    if jump_power > 1.0E-5 {
                        v[1] = v[1].max(jump_power);
                        if choice.sprint {
                            let rad = (ctx.yaw * mc_types::mth::DEG_TO_RAD) as f64;
                            v[0] -= rad.sin() * 0.2_f32 as f64;
                            v[2] += rad.cos() * 0.2_f32 as f64;
                        }
                    }
                    jump_delay = 10;
                }
            } else {
                v[1] += 0.04_f32 as f64;
            }
        } else {
            v[1] += 0.04_f32 as f64;
        }
    } else {
        jump_delay = 0;
    }

    // `LivingEntity.travel` -> `travelInFluid`.
    if ctx.in_water || ctx.in_lava {
        let is_falling = v[1] <= 0.0;
        let base_gravity = effective_gravity(ctx, v[1]);
        // `LivingEntity.travelInWater`: `slowDown`, `speed`, Depth Strider efficiency and
        // DOLPHINS_GRACE are all float arithmetic.
        let mut slow_down = if choice.sprint { 0.9_f32 } else { 0.8_f32 };
        let mut input_speed = 0.02_f32;
        if ctx.in_water {
            let mut water_walker = ctx.water_movement_efficiency as f32;
            if !ctx.was_on_ground {
                water_walker *= 0.5_f32;
            }
            if water_walker > 0.0_f32 {
                slow_down += (0.54600006_f32 - slow_down) * water_walker;
                input_speed += (ctx.move_speed as f32 - input_speed) * water_walker;
            }
            if ctx.dolphins_grace {
                slow_down = 0.96_f32;
            }
        }
        let mut delta = v;
        let add = input_vector(s, f, input_speed as f64, ctx.yaw);
        delta[0] += add[0];
        delta[2] += add[2];

        let st = apply_move(ctx, bb, delta, surface);
        let pos = [
            ctx.from[0] + st.movement[0],
            ctx.from[1] + st.movement[1],
            ctx.from[2] + st.movement[2],
        ];
        let mut movement = if ctx.in_water {
            let mut ladder = st.entity_delta;
            if st.horizontal_collision && on_climbable_at(ctx, pos, ctx.gliding) {
                ladder[1] = 0.2;
            }
            let scaled = [
                ladder[0] * (slow_down as f64),
                ladder[1] * (0.8_f32 as f64),
                ladder[2] * (slow_down as f64),
            ];
            fluid_falling_adjusted(base_gravity, is_falling, choice.sprint, scaled)
        } else {
            let mut m = if fluid_height(ctx, bb, true) <= threshold {
                let scaled = [
                    st.entity_delta[0] * 0.5,
                    st.entity_delta[1] * 0.8,
                    st.entity_delta[2] * 0.5,
                ];
                fluid_falling_adjusted(base_gravity, is_falling, choice.sprint, scaled)
            } else {
                [
                    st.entity_delta[0] * 0.5,
                    st.entity_delta[1] * 0.5,
                    st.entity_delta[2] * 0.5,
                ]
            };
            if base_gravity != 0.0 {
                m[1] -= base_gravity / 4.0;
            }
            m
        };
        // `LivingEntity.jumpOutOfFluid` (climbing out at the shoreline).
        if st.horizontal_collision {
            let new_bb = physics::entity_box(pos, 0.6, ctx.height);
            let free_box = shifted_box(
                new_bb,
                [movement[0], movement[1] + 0.6 - st.movement[1], movement[2]],
            );
            if is_free(ctx, free_box) {
                movement[1] = 0.3;
            }
        }
        movement = apply_honey_slide(ctx, pos, movement, st.on_ground);
        return (pos, movement, jump_delay);
    }

    // `LivingEntity.travelFallFlying` (falls back to `travelInAir` on climbable blocks).
    if ctx.gliding && !surface.climbable {
        let gravity = effective_gravity(ctx, v[1]);
        let gv = physics::gliding_velocity(v, ctx.yaw, ctx.pitch, gravity);
        let st = apply_move(ctx, bb, gv, surface);
        let pos = [
            ctx.from[0] + st.movement[0],
            ctx.from[1] + st.movement[1],
            ctx.from[2] + st.movement[2],
        ];
        let vel = apply_honey_slide(ctx, pos, st.entity_delta, st.on_ground);
        return (pos, vel, jump_delay);
    }

    // `LivingEntity.travelInAir`.
    let slip = if ctx.was_on_ground { surface.friction } else { 1.0 };
    let speed = if ctx.was_on_ground {
        let move_speed = ctx.move_speed * if choice.sprint { 1.3 } else { 1.0 };
        move_speed * (GROUND_MAGIC / (slip * slip * slip))
    } else if choice.sprint {
        SPRINT_AIR_SPEED
    } else {
        WALK_AIR_SPEED
    };
    let add = input_vector(s, f, speed, ctx.yaw);
    v[0] += add[0];
    v[2] += add[2];

    if surface.climbable {
        v[0] = v[0].clamp(-0.15, 0.15);
        v[2] = v[2].clamp(-0.15, 0.15);
        v[1] = v[1].max(-0.15);
        if v[1] < 0.0 && !surface.scaffolding && ctx.sneaking {
            v[1] = 0.0;
        }
    }

    let st = apply_move(ctx, bb, v, surface);
    let next_pos = [
        ctx.from[0] + st.movement[0],
        ctx.from[1] + st.movement[1],
        ctx.from[2] + st.movement[2],
    ];
    let mut movement = st.entity_delta;
    // The post-move `onClimbable()` in `handleRelativeFrictionAndCalculateMovement`
    // queries the block state at the new position; leather boots also get the powder
    // snow lift while `wasInPowderSnow`.
    if (st.horizontal_collision || choice.jump)
        && (on_climbable_at(ctx, next_pos, ctx.gliding)
            || (ctx.was_in_powder_snow && ctx.can_walk_on_powder_snow))
    {
        // Only the returned movement is lifted; the entity's delta movement is unchanged.
        movement[1] = 0.2;
    }

    let movement_y = if let Some(amp) = ctx.levitation_amp {
        movement[1] + (0.05 * (amp as f64 + 1.0) - movement[1]) * 0.2
    } else {
        movement[1] - effective_gravity(ctx, st.entity_delta[1])
    };
    let friction = slip * BASE_DRAG;
    let next_vel = [
        movement[0] * friction,
        movement_y * VERTICAL_DRAG,
        movement[2] * friction,
    ];
    let next_vel = apply_honey_slide(ctx, next_pos, next_vel, st.on_ground);
    (next_pos, next_vel, jump_delay)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

pub fn predict_step(state: &mut PlayerPredictState, ctx: &MoveContext<'_>) -> PredictResult {
    // Creative flight / spectator movement / Riptide spin are allowed directly.
    if ctx.flying || ctx.game_mode == 3 || ctx.spin_ticks > 0 {
        let delta = [
            ctx.to[0] - ctx.from[0],
            ctx.to[1] - ctx.from[1],
            ctx.to[2] - ctx.from[2],
        ];
        state.vel = delta;
        state.initialized = true;
        return PredictResult {
            offset: 0.0,
            used_server_velocity: false,
            missed_knockback: false,
            knockback_offset: 0.0,
            max_slowed_horiz: f64::INFINITY,
        };
    }

    if !state.initialized {
        state.initialized = true;
        if ctx.was_on_ground {
            state.vel = [0.0, -0.0784, 0.0];
        }
    }

    let surface = surface_props(ctx);
    let choices = build_input_choices(state, ctx, &surface);

    // Build baseline (non-server-velocity) candidates first so we can check missed knockback.
    let mut base_candidates = vec![state.vel];
    if ctx.was_on_ground && state.vel[1].abs() < 1.0E-6 {
        base_candidates.push([state.vel[0], -0.0784, state.vel[2]]);
    }

    let mut best_base_off = f64::MAX;
    let mut best_base_vel = state.vel;
    let mut best_base_delay = state.no_jump_delay;
    let mut max_slowed_horiz = 0.0_f64;

    for &bv in &base_candidates {
        for &c in &choices {
            let (pred_pos, pred_vel, pred_delay) =
                simulate_candidate(ctx, &surface, bv, c, state.no_jump_delay);
            if ctx.using_item {
                let h = ((pred_pos[0] - ctx.from[0]).powi(2) + (pred_pos[2] - ctx.from[2]).powi(2)).sqrt();
                max_slowed_horiz = max_slowed_horiz.max(h);
            }
            let off = dist(pred_pos, ctx.to);
            if off < best_base_off {
                best_base_off = off;
                best_base_vel = pred_vel;
                best_base_delay = pred_delay;
            }
        }
    }

    // Also test confirmed server-granted velocities (knockback, launchpads, explosions, etc.).
    let confirmed_indices: Vec<usize> = state
        .pending_velocities
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| p.confirmed.then_some(idx))
        .collect();

    let mut best_off = best_base_off;
    let mut best_vel = best_base_vel;
    let mut best_delay = best_base_delay;
    let mut used_server_idx: Option<usize> = None;

    for &idx in &confirmed_indices {
        let sv = state.pending_velocities[idx].vel;
        for &c in &choices {
            let (pred_pos, pred_vel, pred_delay) =
                simulate_candidate(ctx, &surface, sv, c, state.no_jump_delay);
            let off = dist(pred_pos, ctx.to);
            if off < best_off {
                best_off = off;
                best_vel = pred_vel;
                best_delay = pred_delay;
                used_server_idx = Some(idx);
            }
        }
    }

    // If any confirmed server velocity existed but client tracked non-KB instead (or vice versa):
    let mut missed_knockback = false;
    let mut knockback_offset = 0.0;
    if let Some(first_idx) = confirmed_indices.first().copied() {
        let sv = state.pending_velocities[first_idx].vel;
        let kb_mag = (sv[0] * sv[0] + sv[1] * sv[1] + sv[2] * sv[2]).sqrt();
        // Compare best prediction WITH that confirmed server velocity vs what the client actually sent.
        let mut best_kb_only = f64::MAX;
        let mut kb_blocked = false;
        for &c in &choices {
            let (pred_pos, _, _) = simulate_candidate(ctx, &surface, sv, c, state.no_jump_delay);
            let moved = dist(pred_pos, ctx.from);
            if moved + 0.05 < kb_mag * 0.5 {
                kb_blocked = true;
            }
            best_kb_only = best_kb_only.min(dist(pred_pos, ctx.to));
        }
        if used_server_idx.is_none()
            && kb_mag > 0.05
            && !kb_blocked
            && best_kb_only > 0.05
            && best_base_off < best_kb_only
        {
            missed_knockback = true;
            knockback_offset = best_kb_only;
            // Consume the ignored confirmed velocity so it doesn't stick forever.
            state.pending_velocities.remove(first_idx);
        } else if used_server_idx.is_none()
            && (kb_mag <= 0.05 || (kb_blocked && best_kb_only <= best_base_off + 1.0E-4))
        {
            // Negligible or wall/ceiling-blocked velocity matched base motion; consume it.
            state.pending_velocities.remove(first_idx);
        } else if let Some(used_idx) = used_server_idx {
            // Consume this and any older confirmed velocities now that client applied it.
            // Confirmed duplicates of the same velocity are consumed too: the client applies
            // an identical value once, so a leftover copy would flag the next neutral move.
            let used_vel = state.pending_velocities[used_idx].vel;
            let mut to_remove = vec![used_idx];
            for &idx in &confirmed_indices {
                if idx < used_idx || state.pending_velocities[idx].vel == used_vel {
                    to_remove.push(idx);
                }
            }
            to_remove.sort_unstable();
            to_remove.dedup();
            for idx in to_remove.into_iter().rev() {
                state.pending_velocities.remove(idx);
            }
        }
    }

    state.vel = best_vel;
    state.no_jump_delay = best_delay;

    PredictResult {
        offset: best_off,
        used_server_velocity: used_server_idx.is_some(),
        missed_knockback,
        knockback_offset,
        max_slowed_horiz,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_data::blocks::BlockTable;
    use mc_world::chunk::{Dimension, World};
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use uuid::Uuid;

    fn table() -> &'static BlockTable {
        static TABLE: OnceLock<BlockTable> = OnceLock::new();
        TABLE.get_or_init(|| {
            let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
            BlockTable::load(&data).expect("block table")
        })
    }

    fn flat_world() -> World {
        let b = table();
        let stone = b.state("minecraft:stone", &[]).unwrap();
        let mut w = World::new(Dimension::OVERWORLD, 0);
        for x in -8..=8 {
            for z in -8..=8 {
                w.set_block(x, 63, z, stone, b);
            }
        }
        w
    }

    fn make_ctx<'a>(world: &'a World, from: [f64; 3], to: [f64; 3], was_on_ground: bool) -> MoveContext<'a> {
        MoveContext {
            player: Uuid::nil(),
            version: ProtocolVersion::LATEST,
            from,
            to,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            was_on_ground,
            sprinting: false,
            sneaking: false,
            flying: false,
            may_fly: false,
            gliding: false,
            game_mode: 0,
            using_item: false,
            move_speed: 0.1,
            jump_boost_amp: None,
            speed_amp: None,
            slowness_amp: None,
            slow_falling: false,
            levitation_amp: None,
            spin_ticks: 0,
            in_water: false,
            in_lava: false,
            dolphins_grace: false,
            water_movement_efficiency: 0.0,
            has_weaving: false,
            can_walk_on_powder_snow: false,
            was_in_powder_snow: false,
            fall_distance: 0.0,
            eye_height: 1.62,
            height: 1.8,
            world,
            blocks: table(),
            now_nanos: 0,
        }
    }

    fn state(vel: [f64; 3], flags: u8) -> PlayerPredictState {
        PlayerPredictState {
            vel,
            initialized: true,
            last_input_flags: Some(flags),
            ..Default::default()
        }
    }

    #[test]
    fn water_travel_matches_vanilla_float_gravity() {
        let b = table();
        let mut w = flat_world();
        let water = b
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for x in 0..=3 {
            for z in 0..=3 {
                w.set_block(x, 64, z, water, b);
            }
        }
        let from = [1.5, 64.0, 1.5];
        // `LocalPlayer.modifyInput` scales raw input by the float constant 0.98F and
        // `travelInWater` adds the float constant `speed = 0.02F`.
        let input = INPUT_FRICTION * (0.02_f32 as f64);
        let to = [1.5, 64.0, 1.5 + input];
        let mut st = state([0.0; 3], 1);
        let mut c = make_ctx(&w, from, to, false);
        c.in_water = true;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] + 0.005).abs() < 1.0e-12,
            "water sinking is gravity/16, got {:?}",
            st.vel
        );
        assert!(
            (st.vel[2] - input * (0.8_f32 as f64)).abs() < 1.0e-12,
            "water drag 0.8, got {:?}",
            st.vel
        );

        // Sprinting uses slowDown 0.9, keeps the 0.02 input speed and skips the fluid falling adjustment.
        let mut st2 = state([0.0; 3], 1 | PlayerInput::SPRINT);
        let mut c2 = make_ctx(&w, from, to, false);
        c2.in_water = true;
        c2.sprinting = true;
        let r2 = predict_step(&mut st2, &c2);
        assert!(r2.offset < 1.0e-12, "offset {} vel {:?}", r2.offset, st2.vel);
        assert_eq!(st2.vel[1], 0.0, "sprinting skips the sinking adjustment");
        assert!(
            (st2.vel[2] - input * (0.9_f32 as f64)).abs() < 1.0e-12,
            "sprint water drag 0.9, got {:?}",
            st2.vel
        );
    }

    #[test]
    fn lava_travel_distinguishes_shallow_and_deep_fluid_height() {
        let b = table();
        let mut w = flat_world();
        let lava = b
            .state("minecraft:lava", &[("level".into(), "0".into())])
            .unwrap();
        w.set_block(0, 64, 0, lava, b);

        // Feet inside the shallow top part of the source block (height ~0.39 <= 0.4):
        // y movement is scaled by 0.8, then gravity/16 and gravity/4 are subtracted.
        let shallow_from = [0.5, 64.6, 0.5];
        let mut st = state([0.0; 3], 0);
        let mut c = make_ctx(&w, shallow_from, shallow_from, false);
        c.in_lava = true;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] + GRAVITY / 16.0 + GRAVITY / 4.0).abs() < 1.0e-12,
            "shallow lava vel {:?}",
            st.vel
        );

        // Standing in the lower part of the block (height > 0.4): deep lava scales by 0.5
        // without the 1/16 sinking adjustment, then subtracts gravity/4.
        let deep_from = [0.5, 64.0, 0.5];
        let mut st2 = state([0.0; 3], 0);
        let mut c2 = make_ctx(&w, deep_from, deep_from, true);
        c2.in_lava = true;
        let r2 = predict_step(&mut st2, &c2);
        assert!(r2.offset < 1.0e-12, "offset {} vel {:?}", r2.offset, st2.vel);
        assert!(
            (st2.vel[1] + GRAVITY / 4.0).abs() < 1.0e-12,
            "deep lava vel {:?}",
            st2.vel
        );
    }

    #[test]
    fn step_up_movement_zeroes_vertical_velocity() {
        let b = table();
        let mut w = flat_world();
        let slab = b.state("minecraft:oak_slab", &[]).unwrap();
        w.set_block(1, 64, 0, slab, b);
        let from = [0.5, 64.0, 0.5];
        let c = make_ctx(&w, from, [1.0, 64.5, 0.5], true);
        let surface = surface_props(&c);
        let bb = physics::entity_box(from, 0.6, 1.8);
        let st = apply_move(&c, bb, [0.4, -0.0784, 0.0], &surface);
        assert!((st.movement[0] - 0.4).abs() < 1.0e-12, "{:?}", st.movement);
        assert!(
            (st.movement[1] - 0.5).abs() < 1.0e-12,
            "stepped onto slab: {:?}",
            st.movement
        );
        assert_eq!(
            st.entity_delta,
            [0.4, 0.0, 0.0],
            "updateEntityMovementAfterFallOn zeroes the vertical velocity after a step-up"
        );
    }

    #[test]
    fn landing_on_slime_block_bounces_and_sneak_suppresses_it() {
        let b = table();
        let mut w = flat_world();
        let slime = b.state("minecraft:slime_block", &[]).unwrap();
        w.set_block(0, 63, 0, slime, b);
        let from = [0.5, 64.5, 0.5];
        let c = make_ctx(&w, from, [0.5, 64.0, 0.5], false);
        let surface = surface_props(&c);
        let bb = physics::entity_box(from, 0.6, 1.8);
        // Moving -0.6 from 64.5 collides with the slime top at 64.0 and clips to -0.5.
        let st = apply_move(&c, bb, [0.0, -0.6, 0.0], &surface);
        assert!((st.movement[1] + 0.5).abs() < 1.0e-12, "{:?}", st.movement);
        assert!(
            (st.entity_delta[1] - 0.6).abs() < 1.0e-12,
            "slime bounce: {:?}",
            st.entity_delta
        );

        let mut sneaking = make_ctx(&w, from, [0.5, 64.0, 0.5], false);
        sneaking.sneaking = true;
        let surface2 = surface_props(&sneaking);
        let st2 = apply_move(&sneaking, bb, [0.0, -0.6, 0.0], &surface2);
        assert_eq!(st2.entity_delta[1], 0.0, "sneaking suppresses the bounce");
    }

    #[test]
    fn block_factors_use_feet_then_below_lookup() {
        let b = table();
        let mut w = flat_world();
        let honey = b.state("minecraft:honey_block", &[]).unwrap();
        let slab = b.state("minecraft:oak_slab", &[]).unwrap();
        w.set_block(1, 63, 0, honey, b);
        w.set_block(1, 64, 0, slab, b);
        let from = [1.5, 64.5, 0.5];
        let c = make_ctx(&w, from, from, true);
        assert_eq!(jump_factor_at(&c, from), 0.5_f32 as f64);
        assert_eq!(speed_factor_at(&c, from), 0.4_f32 as f64);

        let jump = 0.42_f32 as f64 * 0.5;
        let to = [from[0], from[1] + jump, from[2]];
        let mut st = state([0.0, -0.0784, 0.0], 16);
        let cj = make_ctx(&w, from, to, true);
        let r = predict_step(&mut st, &cj);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        let expect_vy = (jump - GRAVITY) * VERTICAL_DRAG;
        assert!(
            (st.vel[1] - expect_vy).abs() < 1.0e-12,
            "vel {:?} expect_vy {expect_vy}",
            st.vel
        );
    }

    #[test]
    fn player_horizontal_snap_uses_combined_speed() {
        let w = flat_world();
        let from = [0.5, 65.0, 0.5];
        let mut st = state([0.0025, 0.0, 0.0025], 0);
        let to = [from[0] + 0.0025, from[1], from[2] + 0.0025];
        let c = make_ctx(&w, from, to, false);
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);

        let mut st2 = state([0.002, 0.0, 0.002], 0);
        let c2 = make_ctx(&w, from, from, false);
        let r2 = predict_step(&mut st2, &c2);
        assert!(r2.offset < 1.0e-12, "offset {} vel {:?}", r2.offset, st2.vel);
        assert_eq!(st2.vel[0], 0.0);
        assert_eq!(st2.vel[2], 0.0);
    }

    #[test]
    fn climbable_tag_scaffolding_sneak_and_cobweb_stuck() {
        assert!(is_climbable("minecraft:weeping_vines_plant"));
        assert!(is_climbable("minecraft:twisting_vines_plant"));
        assert!(is_climbable("minecraft:cave_vines_plant"));
        assert!(!is_climbable("minecraft:stone"));

        let b = table();
        let mut w = flat_world();
        let scaffold = b.state("minecraft:scaffolding", &[]).unwrap();
        w.set_block(8, 65, 8, scaffold, b);
        let scaf_ctx = make_ctx(&w, [8.5, 65.0, 8.5], [8.5, 65.0, 8.5], false);
        let scaf = surface_props(&scaf_ctx);
        assert!(scaf.climbable && scaf.scaffolding);
        // Sneaking on scaffolding does not stop descent; on other climbables it does.
        let mut st_scaf = state([0.0, -0.1, 0.0], 0);
        let mut c_scaf = make_ctx(&w, [8.5, 65.0, 8.5], [8.5, 64.9, 8.5], false);
        c_scaf.sneaking = true;
        let r_scaf = predict_step(&mut st_scaf, &c_scaf);
        assert!(
            r_scaf.offset < 1.0e-12,
            "scaffolding descent offset {}",
            r_scaf.offset
        );

        let vine = b.state("minecraft:vine", &[]).unwrap();
        w.set_block(4, 65, 0, vine, b);
        let mut st_vine = state([0.0, -0.1, 0.0], 0);
        let mut c_vine = make_ctx(&w, [4.5, 65.0, 0.5], [4.5, 65.0, 0.5], false);
        c_vine.sneaking = true;
        let r_vine = predict_step(&mut st_vine, &c_vine);
        assert!(r_vine.offset < 1.0e-12, "sneaking vine offset {}", r_vine.offset);

        // Cobweb: the stored movement is scaled, but the velocity is reset and only gravity
        // remains for the next tick.
        let web = b.state("minecraft:cobweb", &[]).unwrap();
        w.set_block(0, 64, 0, web, b);
        let slip = 0.6_f32 as f64;
        let speed = 0.1 * (GROUND_MAGIC / (slip * slip * slip));
        let from = [0.5, 64.0, 0.5];
        let to = [0.5, 64.0, 0.5 + INPUT_FRICTION * speed * 0.25];
        let mut st_web = state([0.0, -0.0784, 0.0], 1);
        let c_web = make_ctx(&w, from, to, true);
        let r_web = predict_step(&mut st_web, &c_web);
        assert!(
            r_web.offset < 1.0e-12,
            "cobweb offset {} vel {:?}",
            r_web.offset,
            st_web.vel
        );
        assert!(
            st_web.vel[2].abs() < 1.0e-12,
            "cobweb zeroes velocity: {:?}",
            st_web.vel
        );
        assert!(
            (st_web.vel[1] + GRAVITY * VERTICAL_DRAG).abs() < 1.0e-12,
            "vel {:?}",
            st_web.vel
        );
    }

    #[test]
    fn gliding_uses_effective_gravity() {
        let w = flat_world();
        let from = [0.5, 70.0, 0.5];
        let v0 = [0.0, -0.1, 0.0];
        let expected = physics::gliding_velocity(v0, 0.0, 0.0, SLOW_FALL_GRAVITY);
        let to = [
            from[0] + expected[0],
            from[1] + expected[1],
            from[2] + expected[2],
        ];
        let mut st = state(v0, 0);
        let mut c = make_ctx(&w, from, to, false);
        c.gliding = true;
        c.slow_falling = true;
        let r = predict_step(&mut st, &c);
        assert!(
            r.offset < 1.0e-12,
            "offset {} expected {:?} vel {:?}",
            r.offset,
            expected,
            st.vel
        );
        assert!(
            (st.vel[1] - expected[1]).abs() < 1.0e-12,
            "vel {:?} expected {:?}",
            st.vel,
            expected
        );
    }

    #[test]
    fn modify_input_square_movement_matches_local_player() {
        // Diagonal raw input (0.98, 0.98): length 0.98 * sqrt(2) > 1 clamps to the
        // unit-square edge in the diagonal direction.
        let (x, y) = modify_input(1.0, 1.0, INPUT_FRICTION, false, false, true);
        let diag = std::f64::consts::FRAC_1_SQRT_2;
        assert!((x - diag).abs() < 1.0e-12, "x {x}");
        assert!((y - diag).abs() < 1.0e-12, "y {y}");

        // Single axis stays at 0.98; square movement only rescales diagonals.
        let (x, y) = modify_input(0.0, 1.0, INPUT_FRICTION, false, false, true);
        assert_eq!(x, 0.0);
        assert_eq!(y, 0.98_f32 as f64);

        // Sneaking diagonal: each axis 0.98 * 0.3 = 0.294, length 0.294 * sqrt(2).
        // distanceToUnitSquare = sqrt(2), modifiedLength = 0.588, per-axis 0.41578.
        let sneak = 0.98_f32 as f64 * 0.3_f32 as f64;
        let (sx, sy) = modify_input(1.0, 1.0, INPUT_FRICTION, false, true, true);
        let expect = sneak * std::f64::consts::SQRT_2;
        assert!((sx - expect).abs() < 1.0e-12, "sx {sx}");
        assert!((sy - expect).abs() < 1.0e-12, "sy {sy}");
        // Below 1.21.2 the sneak diagonal was only scaled, not squared off.
        let (lx, ly) = modify_input(1.0, 1.0, INPUT_FRICTION, false, true, false);
        assert!((lx - sneak).abs() < 1.0e-12, "lx {lx}");
        assert!((ly - sneak).abs() < 1.0e-12, "ly {ly}");
    }

    #[test]
    fn trapdoor_above_matching_ladder_is_climbable() {
        let b = table();
        let mut w = flat_world();
        let ladder = b.state("minecraft:ladder", &[]).unwrap();
        w.set_block(0, 64, 0, ladder, b);
        let from = [0.5, 65.0, 0.5];
        let open_north = b
            .state(
                "minecraft:oak_trapdoor",
                &[("open".into(), "true".into()), ("facing".into(), "north".into())],
            )
            .unwrap();
        w.set_block(0, 65, 0, open_north, b);
        let c = make_ctx(&w, from, from, false);
        assert!(on_climbable_at(&c, from, false));
        // Fall flying does not disable trapdoors (only CAN_GLIDE_THROUGH blocks).
        assert!(on_climbable_at(&c, from, true));

        // Mismatched facing: not usable as a ladder.
        let open_south = b
            .state(
                "minecraft:oak_trapdoor",
                &[("open".into(), "true".into()), ("facing".into(), "south".into())],
            )
            .unwrap();
        w.set_block(0, 65, 0, open_south, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&c, from, false));

        // Closed trapdoor: not climbable.
        let closed_north = b
            .state(
                "minecraft:oak_trapdoor",
                &[("open".into(), "false".into()), ("facing".into(), "north".into())],
            )
            .unwrap();
        w.set_block(0, 65, 0, closed_north, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&c, from, false));

        // Open trapdoor without a ladder below: not climbable.
        let stone = b.state("minecraft:stone", &[]).unwrap();
        w.set_block(0, 64, 0, stone, b);
        w.set_block(0, 65, 0, open_north, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&c, from, false));

        // Vines in CAN_GLIDE_THROUGH stop being climbable while fall flying.
        let vine = b.state("minecraft:vine", &[]).unwrap();
        w.set_block(4, 65, 0, vine, b);
        let vine_from = [4.5, 65.0, 0.5];
        let c_vine = make_ctx(&w, vine_from, vine_from, false);
        assert!(on_climbable_at(&c_vine, vine_from, false));
        assert!(!on_climbable_at(&c_vine, vine_from, true));

        assert_eq!(state_prop_value("minecraft:stone", "open"), None);
        assert_eq!(
            state_prop_value("minecraft:ladder[facing=north,waterlogged=false]", "facing"),
            Some("north")
        );
    }

    #[test]
    fn no_jump_delay_blocks_repeated_jumps_for_ten_ticks() {
        let w = flat_world();
        let from = [0.5, 64.0, 0.5];
        let jump = 0.42_f32 as f64;
        let to = [from[0], from[1] + jump, from[2]];

        // First jump: allowed, and starts the 10-tick cooldown.
        let mut st = state([0.0, -0.0784, 0.0], 16);
        let c = make_ctx(&w, from, to, true);
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert_eq!(st.no_jump_delay, 10);
        assert!(
            (st.vel[1] - (jump - GRAVITY) * VERTICAL_DRAG).abs() < 1.0e-12,
            "vel {:?}",
            st.vel
        );

        // Holding jump while the cooldown is above 1 keeps the player grounded and
        // decrements the delay; the landing tick cannot bounce again yet.
        for delay in [10, 5, 2] {
            let mut held = state([0.0, -0.0784, 0.0], 16);
            held.no_jump_delay = delay;
            let c = make_ctx(&w, from, from, true);
            let r = predict_step(&mut held, &c);
            assert!(
                r.offset < 1.0e-12,
                "held jump delay {delay}: offset {} vel {:?}",
                r.offset,
                held.vel
            );
            assert_eq!(held.no_jump_delay, delay - 1, "delay {delay}");
            assert!(
                (held.vel[0]).abs() < 1.0e-12 && (held.vel[2]).abs() < 1.0e-12,
                "delay {delay}: vel {:?}",
                held.vel
            );
            assert!(
                (held.vel[1] + GRAVITY * VERTICAL_DRAG).abs() < 1.0e-12,
                "delay {delay}: standing velocity is gravity*0.98, got {:?}",
                held.vel
            );
        }

        // The decrement happens before the jump check, so a delay of 1 can jump again.
        let mut ready = state([0.0, -0.0784, 0.0], 16);
        ready.no_jump_delay = 1;
        let c = make_ctx(&w, from, to, true);
        let r = predict_step(&mut ready, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, ready.vel);
        assert_eq!(ready.no_jump_delay, 10);

        // Releasing jump clears the delay.
        let mut released = state([0.0, -0.0784, 0.0], 0);
        released.no_jump_delay = 7;
        let c = make_ctx(&w, from, from, true);
        let r = predict_step(&mut released, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, released.vel);
        assert_eq!(released.no_jump_delay, 0);
    }

    #[test]
    fn water_efficiency_and_dolphins_grace_follow_vanilla_float_mix() {
        let b = table();
        let mut w = flat_world();
        let water = b
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for x in 0..=3 {
            for z in 0..=3 {
                w.set_block(x, 64, z, water, b);
            }
        }
        let from = [1.5, 64.0, 1.5];

        // Depth Strider 3 (efficiency 1.0) on the ground: waterWalker 1.0 turns the input
        // speed into `getSpeed()` and slowDown 0.8F into 0.54600006F (float arithmetic).
        let speed = 0.1_f32;
        let speed_ground = 0.02_f32 + (speed - 0.02_f32) * 1.0_f32;
        let slow_ground = 0.8_f32 + (0.54600006_f32 - 0.8_f32) * 1.0_f32;
        let input = (0.98_f32 as f64) * (speed_ground as f64);
        let to = [1.5, 64.0, 1.5 + input];
        let mut st = state([0.0; 3], 1);
        let mut c = make_ctx(&w, from, to, true);
        c.in_water = true;
        c.water_movement_efficiency = 1.0;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[2] - input * (slow_ground as f64)).abs() < 1.0e-12,
            "ground efficiency vel {:?}",
            st.vel
        );

        // Airborne halves waterWalker before the mix.
        let walker = 0.5_f32;
        let slow_air = 0.8_f32 + (0.54600006_f32 - 0.8_f32) * walker;
        let speed_air = 0.02_f32 + (speed - 0.02_f32) * walker;
        let input_air = (0.98_f32 as f64) * (speed_air as f64);
        let to_air = [1.5, 64.0, 1.5 + input_air];
        let mut st_air = state([0.0; 3], 1);
        let mut c_air = make_ctx(&w, from, to_air, false);
        c_air.in_water = true;
        c_air.water_movement_efficiency = 1.0;
        let r = predict_step(&mut st_air, &c_air);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st_air.vel);
        assert!(
            (st_air.vel[2] - input_air * (slow_air as f64)).abs() < 1.0e-12,
            "airborne efficiency vel {:?}",
            st_air.vel
        );

        // DOLPHINS_GRACE overrides slowDown to 0.96F after the efficiency mix.
        let input_default = (0.98_f32 as f64) * (0.02_f32 as f64);
        let to_dolphin = [1.5, 64.0, 1.5 + input_default];
        let mut st_dolphin = state([0.0; 3], 1);
        let mut c_dolphin = make_ctx(&w, from, to_dolphin, false);
        c_dolphin.in_water = true;
        c_dolphin.dolphins_grace = true;
        let r = predict_step(&mut st_dolphin, &c_dolphin);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st_dolphin.vel);
        assert!(
            (st_dolphin.vel[2] - input_default * (0.96_f32 as f64)).abs() < 1.0e-12,
            "dolphins grace vel {:?}",
            st_dolphin.vel
        );
    }

    #[test]
    fn weaving_replaces_the_cobweb_stuck_multiplier() {
        assert_eq!(
            stuck_multiplier("minecraft:cobweb", "minecraft:air", false),
            Some([0.25_f32 as f64, 0.05_f32 as f64, 0.25_f32 as f64])
        );
        assert_eq!(
            stuck_multiplier("minecraft:cobweb", "minecraft:air", true),
            Some([0.5_f32 as f64, 0.25_f32 as f64, 0.5_f32 as f64])
        );
        assert_eq!(
            stuck_multiplier("minecraft:air", "minecraft:cobweb", true),
            Some([0.5_f32 as f64, 0.25_f32 as f64, 0.5_f32 as f64])
        );
        assert_eq!(
            stuck_multiplier("minecraft:powder_snow", "minecraft:air", true),
            Some([0.9_f32 as f64, 1.5_f32 as f64, 0.9_f32 as f64])
        );
    }

    #[test]
    fn powder_snow_shape_uses_boots_sneak_fall_distance_and_lift() {
        let b = table();
        let stone = b.state("minecraft:stone", &[]).unwrap();
        let powder = b.state("minecraft:powder_snow", &[]).unwrap();
        let mut w = World::new(Dimension::OVERWORLD, 0);
        for x in 0..=3 {
            for z in 0..=3 {
                w.set_block(x, 63, z, stone, b);
            }
        }
        w.set_block(0, 64, 0, powder, b);
        let on_top = [0.5, 65.0, 0.5];

        // Leather boots: `isAbove(Shapes.block(), pos, false)` exposes the full powder snow
        // collision shape, so the player stands instead of sinking.
        let mut st = state([0.0, -0.0784, 0.0], 0);
        let mut c = make_ctx(&w, on_top, on_top, true);
        c.can_walk_on_powder_snow = true;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] + GRAVITY * VERTICAL_DRAG).abs() < 1.0e-12,
            "standing on powder snow vel {:?}",
            st.vel
        );

        // No leather boots: empty collision shape, the same tick falls through.
        let falling_vel = (-0.0784 - GRAVITY) * VERTICAL_DRAG;
        let mut st = state([0.0, -0.0784, 0.0], 0);
        let c = make_ctx(&w, on_top, on_top, true);
        let r = predict_step(&mut st, &c);
        assert!(
            (st.vel[1] - falling_vel).abs() < 1.0e-12,
            "falling through powder snow vel {:?} offset {}",
            st.vel,
            r.offset
        );

        // Sneaking (`isDescending()`) also drops through even with leather boots.
        let mut st = state([0.0, -0.0784, 0.0], 0);
        let mut c = make_ctx(&w, on_top, on_top, true);
        c.can_walk_on_powder_snow = true;
        c.sneaking = true;
        let r = predict_step(&mut st, &c);
        assert!(
            (st.vel[1] - falling_vel).abs() < 1.0e-12,
            "sneaking powder snow vel {:?} offset {}",
            st.vel,
            r.offset
        );

        // fallDistance > 2.5 selects the 0.9-high falling collision shape.
        let from = [0.5, 65.2, 0.5];
        let landing = [0.5, 64.0 + 0.9_f32 as f64, 0.5];
        let mut st = state([0.0, -0.5, 0.0], 0);
        let mut c = make_ctx(&w, from, landing, false);
        c.fall_distance = 3.0;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] + GRAVITY * VERTICAL_DRAG).abs() < 1.0e-12,
            "0.9 falling shape landing vel {:?}",
            st.vel
        );
        let mut st = state([0.0, -0.5, 0.0], 0);
        let c = make_ctx(&w, from, landing, false);
        let r = predict_step(&mut st, &c);
        assert!(r.offset > 0.15, "without fall distance the box passes through");

        // `wasInPowderSnow && canEntityWalkOnPowderSnow` lifts the returned movement to 0.2
        // when the move collides horizontally.
        w.set_block(1, 65, 0, stone, b);
        let from = [0.7, 65.0, 0.5];
        let mut st = state([0.3, 0.0, 0.0], 0);
        let mut c = make_ctx(&w, from, from, false);
        c.can_walk_on_powder_snow = true;
        c.was_in_powder_snow = true;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] - (0.2 - GRAVITY) * VERTICAL_DRAG).abs() < 1.0e-12,
            "powder snow lift vel {:?}",
            st.vel
        );
        let mut st = state([0.3, 0.0, 0.0], 0);
        let mut c = make_ctx(&w, from, from, false);
        c.can_walk_on_powder_snow = true;
        let r = predict_step(&mut st, &c);
        assert!(r.offset < 1.0e-12, "offset {} vel {:?}", r.offset, st.vel);
        assert!(
            (st.vel[1] + GRAVITY * VERTICAL_DRAG).abs() < 1.0e-12,
            "no powder snow lift without wasInPowderSnow vel {:?}",
            st.vel
        );
    }

    #[test]
    fn ladder_clamps_velocity_and_lifts_returned_movement() {
        let b = table();
        let stone = b.state("minecraft:stone", &[]).unwrap();
        let ladder = b
            .state("minecraft:ladder", &[("facing".into(), "south".into())])
            .unwrap();
        let mut w = World::new(Dimension::OVERWORLD, 0);
        for x in 0..=3 {
            for z in 0..=3 {
                w.set_block(x, 63, z, stone, b);
            }
        }
        w.set_block(0, 64, 0, stone, b);
        w.set_block(0, 65, 0, ladder, b);
        w.set_block(1, 65, 0, stone, b);

        // Pre-move `handleOnClimbable` clamps x/z to +-0.15 and y to >= -0.15.
        let from = [0.5, 65.0, 0.5];
        let c = make_ctx(&w, from, from, false);
        let surface = surface_props(&c);
        assert!(surface.climbable);
        let choice = InputChoice {
            forward: 0.0,
            strafe: 0.0,
            jump: false,
            sprint: false,
        };
        let (pos, vel, _) = simulate_candidate(&c, &surface, [0.5, 0.1, 0.5], choice, 0);
        assert!(
            (pos[0] - (from[0] + 0.15)).abs() < 1.0e-12,
            "clamped x pos {pos:?}"
        );
        assert!(
            (pos[2] - (from[2] + 0.15)).abs() < 1.0e-12,
            "clamped z pos {pos:?}"
        );
        assert!(
            (vel[0] - 0.15 * BASE_DRAG).abs() < 1.0e-12,
            "clamped x vel {vel:?}"
        );
        assert!(
            (vel[2] - 0.15 * BASE_DRAG).abs() < 1.0e-12,
            "clamped z vel {vel:?}"
        );
        assert!(
            (vel[1] - (0.1 - GRAVITY) * VERTICAL_DRAG).abs() < 1.0e-12,
            "vel {vel:?}"
        );

        // Post-move `onClimbable()` lifts the returned movement.y to 0.2 after a wall hit.
        let from = [0.7, 65.0, 0.5];
        let c = make_ctx(&w, from, from, false);
        let surface = surface_props(&c);
        let (pos, vel, _) = simulate_candidate(&c, &surface, [0.3, 0.0, 0.0], choice, 0);
        assert!(pos == from, "blocked x keeps the position: {pos:?}");
        assert!(
            (vel[1] - (0.2 - GRAVITY) * VERTICAL_DRAG).abs() < 1.0e-12,
            "ladder lift vel {vel:?}"
        );
    }
}
