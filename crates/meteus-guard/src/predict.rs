//! Vanilla 1.20.3-26.4.1 client movement prediction with transaction-confirmed server state.
//!
//! One position packet is one client tick. The predictor replays that tick from every state
//! the client can legitimately be in and measures how far the closest replay ends from the
//! reported position. The likely state is tried first; the others only run when it misses.

use crate::lag::Lag;
use crate::scene::{Cell, Scene, cell, expand_towards, moved};
use mc_data::blocks::BlockState;
use mc_proto::ProtocolVersion;
use mc_proto::packets::play::PlayerInput;
use mc_types::mth;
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
/// `Attributes` sprint modifier (`0.3F` promoted to double).
const SPRINT_SPEED: f64 = 1.0 + 0.3_f32 as f64;

/// A replay this close is the client's own: velocity packets are quantized (1/8000 before
/// 1.21.9) and position changes below 2.0E-4 are not sent.
const MATCH: f64 = 4.0E-4;
/// Good enough to stop looking.
const EXACT: f64 = 1.0E-6;
/// Velocity one other player or mob can add per tick (`Entity.push`, called from both sides).
const PUSH: f64 = 0.08;
/// Without key packets, a sneaking player held back at an edge could be pressing any keys.
const MAX_HYPOTHESES: usize = 20;
/// `LivingEntity.aiStep`: slower movement stops.
const STOP: f64 = 0.003;
const MAX_PENDING: usize = 32;

/// A velocity the server sent and the client may not have applied yet.
#[derive(Clone, Debug)]
pub struct PendingVelocity {
    seq: u64,
    pub vel: [f64; 3],
    /// Added to the client's own velocity (explosion knockback) instead of replacing it.
    add: bool,
    pub transaction: Option<i32>,
    tick: u64,
    pub confirmed: bool,
}

/// One state the client can be in between two ticks.
#[derive(Clone, Copy, Debug)]
struct Hyp {
    vel: [f64; 3],
    /// `None`: unknown (after a teleport), the reported flag or its opposite.
    ground: Option<bool>,
    delay: i32,
    /// Pending velocities up to this one are already part of `vel`.
    applied: u64,
}

/// Context values that reach the client later than the server changes them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Env {
    flying: bool,
    move_speed: f64,
    unfrosted_speed: Option<f64>,
    sneaking_speed: f64,
    jump_boost_amp: Option<u8>,
    slow_falling: bool,
    levitation_amp: Option<u8>,
    dolphins_grace: bool,
    water_movement_efficiency: f64,
    has_weaving: bool,
    can_walk_on_powder_snow: bool,
}

impl Env {
    fn of(c: &MoveContext<'_>) -> Self {
        Self {
            flying: c.flying,
            move_speed: c.move_speed,
            unfrosted_speed: c.unfrosted_speed,
            sneaking_speed: c.sneaking_speed,
            jump_boost_amp: c.jump_boost_amp,
            slow_falling: c.slow_falling,
            levitation_amp: c.levitation_amp,
            dolphins_grace: c.dolphins_grace,
            water_movement_efficiency: c.water_movement_efficiency,
            has_weaving: c.has_weaving,
            can_walk_on_powder_snow: c.can_walk_on_powder_snow,
        }
    }

    fn apply<'a>(&self, c: &MoveContext<'a>) -> MoveContext<'a> {
        MoveContext {
            flying: self.flying,
            move_speed: self.move_speed,
            unfrosted_speed: self.unfrosted_speed,
            sneaking_speed: self.sneaking_speed,
            jump_boost_amp: self.jump_boost_amp,
            slow_falling: self.slow_falling,
            levitation_amp: self.levitation_amp,
            dolphins_grace: self.dolphins_grace,
            water_movement_efficiency: self.water_movement_efficiency,
            has_weaving: self.has_weaving,
            can_walk_on_powder_snow: self.can_walk_on_powder_snow,
            ..*c
        }
    }
}

/// Earlier values and how long they count.
#[derive(Clone, Copy, Debug)]
struct OldEnv {
    env: Env,
    /// The tick ping whose answer shows that the client has the new values.
    until: u64,
    since: u64,
    /// Moves they stay possible after that answer: the walking speed is copied from the
    /// attribute at the end of a client tick, so one more tick uses the old one.
    spare: u8,
}

/// A flag and until when the client may still have its previous value.
#[derive(Clone, Copy, Debug, Default)]
struct Switch {
    now: Option<bool>,
    other_until: u64,
}

impl Switch {
    fn update(&mut self, value: bool, sent: u64) {
        if self.now.is_some_and(|now| now != value) {
            self.other_until = sent + 2;
        }
        self.now = Some(value);
    }

    fn values(&self, value: bool, confirmed: u64) -> impl Iterator<Item = bool> + use<> {
        std::iter::once(value).chain((confirmed < self.other_until).then_some(!value))
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlayerPredictState {
    /// The likeliest client velocity after its last tick.
    pub vel: [f64; 3],
    pub initialized: bool,
    pub last_input_flags: Option<u8>,
    pub pending_velocities: VecDeque<PendingVelocity>,
    /// Server teleports awaiting `AcceptTeleportation`: id, position, first later velocity.
    pub pending_teleports: VecDeque<(i32, [f64; 3], u64)>,
    /// `LivingEntity.noJumpDelay`: ticks left before `jumpFromGround` can fire again.
    pub no_jump_delay: i32,
    ground: Option<bool>,
    applied: u64,
    /// Other states that fit the last move as well.
    alts: Vec<Hyp>,
    next_seq: u64,
    /// Newest tick ping the client answered.
    pub confirmed_tick: u64,
    /// The same at the last move. What the blocks did to the player at the end of that tick
    /// (cobwebs, the ground flag) still shows in the next one.
    settled_tick: u64,
    /// Values the client may still use.
    old_env: VecDeque<OldEnv>,
    env: Option<Env>,
    /// Using an item and gliding: the client starts both itself, the server can end them (or
    /// start the first). The other value may still hold until the given tick ping.
    using_item: Switch,
    gliding: Switch,
    prev_shift: bool,
    prev_sprint: bool,
    sprint_seen: bool,
    prev_rot: Option<(f32, f32)>,
    last_choice: Option<InputChoice>,
    /// Attacks since the last move: each may have slowed the client (`Player.attack`).
    pub attacks: u8,
    /// Attached rockets boosting the client, and the tick ping that ends them.
    rockets: u8,
    rockets_tick: u64,
    rockets_until: u64,
    /// The client switched its own flight on and the server refused.
    fly_until: Option<u64>,
    /// The position packet sent right after a teleport confirmation is not a client tick.
    pub echo: Option<[f64; 3]>,
    last_pos: [f64; 3],
    /// Where the player was before a teleport it just confirmed: a cobweb there still slows
    /// its next move.
    left: Option<[f64; 3]>,
    /// When the client last confirmed a teleport (its chunks may still be on the way).
    teleported_at: Option<u64>,
    /// Ticks an item was used without slowing while the server's answer was on the way.
    unslowed: f32,
    /// Prediction errors whose speed was accepted lately, in blocks.
    forgiven: f32,
    /// Moves for which a freezing player may still have the full speed of the air.
    off_block: u8,
}

impl PlayerPredictState {
    fn hyps(&self) -> impl Iterator<Item = Hyp> + '_ {
        std::iter::once(Hyp {
            vel: self.vel,
            ground: self.ground,
            delay: self.no_jump_delay,
            applied: self.applied,
        })
        .chain(self.alts.iter().copied())
    }

    fn set_hyps(&mut self, hyps: &[Hyp]) {
        let Some(first) = hyps.first() else { return };
        self.vel = first.vel;
        self.ground = first.ground;
        self.no_jump_delay = first.delay;
        self.applied = first.applied;
        self.alts.clear();
        self.alts.extend_from_slice(&hyps[1..]);
        let done = hyps.iter().map(|h| h.applied).min().unwrap_or(0);
        while self.pending_velocities.front().is_some_and(|p| p.seq <= done) {
            self.pending_velocities.pop_front();
        }
    }

    /// What the client may currently believe about itself, the server's state first.
    fn views<'a>(&self, ctx: &MoveContext<'a>) -> Vec<MoveContext<'a>> {
        let mut out = Vec::new();
        let now = Env::of(ctx);
        let old = self.old_env.iter().rev().map(|o| o.env).filter(|e| !e.flying);
        let old = old.flat_map(|e| {
            let slow_copy = Env {
                move_speed: e.move_speed,
                unfrosted_speed: e.unfrosted_speed,
                ..now
            };
            [Some(slow_copy).filter(|c| *c != now && *c != e), Some(e)]
        });
        for env in std::iter::once(now).chain(old.flatten()) {
            for using_item in self.using_item.values(ctx.using_item, self.confirmed_tick) {
                if ctx.using_item && !using_item && self.unslowed >= 30.0 {
                    continue;
                }
                for gliding in self.gliding.values(ctx.gliding, self.confirmed_tick) {
                    out.push(MoveContext {
                        using_item,
                        gliding,
                        ..env.apply(ctx)
                    });
                }
            }
        }
        if self.off_block > 0 || off_block(ctx) {
            for k in 0..out.len() {
                if let Some(warm) = warm(&out[k]) {
                    out.push(warm);
                }
            }
        }
        out
    }

    fn may_fly_until_told(&self) -> bool {
        self.fly_until.is_some_and(|t| self.confirmed_tick < t)
    }
}

/// `LivingEntity.tryAddFrost` slows only above a block: off an edge, in the air and in the
/// tick after either, a freezing player walks at full speed.
fn warm<'a>(ctx: &MoveContext<'a>) -> Option<MoveContext<'a>> {
    ctx.unfrosted_speed.map(|move_speed| MoveContext {
        move_speed,
        unfrosted_speed: None,
        ..*ctx
    })
}

/// Whether the block under the player's middle (`getBlockStateOnLegacy`) is air at either end
/// of the move.
fn off_block(ctx: &MoveContext<'_>) -> bool {
    [ctx.from, ctx.to].iter().any(|p| {
        let c = cell([p[0], p[1] - 0.2, p[2]]);
        ctx.blocks.info(ctx.world.block(c[0], c[1], c[2])).is_air
    })
}

#[derive(Clone, Copy, Debug)]
pub struct PredictResult {
    pub offset: f64,
    pub used_server_velocity: bool,
    pub missed_knockback: bool,
    pub knockback_offset: f64,
    pub max_slowed_horiz: f64,
    /// The client claims to stand on something and nothing is there.
    pub ground_spoof: bool,
    /// The reported box overlaps blocks that the previous one did not.
    pub entered_block: bool,
}

pub fn queue_velocity(state: &mut PlayerPredictState, vel: [f64; 3], tx: Option<i32>, tick: u64) {
    push_velocity(state, vel, false, tx, tick);
}

pub fn queue_impulse(state: &mut PlayerPredictState, vel: [f64; 3], tx: Option<i32>, tick: u64) {
    push_velocity(state, vel, true, tx, tick);
}

fn push_velocity(state: &mut PlayerPredictState, vel: [f64; 3], add: bool, tx: Option<i32>, tick: u64) {
    if !vel.iter().all(|v| v.is_finite()) {
        return;
    }
    state.next_seq += 1;
    state.pending_velocities.push_back(PendingVelocity {
        seq: state.next_seq,
        vel,
        add,
        transaction: tx,
        tick,
        confirmed: tx.is_none(),
    });
    if state.pending_velocities.len() > MAX_PENDING {
        state.pending_velocities.pop_front();
    }
}

/// The client answered `tx`: everything sent before it (ids count down) has been applied.
pub fn confirm_transaction(state: &mut PlayerPredictState, tx: i32) {
    for pending in &mut state.pending_velocities {
        if pending.transaction.is_some_and(|id| id >= tx) {
            pending.confirmed = true;
        }
    }
}

/// Treats everything up to tick ping `tick` as answered (a client that stopped answering).
pub fn confirm_tick(state: &mut PlayerPredictState, tick: u64) {
    state.confirmed_tick = state.confirmed_tick.max(tick);
    for pending in &mut state.pending_velocities {
        pending.confirmed |= pending.tick < tick;
    }
}

pub fn queue_teleport(state: &mut PlayerPredictState, id: i32, pos: [f64; 3]) {
    state.pending_teleports.push_back((id, pos, state.next_seq));
    if state.pending_teleports.len() > 32 {
        state.pending_teleports.pop_front();
    }
}

/// The client moved to a teleport's target. Its velocity is zero (or unchanged, for the
/// relative teleports of ender pearls from 1.21.2 on) plus whatever was sent after it.
pub fn confirm_teleport(state: &mut PlayerPredictState, id: i32, now: u64) {
    let (pos, seq) = match state.pending_teleports.iter().rev().find(|t| t.0 == id) {
        Some(t) => (Some(t.1), t.2),
        None => (None, state.next_seq),
    };
    let zero = Hyp {
        vel: [0.0; 3],
        ground: None,
        // `noJumpDelay` survives a teleport, but the moves made while it was on its way were
        // dropped, so how much is left is unknown.
        delay: 0,
        applied: seq,
    };
    let mut hyps = vec![zero];
    for h in state.hyps().take(2) {
        hyps.push(Hyp {
            ground: None,
            delay: 0,
            applied: h.applied.max(seq),
            ..h
        });
    }
    state.set_hyps(&hyps);
    state.pending_teleports.clear();
    state.echo = pos;
    state.teleported_at = Some(now);
    state.left = Some(state.last_pos);
}

/// New key states, sent once per change by the tick that used them (1.21.2+).
pub fn set_input(state: &mut PlayerPredictState, flags: u8) {
    state.last_input_flags = Some(flags);
    if flags & 16 == 0 {
        // That tick ran with the jump key up, even if its move is never sent.
        state.no_jump_delay = 0;
        for h in &mut state.alts {
            h.delay = 0;
        }
    }
}

/// A rocket attached to the gliding player ticked on the server.
pub fn rocket_boost(state: &mut PlayerPredictState, sent: u64) {
    if state.rockets_tick != sent {
        state.rockets_tick = sent;
        state.rockets = 0;
    }
    state.rockets = (state.rockets + 1).min(4);
    // The client keeps its copy until the removal arrives.
    state.rockets_until = sent + 3;
}

/// The client toggled its flight; when the server refused, it flies until it is told.
pub fn client_flight(state: &mut PlayerPredictState, flying: bool, accepted: bool, sent: u64) {
    state.fly_until = (flying && !accepted).then_some(sent + 2);
}

#[derive(Clone, Copy)]
struct SurfaceProps {
    friction: f64,
    jump_factor: f64,
    /// `makeStuckInBlock` multiplier queued by `entityInside` on the previous tick.
    stuck: Option<[f64; 3]>,
    climbable: bool,
    scaffolding: bool,
    in_water: bool,
    in_lava: bool,
    water_height: f64,
    lava_height: f64,
    /// Current acceleration for a moving and for a nearly still player.
    current: [[f64; 3]; 2],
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
fn on_climbable_at(sc: &Scene<'_>, pos: [f64; 3], fall_flying: bool) -> bool {
    let c = cell(pos);
    let state = sc.state(c);
    let name = sc.ctx.blocks.block_of(state).name.as_str();
    if fall_flying && is_can_glide_through(name) {
        return false;
    }
    if is_climbable(name) {
        return true;
    }
    if !name.ends_with("_trapdoor") {
        return false;
    }
    let trapdoor_key = sc.ctx.blocks.state_name(state);
    if state_prop_value(trapdoor_key, "open") != Some("true") {
        return false;
    }
    let below_state = sc.state([c[0], c[1] - 1, c[2]]);
    if sc.ctx.blocks.block_of(below_state).name != "minecraft:ladder" {
        return false;
    }
    let below_key = sc.ctx.blocks.state_name(below_state);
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

/// The multiplier left by the blocks the player's box touches (`Entity.checkInsideBlocks`).
fn stuck_at(sc: &Scene<'_>, pos: [f64; 3]) -> Option<[f64; 3]> {
    let bb = physics::inflate(player_box(&sc.ctx, pos), -1.0e-5, -1.0e-5, -1.0e-5);
    let mut out = None;
    for c in Scene::cells(&bb) {
        let state = sc.state(c);
        if state == BlockState::AIR {
            continue;
        }
        let name = sc.ctx.blocks.block_of(state).name.as_str();
        let m = if name == "minecraft:powder_snow" {
            if c == cell(pos) {
                stuck_multiplier(name, "", sc.ctx.has_weaving)
            } else {
                None
            }
        } else {
            stuck_multiplier("", name, sc.ctx.has_weaving)
        };
        // Of several, the cobweb wins: slower is never an advantage.
        if m.is_some_and(|m| out.is_none_or(|o: [f64; 3]| m[0] < o[0])) {
            out = m;
        }
    }
    out
}

/// `Entity.getOnPos(offset)`: the supporting block's column while standing, else the centre's.
fn on_pos(sc: &mut Scene<'_>, pos: [f64; 3], ground: bool, offset: f64) -> Cell {
    let y = (pos[1] - offset).floor() as i32;
    if ground && let Some(c) = sc.supporting(pos) {
        return [c[0], y, c[2]];
    }
    [pos[0].floor() as i32, y, pos[2].floor() as i32]
}

/// `Entity.getBlockJumpFactor`: the feet block first, then the block below that affects movement.
fn jump_factor_at(sc: &mut Scene<'_>, pos: [f64; 3], ground: bool) -> f64 {
    let blocks = sc.ctx.blocks;
    let here = blocks.block_of(sc.state(cell(pos))).jump_factor as f64;
    if here == 1.0 {
        let below = on_pos(sc, pos, ground, 0.500001);
        blocks.block_of(sc.state(below)).jump_factor as f64
    } else {
        here
    }
}

/// `Entity.getBlockSpeedFactor` evaluated after movement (new position).
fn speed_factor_at(sc: &mut Scene<'_>, pos: [f64; 3], ground: bool) -> f64 {
    let blocks = sc.ctx.blocks;
    let here_block = blocks.block_of(sc.state(cell(pos)));
    let here = here_block.speed_factor as f64;
    if here == 1.0 && here_block.name != "minecraft:water" && here_block.name != "minecraft:bubble_column" {
        let below = on_pos(sc, pos, ground, 0.500001);
        blocks.block_of(sc.state(below)).speed_factor as f64
    } else {
        here
    }
}

fn player_box(ctx: &MoveContext<'_>, pos: [f64; 3]) -> Aabb {
    physics::entity_box(pos, 0.6, ctx.height)
}

fn surface_props(sc: &mut Scene<'_>, ground: bool) -> SurfaceProps {
    let from = sc.ctx.from;
    let below = on_pos(sc, from, ground, 0.500001);
    let below_block = sc.ctx.blocks.block_of(sc.state(below));
    let friction = (below_block.friction as f64).clamp(0.01, 0.999);
    let jump_factor = jump_factor_at(sc, from, ground);
    let bb = player_box(&sc.ctx, from);
    let (in_water, water_height) = fluid_height(sc, bb, false);
    let (in_lava, lava_height) = fluid_height(sc, bb, true);
    let mut current = [[0.0; 3]; 2];
    if in_water || in_lava {
        for (slot, start) in current.iter_mut().zip([1.0, 0.0]) {
            let mut v = [start; 3];
            physics::apply_fluid_current_contact(sc.ctx.world, sc.ctx.blocks, bb, true, &mut v);
            *slot = v.map(|x| x - start);
        }
    }
    SurfaceProps {
        friction,
        jump_factor,
        stuck: stuck_at(sc, from),
        climbable: on_climbable_at(sc, from, sc.ctx.gliding),
        scaffolding: sc.name(cell(from)) == "minecraft:scaffolding",
        in_water,
        in_lava,
        water_height,
        lava_height,
        current,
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

/// `Entity.updateFluidHeightAndDoFluidPushing`: contact and highest surface touched by the
/// deflated box.
fn fluid_height(sc: &Scene<'_>, entity_box: Aabb, lava: bool) -> (bool, f64) {
    let area = physics::inflate(entity_box, -0.001, -0.001, -0.001);
    let mut touched = false;
    let mut height = 0.0_f64;
    for c in Scene::cells(&area) {
        let Some(fluid) = sc.ctx.blocks.info(sc.state(c)).fluid else {
            continue;
        };
        if fluid.lava != lava {
            continue;
        }
        let stacked = sc
            .ctx
            .blocks
            .info(sc.state([c[0], c[1] + 1, c[2]]))
            .fluid
            .is_some_and(|other| other.lava == fluid.lava);
        let top = c[1] as f64 + if stacked { 1.0 } else { fluid.height as f64 };
        if top >= area[1] {
            touched = true;
            height = height.max(top - area[1]);
        }
    }
    (touched, height)
}

/// `Entity.isFree`: no collision shapes and no liquid in the shifted box (`jumpOutOfFluid`).
fn is_free(sc: &mut Scene<'_>, b: Aabb) -> bool {
    // `containsAnyLiquid` leaves out the cells the box only touches, as it does along a wall.
    let within = |c: &Cell| (0..3).all(|i| f64::from(c[i]) < b[i + 3]);
    !sc.colliding(b)
        && !Scene::cells(&b)
            .filter(within)
            .any(|c| sc.ctx.blocks.info(sc.state(c)).fluid.is_some())
}

/// `SlimeBlock`/`BedBlock.updateEntityMovementAfterFallOn` bounce factors (players are
/// `LivingEntity`). Shelf mushrooms (26.3) bounce "similar to beds".
fn fall_on_bounce(block: &str) -> Option<f64> {
    if block == "minecraft:slime_block" {
        Some(1.0)
    } else if block.ends_with("_bed") || block == "minecraft:shelf_mushroom" {
        Some(0.66_f32 as f64)
    } else {
        None
    }
}

/// 26.2 reworked how beds and slime blocks return speed ("slightly more bouncy" beds); the
/// exact factors are not published. A 26.2+ client that rises from one of them is accepted up
/// to the speed it fell with, as long as its horizontal speed is explained.
fn new_bounce(sc: &mut Scene<'_>, state: &PlayerPredictState, d: [f64; 3]) -> bool {
    if sc.ctx.version < ProtocolVersion::V776 {
        return false;
    }
    let below = on_pos(sc, sc.ctx.from, true, 0.2_f32 as f64);
    if fall_on_bounce(sc.name(below)).is_none() {
        return false;
    }
    state.hyps().any(|h| {
        let fall = h.vel[1].max(0.0) / 0.66 + 0.1;
        (-GRAVITY..=fall).contains(&d[1]) && (d[0] - h.vel[0]).hypot(d[2] - h.vel[2]) <= 0.1
    })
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

/// `Player.maybeBackOffFromEdge`: a sneaking player on the ground is stopped at edges.
fn back_off(sc: &mut Scene<'_>, bb: Aabb, mv: [f64; 3], ground: bool, new_rules: bool) -> [f64; 3] {
    let step = STEP_HEIGHT;
    let fall = sc.ctx.fall_distance.max(0.0);
    // From 1.21 only the space under the feet counts, before that the whole lowered box.
    let falls = |sc: &mut Scene<'_>, x: f64, z: f64, depth: f64| {
        let b = if new_rules {
            [
                bb[0] + x,
                bb[1] - depth - 1.0e-5,
                bb[2] + z,
                bb[3] + x,
                bb[1],
                bb[5] + z,
            ]
        } else {
            moved(bb, [x, -depth, z])
        };
        !sc.colliding(b)
    };
    let above_ground = ground || (fall < step && !falls(sc, 0.0, 0.0, step - fall));
    if mv[1] > 0.0 || !above_ground {
        return mv;
    }
    let shrink = |d: f64| {
        if d.abs() <= 0.05 {
            0.0
        } else {
            d - 0.05 * d.signum()
        }
    };
    let (mut x, mut z) = (mv[0], mv[2]);
    // A velocity is at most 10, so these end after 200 rounds.
    while x != 0.0 && falls(sc, x, 0.0, step) {
        x = shrink(x);
    }
    while z != 0.0 && falls(sc, 0.0, z, step) {
        z = shrink(z);
    }
    while x != 0.0 && z != 0.0 && falls(sc, x, z, step) {
        x = shrink(x);
        z = shrink(z);
    }
    [x, mv[1], z]
}

fn horizontal2(v: [f64; 3]) -> f64 {
    v[0] * v[0] + v[2] * v[2]
}

/// `Entity.collide` with the step-up attempt (max 0.6 blocks).
fn collide_step(sc: &mut Scene<'_>, bb: Aabb, mv: [f64; 3], ground: bool, new_rules: bool) -> [f64; 3] {
    let plain = sc.collide(bb, mv);
    let landed = mv[1] < 0.0 && mv[1] != plain[1];
    if !(ground || landed) || (mv[0] == plain[0] && mv[2] == plain[2]) {
        return plain;
    }
    if new_rules {
        // 1.21+: try each distinct shape height from the ground up.
        let shift = if landed { plain[1] } else { 0.0 };
        let grounded = moved(bb, [0.0, shift, 0.0]);
        let mut area = expand_towards(&grounded, [mv[0], STEP_HEIGHT, mv[2]]);
        if !landed {
            area[1] -= 1.0e-5;
        }
        let mut heights = Vec::new();
        sc.step_heights(
            &area,
            grounded[1],
            STEP_HEIGHT as f32,
            plain[1] as f32,
            &mut heights,
        );
        for h in heights {
            let up = sc.collide(grounded, [mv[0], h as f64, mv[2]]);
            if horizontal2(up) > horizontal2(plain) {
                return [up[0], up[1] + shift, up[2]];
            }
        }
        return plain;
    }
    let mut up = sc.collide(bb, [mv[0], STEP_HEIGHT, mv[2]]);
    let lift = sc.collide(expand_towards(&bb, [mv[0], 0.0, mv[2]]), [0.0, STEP_HEIGHT, 0.0]);
    if lift[1] < STEP_HEIGHT {
        let across = sc.collide(moved(bb, lift), [mv[0], 0.0, mv[2]]);
        if horizontal2(across) > horizontal2(up) {
            up = [across[0], across[1] + lift[1], across[2]];
        }
    }
    if horizontal2(up) > horizontal2(plain) {
        let down = sc.collide(moved(bb, up), [0.0, mv[1] - up[1], 0.0]);
        return [up[0], up[1] + down[1], up[2]];
    }
    plain
}

/// How the blocks act on one replay.
#[derive(Clone, Copy)]
struct MoveRules {
    ground: bool,
    shift: bool,
    /// 1.21+ step-up and edge checks.
    new_collision: bool,
    /// 1.21.2+: blocks act after the drag instead of inside `Entity.move`.
    late_effects: bool,
}

/// How far `to` is out of reach of a movement that collisions can only shorten. Nothing
/// needs to be simulated when that is already worse than the best replay.
fn out_of_reach(want: [f64; 3], mv: [f64; 3], ground: bool) -> f64 {
    let excess = |w: f64, d: f64| {
        if d >= 0.0 {
            (w - d).max(-w).max(0.0)
        } else {
            (d - w).max(w).max(0.0)
        }
    };
    let up = if ground || mv[1] < 0.0 { STEP_HEIGHT } else { 0.0 };
    let y = (want[1] - mv[1].max(up)).max(mv[1].min(0.0) - want[1]).max(0.0);
    excess(want[0], mv[0]).max(excess(want[2], mv[2])).max(y)
}

/// `Entity.move`: stuck multiplier, sneaking edges, collide/step, horizontal zeroing,
/// fall-on bounce, speed factor. `None` when the result cannot come within `cut` of `ctx.to`.
#[allow(clippy::too_many_arguments)]
fn apply_move(
    sc: &mut Scene<'_>,
    bb: Aabb,
    delta: [f64; 3],
    surface: &SurfaceProps,
    rules: MoveRules,
    slack: f64,
    cut: f64,
) -> Option<MoveState> {
    let (from, to) = (sc.ctx.from, sc.ctx.to);
    let want = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut delta = delta;
    if slack > 0.0 {
        for k in [0, 2] {
            let m = surface.stuck.map_or(1.0, |m| m[k]);
            delta[k] += (want[k] / m - delta[k]).clamp(-slack, slack);
        }
    }
    let (mut applied, mut cur) = match surface.stuck {
        Some(m) => ([delta[0] * m[0], delta[1] * m[1], delta[2] * m[2]], [0.0; 3]),
        None => (delta, delta),
    };
    if out_of_reach(want, applied, rules.ground) >= cut {
        return None;
    }
    if rules.shift {
        applied = back_off(sc, bb, applied, rules.ground, rules.new_collision);
    }
    let movement = collide_step(sc, bb, applied, rules.ground, rules.new_collision);
    // `Mth.equal` tolerance for the horizontal collision flags; vertical is exact.
    let eq = 1.0e-5_f32 as f64;
    let x_flag = (applied[0] - movement[0]).abs() >= eq;
    let z_flag = (applied[2] - movement[2]).abs() >= eq;
    if x_flag {
        cur[0] = 0.0;
    }
    if z_flag {
        cur[2] = 0.0;
    }
    let new_pos = [
        from[0] + movement[0],
        from[1] + movement[1],
        from[2] + movement[2],
    ];
    // The end position is final here; a candidate that misses does not need its effects.
    if dist(new_pos, to) > cut {
        return None;
    }
    let on_ground = applied[1] != movement[1] && applied[1] < 0.0;
    if applied[1] != movement[1] {
        let below = on_pos(sc, new_pos, on_ground, 0.2_f32 as f64);
        match fall_on_bounce(sc.name(below)) {
            Some(factor) if !rules.shift => {
                if cur[1] < 0.0 {
                    cur[1] = -cur[1] * factor;
                }
            }
            _ => cur[1] = 0.0,
        }
    }
    if on_ground && !rules.late_effects {
        step_on(sc, new_pos, rules.shift, &mut cur);
    }
    if !rules.late_effects {
        bubble_columns(sc, new_pos, &mut cur);
    }
    if !sc.ctx.gliding {
        let sf = speed_factor_at(sc, new_pos, on_ground);
        cur[0] *= sf;
        cur[2] *= sf;
    }
    Some(MoveState {
        movement,
        entity_delta: cur,
        horizontal_collision: x_flag || z_flag,
        on_ground,
    })
}

/// `SlimeBlock.stepOn`.
fn step_on(sc: &mut Scene<'_>, pos: [f64; 3], shift: bool, vel: &mut [f64; 3]) {
    if shift || vel[1].abs() >= 0.1 {
        return;
    }
    let below = on_pos(sc, pos, true, 0.2_f32 as f64);
    if sc.name(below) == "minecraft:slime_block" {
        let f = 0.4 + vel[1].abs() * 0.2;
        vel[0] *= f;
        vel[2] *= f;
    }
}

/// `BubbleColumnBlock.entityInside` for every column block the player touches.
fn bubble_columns(sc: &Scene<'_>, pos: [f64; 3], vel: &mut [f64; 3]) {
    let bb = physics::inflate(player_box(&sc.ctx, pos), -1.0e-5, -1.0e-5, -1.0e-5);
    for c in Scene::cells(&bb) {
        let state = sc.state(c);
        if state == BlockState::AIR || sc.ctx.blocks.block_of(state).name != "minecraft:bubble_column" {
            continue;
        }
        let down = state_prop_value(sc.ctx.blocks.state_name(state), "drag") == Some("true");
        let surface = sc.ctx.blocks.info(sc.state([c[0], c[1] + 1, c[2]])).is_air;
        vel[1] = match (surface, down) {
            (true, true) => (vel[1] - 0.03).max(-0.9),
            (true, false) => (vel[1] + 0.1).min(1.8),
            (false, true) => (vel[1] - 0.03).max(-0.3),
            (false, false) => (vel[1] + 0.06).min(0.7),
        };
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
    let rad = (yaw * mth::DEG_TO_RAD) as f64;
    let sin = mth::sin(rad) as f64;
    let cos = mth::cos(rad) as f64;
    [s * cos - f * sin, 0.0, f * cos + s * sin]
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct InputChoice {
    /// `LocalPlayer.xxa` / `zza` after `modifyInput` (already scaled; fed to `getInputVector`).
    forward: f64,
    strafe: f64,
    jump: bool,
    sprint: bool,
}

const INPUT_FRICTION: f64 = 0.98_f32 as f64;
const ITEM_USE_SPEED_MULTIPLIER: f64 = 0.2_f32 as f64;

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
    using_item: bool,
    sneaking: Option<f64>,
    square_movement: bool,
) -> (f64, f64) {
    if strafe * strafe + forward * forward == 0.0 {
        return (0.0, 0.0);
    }
    let mut x = strafe * INPUT_FRICTION;
    let mut y = forward * INPUT_FRICTION;
    if using_item {
        x *= ITEM_USE_SPEED_MULTIPLIER;
        y *= ITEM_USE_SPEED_MULTIPLIER;
    }
    if let Some(speed) = sneaking {
        x *= speed;
        y *= speed;
    }
    if square_movement {
        square_movement_input(x, y)
    } else {
        (x, y)
    }
}

/// `HoneyBlock.entityInside` after `LivingEntity.travel`: sliding down the outside of a
/// honey block throttles vertical speed and scales horizontal speed on fast falls.
fn apply_honey_slide(sc: &Scene<'_>, to: [f64; 3], mut vel: [f64; 3], on_ground: bool) -> [f64; 3] {
    if on_ground || vel[1] >= 0.0 {
        return vel;
    }
    let sweep = expand_towards(
        &player_box(&sc.ctx, sc.ctx.from),
        [
            to[0] - sc.ctx.from[0],
            to[1] - sc.ctx.from[1],
            to[2] - sc.ctx.from[2],
        ],
    );
    let overlap_distance = 0.4375 + 0.6 / 2.0;
    for [x, y, z] in Scene::cells(&physics::inflate(sweep, -1.0e-5, -1.0e-5, -1.0e-5)) {
        let state = sc.state([x, y, z]);
        if state == BlockState::AIR || sc.ctx.blocks.block_of(state).name != "minecraft:honey_block" {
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
    vel
}

/// One client tick to replay.
#[derive(Clone, Copy)]
struct Tick {
    vel: [f64; 3],
    delay: i32,
    choice: InputChoice,
    /// The movement speed attribute still includes the sprint modifier. `Player.aiStep`
    /// copies it after moving, so it is one tick behind the sprint flag.
    fast_ground: bool,
    /// `Player.travel` steers a swimming player along the view.
    swimming: bool,
    /// `LocalPlayer.aiStep` sinks a sneaking player in water.
    sinking: bool,
    /// Horizontal speeds below 0.003 stop together (newer clients) or per axis.
    joint_stop: bool,
    /// That limit; velocity packets are rounded, so a value next to it can go either way.
    stop_below: f64,
    /// Extra horizontal velocity from being pushed by others.
    slack: f64,
    rules: MoveRules,
}

struct Replay {
    pos: [f64; 3],
    vel: [f64; 3],
    delay: i32,
    on_ground: bool,
}

fn replay(sc: &mut Scene<'_>, surface: &SurfaceProps, t: &Tick, cut: f64) -> Option<Replay> {
    let ctx = sc.ctx;
    let ground = t.rules.ground;
    let choice = t.choice;
    let mut v = t.vel;
    if surface.in_water || surface.in_lava {
        let still = v[0].abs() < 0.003 && v[2].abs() < 0.003;
        let push = surface.current[usize::from(still)];
        v = [v[0] + push[0], v[1] + push[1], v[2] + push[2]];
        if t.sinking && surface.in_water {
            v[1] -= 0.04_f32 as f64;
        }
    }
    // `LivingEntity.aiStep` stops tiny movements.
    if t.joint_stop {
        if v[0] * v[0] + v[2] * v[2] < t.stop_below * t.stop_below {
            v[0] = 0.0;
            v[2] = 0.0;
        }
    } else {
        for k in [0, 2] {
            if v[k].abs() < t.stop_below {
                v[k] = 0.0;
            }
        }
    }
    if v[1].abs() < t.stop_below {
        v[1] = 0.0;
    }

    // `LivingEntity.aiStep`: decrement the jump cooldown before consuming input.
    let mut delay = (t.delay - 1).max(0);
    let bb = player_box(&ctx, ctx.from);
    let threshold = if ctx.eye_height < 0.4 { 0.0 } else { 0.4 };

    // `LivingEntity.aiStep` jump handling (`jumpFromGround` / `jumpInLiquid`).
    if choice.jump {
        let fluid_h = if surface.in_lava {
            surface.lava_height
        } else {
            surface.water_height
        };
        let in_water_and_h = surface.in_water && fluid_h > 0.0;
        let shallow = ground && fluid_h <= threshold;
        if (in_water_and_h || surface.in_lava) && !shallow {
            v[1] += 0.04_f32 as f64;
        } else if (ground || (in_water_and_h && fluid_h <= threshold)) && delay == 0 {
            let jump_boost = ctx.jump_boost_amp.map_or(0.0, |a| 0.1 * (a as f64 + 1.0));
            let jump_power = JUMP_IMPULSE * surface.jump_factor + jump_boost;
            if jump_power > 1.0E-5 {
                // Before 1.21 the jump replaced a faster upward velocity.
                v[1] = if t.rules.new_collision {
                    v[1].max(jump_power)
                } else {
                    jump_power
                };
                if choice.sprint {
                    let rad = (ctx.yaw * mth::DEG_TO_RAD) as f64;
                    v[0] -= mth::sin(rad) as f64 * 0.2_f32 as f64;
                    v[2] += mth::cos(rad) as f64 * 0.2_f32 as f64;
                }
            }
            delay = 10;
        }
    } else {
        delay = 0;
    }

    if t.swimming {
        let look = mth::view_vector(ctx.yaw, ctx.pitch)[1];
        let above = cell([ctx.from[0], ctx.from[1] + 1.0 - 0.1, ctx.from[2]]);
        if look <= 0.0 || choice.jump || ctx.blocks.info(sc.state(above)).fluid.is_some() {
            v[1] += (look - v[1]) * if look < -0.2 { 0.085 } else { 0.06 };
        }
    }

    let ground_speed = ctx.move_speed * if t.fast_ground { SPRINT_SPEED } else { 1.0 };
    let finish = |sc: &mut Scene<'_>, st: &MoveState, pos: [f64; 3], vel: [f64; 3]| {
        let mut vel = apply_honey_slide(sc, pos, vel, st.on_ground);
        if t.rules.late_effects {
            if st.on_ground {
                step_on(sc, pos, t.rules.shift, &mut vel);
            }
            bubble_columns(sc, pos, &mut vel);
        }
        Some(Replay {
            pos,
            vel,
            delay,
            on_ground: st.on_ground,
        })
    };
    let end = |st: &MoveState| {
        [
            ctx.from[0] + st.movement[0],
            ctx.from[1] + st.movement[1],
            ctx.from[2] + st.movement[2],
        ]
    };

    // `LivingEntity.travel` -> `travelInFluid`.
    if surface.in_water || surface.in_lava {
        let is_falling = v[1] <= 0.0;
        let base_gravity = effective_gravity(&ctx, v[1]);
        // `LivingEntity.travelInWater`: `slowDown`, `speed`, Depth Strider efficiency and
        // DOLPHINS_GRACE are all float arithmetic.
        let mut slow_down = if choice.sprint { 0.9_f32 } else { 0.8_f32 };
        let mut input_speed = 0.02_f32;
        if surface.in_water {
            let mut water_walker = ctx.water_movement_efficiency as f32;
            if !ground {
                water_walker *= 0.5_f32;
            }
            if water_walker > 0.0_f32 {
                slow_down += (0.54600006_f32 - slow_down) * water_walker;
                input_speed += (ground_speed as f32 - input_speed) * water_walker;
            }
            if ctx.dolphins_grace {
                slow_down = 0.96_f32;
            }
        }
        let add = input_vector(choice.strafe, choice.forward, input_speed as f64, ctx.yaw);
        let delta = [v[0] + add[0], v[1], v[2] + add[2]];

        let st = apply_move(sc, bb, delta, surface, t.rules, t.slack, cut)?;
        let pos = end(&st);
        let mut movement = if surface.in_water {
            let mut ladder = st.entity_delta;
            if st.horizontal_collision && on_climbable_at(sc, pos, ctx.gliding) {
                ladder[1] = 0.2;
            }
            let scaled = [
                ladder[0] * (slow_down as f64),
                ladder[1] * (0.8_f32 as f64),
                ladder[2] * (slow_down as f64),
            ];
            fluid_falling_adjusted(base_gravity, is_falling, choice.sprint, scaled)
        } else {
            let mut m = if surface.lava_height <= threshold {
                let scaled = [
                    st.entity_delta[0] * 0.5,
                    st.entity_delta[1] * 0.8_f32 as f64,
                    st.entity_delta[2] * 0.5,
                ];
                fluid_falling_adjusted(base_gravity, is_falling, choice.sprint, scaled)
            } else {
                st.entity_delta.map(|d| d * 0.5)
            };
            if base_gravity != 0.0 {
                m[1] -= base_gravity / 4.0;
            }
            m
        };
        // `LivingEntity.jumpOutOfFluid` (climbing out at the shoreline).
        if st.horizontal_collision {
            let free_box = moved(
                player_box(&ctx, pos),
                [movement[0], movement[1] + 0.6 - st.movement[1], movement[2]],
            );
            if is_free(sc, free_box) {
                movement[1] = 0.3_f32 as f64;
            }
        }
        return finish(sc, &st, pos, movement);
    }

    // `LivingEntity.travelFallFlying` (falls back to `travelInAir` on climbable blocks).
    if ctx.gliding && !surface.climbable {
        let gravity = effective_gravity(&ctx, v[1]);
        let gv = physics::gliding_velocity(v, ctx.yaw, ctx.pitch, gravity);
        let st = apply_move(sc, bb, gv, surface, t.rules, t.slack, cut)?;
        let vel = st.entity_delta;
        return finish(sc, &st, end(&st), vel);
    }

    // `LivingEntity.travelInAir`.
    let slip = if ground { surface.friction } else { 1.0 };
    let speed = if ground {
        ground_speed * (GROUND_MAGIC / (slip * slip * slip))
    } else if choice.sprint {
        SPRINT_AIR_SPEED
    } else {
        WALK_AIR_SPEED
    };
    let add = input_vector(choice.strafe, choice.forward, speed, ctx.yaw);
    v[0] += add[0];
    v[2] += add[2];

    if surface.climbable {
        v[0] = v[0].clamp(-0.15, 0.15);
        v[2] = v[2].clamp(-0.15, 0.15);
        v[1] = v[1].max(-0.15);
        if v[1] < 0.0 && !surface.scaffolding && t.rules.shift {
            v[1] = 0.0;
        }
    }

    let st = apply_move(sc, bb, v, surface, t.rules, t.slack, cut)?;
    let next_pos = end(&st);
    let mut movement = st.entity_delta;
    // The post-move `onClimbable()` in `handleRelativeFrictionAndCalculateMovement`
    // queries the block state at the new position; leather boots also get the powder
    // snow lift while `wasInPowderSnow`.
    if (st.horizontal_collision || choice.jump)
        && (on_climbable_at(sc, next_pos, ctx.gliding)
            || (ctx.was_in_powder_snow && ctx.can_walk_on_powder_snow))
    {
        // Only the returned movement is lifted; the entity's delta movement is unchanged.
        movement[1] = 0.2;
    }

    let movement_y = if let Some(amp) = ctx.levitation_amp {
        movement[1] + (0.05 * (amp as f64 + 1.0) - movement[1]) * 0.2
    } else {
        movement[1] - effective_gravity(&ctx, st.entity_delta[1])
    };
    let friction = slip * BASE_DRAG;
    let next_vel = [
        movement[0] * friction,
        movement_y * VERTICAL_DRAG,
        movement[2] * friction,
    ];
    finish(sc, &st, next_pos, next_vel)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// The closest replays found so far.
struct Best {
    offset: f64,
    hyp: Hyp,
    choice: Option<InputChoice>,
    used_velocity: bool,
    /// Which of the older worlds explains the move (0: the current one).
    world: usize,
    /// Every distinct state that explains the move.
    fits: Vec<Hyp>,
    /// Their offsets.
    offsets: Vec<f64>,
}

impl Best {
    fn new(state: &PlayerPredictState) -> Self {
        Self {
            offset: f64::MAX,
            hyp: Hyp {
                vel: state.vel,
                ground: None,
                delay: state.no_jump_delay,
                applied: state.applied,
            },
            choice: None,
            used_velocity: false,
            world: 0,
            fits: Vec::new(),
            offsets: Vec::new(),
        }
    }

    fn matched(&self) -> bool {
        self.offset <= MATCH
    }

    fn take(&mut self, offset: f64, hyp: Hyp, choice: InputChoice, used_velocity: bool) {
        if offset < self.offset {
            self.offset = offset;
            self.hyp = hyp;
            self.choice = Some(choice);
            self.used_velocity = used_velocity;
        }
        if offset <= MATCH {
            // Tiny inputs give many near copies of one state; the closest stands for them.
            let same = |h: &Hyp| {
                h.applied == hyp.applied
                    && h.ground == hyp.ground
                    && h.delay == hyp.delay
                    && dist(h.vel, hyp.vel) < MATCH
            };
            if let Some(i) = self.fits.iter().position(same) {
                if offset < self.offsets[i] {
                    self.fits[i] = hyp;
                    self.offsets[i] = offset;
                }
            } else if self.fits.len() < MAX_HYPOTHESES {
                self.fits.push(hyp);
                self.offsets.push(offset);
            }
        }
    }
}

/// Which starting velocities a search may use.
#[derive(Clone, Copy, PartialEq)]
enum Velocities {
    /// Everything the client confirmed must have been applied.
    Confirmed,
    /// As if no server velocity had arrived.
    Ignored,
}

/// The velocities a client in state `h` can start this tick with.
fn starts(
    state: &PlayerPredictState,
    ctx: &MoveContext<'_>,
    h: Hyp,
    mode: Velocities,
    out: &mut Vec<(Hyp, bool)>,
) {
    out.clear();
    let clamp = |v: [f64; 3]| {
        // `ClientboundSetEntityMotionPacket` before 1.21.9.
        if ctx.version < ProtocolVersion::V773 {
            v.map(|c| c.clamp(-3.9, 3.9))
        } else {
            v
        }
    };
    let confirmed = state
        .pending_velocities
        .iter()
        .rev()
        .find(|p| p.confirmed)
        .map_or(0, |p| p.seq);
    let mut cur = h;
    if mode == Velocities::Ignored || confirmed <= h.applied {
        out.push((cur, false));
    }
    if mode == Velocities::Confirmed {
        for p in state.pending_velocities.iter().filter(|p| p.seq > h.applied) {
            cur.vel = if p.add {
                [
                    cur.vel[0] + p.vel[0],
                    cur.vel[1] + p.vel[1],
                    cur.vel[2] + p.vel[2],
                ]
            } else {
                clamp(p.vel)
            };
            cur.applied = p.seq;
            if p.seq >= confirmed {
                out.push((cur, true));
            }
        }
    }
    if ctx.gliding && state.rockets > 0 && state.confirmed_tick < state.rockets_until {
        // `FireworkRocketEntity.tick` ran after the client's last tick, with that view.
        let rots = [
            state.prev_rot.unwrap_or((ctx.yaw, ctx.pitch)),
            (ctx.yaw, ctx.pitch),
        ];
        for i in 0..out.len() {
            for (yaw, pitch) in rots {
                let look = mth::view_vector(yaw, pitch);
                let mut boosted = out[i];
                for _ in 0..state.rockets {
                    boosted.0.vel = physics::firework_boost(boosted.0.vel, look);
                    out.push(boosted);
                }
            }
        }
    }
    // `Player.attack`: a knockback hit on a player slows the attacker's own client.
    for k in 0..usize::from(state.attacks.min(4)) * out.len() {
        let (mut slowed, used) = out[k];
        slowed.vel[0] *= 0.6;
        slowed.vel[2] *= 0.6;
        out.push((slowed, used));
    }
}

/// `LocalPlayer.moveTowardsClosestSpace`: a player inside a block is pushed out sideways.
fn dig_out(starts: &mut Vec<(Hyp, bool)>) {
    for i in 0..starts.len() {
        let (h, used) = starts[i];
        for x in [None, Some(0.1), Some(-0.1)] {
            for z in [None, Some(0.1), Some(-0.1)] {
                if x.is_some() || z.is_some() {
                    let vel = [x.unwrap_or(h.vel[0]), h.vel[1], z.unwrap_or(h.vel[2])];
                    starts.push((Hyp { vel, ..h }, used));
                }
            }
        }
    }
}

const DIRECTIONS: [(f64, f64); 9] = [
    (1.0, 0.0),
    (0.0, 0.0),
    (1.0, 1.0),
    (1.0, -1.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (-1.0, 0.0),
    (-1.0, 1.0),
    (-1.0, -1.0),
];

/// The sneak key this tick (`isShiftKeyDown`).
fn shift_key(state: &PlayerPredictState, ctx: &MoveContext<'_>) -> bool {
    ctx.sneaking
        || (ctx.version >= ProtocolVersion::V768
            && state
                .last_input_flags
                .is_some_and(|k| k & PlayerInput::SHIFT != 0))
}

fn rules_of(ctx: &MoveContext<'_>, ground: bool, shift: bool) -> MoveRules {
    MoveRules {
        ground,
        shift,
        new_collision: ctx.version >= ProtocolVersion::V767,
        late_effects: ctx.version >= ProtocolVersion::V768,
    }
}

/// The tick the client most likely played: known keys and flags, current server state.
fn search_likely(
    sc: &mut Scene<'_>,
    state: &PlayerPredictState,
    last: Option<InputChoice>,
    best: &mut Best,
    buf: &mut Vec<(Hyp, bool)>,
) {
    let mut surfaces = Surfaces::default();
    let ctx = sc.ctx;
    let keys = (ctx.version >= ProtocolVersion::V768)
        .then_some(state.last_input_flags)
        .flatten();
    // The slowdown follows the pose of the previous tick, the edge check this tick's key.
    let shift = shift_key(state, &ctx);
    let slow = state.prev_shift.then_some(ctx.sneaking_speed);
    for h in state.hyps() {
        let ground = h.ground.unwrap_or(ctx.was_on_ground);
        starts(state, &ctx, h, Velocities::Confirmed, buf);
        for &(start, used) in buf.iter() {
            let surface = surfaces.get(sc, ground);
            let mut run = |choice: InputChoice, best: &mut Best| {
                let tick = Tick {
                    vel: start.vel,
                    delay: h.delay,
                    choice,
                    fast_ground: state.prev_sprint,
                    swimming: false,
                    sinking: shift,
                    joint_stop: ctx.version >= ProtocolVersion::V770,
                    stop_below: STOP,
                    slack: 0.0,
                    rules: rules_of(&ctx, ground, shift),
                };
                try_tick(sc, &surface, &tick, start.applied, used, best);
            };
            if let Some(k) = keys {
                let axis = |a: u8, b: u8| f64::from(i8::from(k & a != 0) - i8::from(k & b != 0));
                let (raw_f, raw_s) = (axis(1, 2), axis(4, 8));
                let (strafe, forward) = modify_input(raw_s, raw_f, ctx.using_item, slow, true);
                run(
                    InputChoice {
                        forward,
                        strafe,
                        jump: k & 16 != 0,
                        sprint: ctx.sprinting,
                    },
                    best,
                );
            } else if let Some(last) = last {
                let same = InputChoice {
                    sprint: ctx.sprinting,
                    ..last
                };
                run(same, best);
                if last.jump {
                    run(InputChoice { jump: false, ..same }, best);
                }
            }
            if best.offset <= EXACT && buf.len() == 1 && state.alts.is_empty() {
                return;
            }
        }
    }
}

/// Surface properties for standing and for falling, computed when first needed.
#[derive(Default)]
struct Surfaces([Option<SurfaceProps>; 2]);

impl Surfaces {
    fn get(&mut self, sc: &mut Scene<'_>, ground: bool) -> SurfaceProps {
        *self.0[usize::from(ground)].get_or_insert_with(|| surface_props(sc, ground))
    }
}

fn try_tick(
    sc: &mut Scene<'_>,
    surface: &SurfaceProps,
    tick: &Tick,
    applied: u64,
    used_velocity: bool,
    best: &mut Best,
) {
    // Equally good replays with another outcome still matter once the move is explained.
    let cut = best.offset.max(MATCH);
    let Some(r) = replay(sc, surface, tick, cut) else {
        return;
    };
    let hyp = Hyp {
        vel: r.vel,
        ground: Some(r.on_ground),
        delay: r.delay,
        applied,
    };
    best.take(dist(r.pos, sc.ctx.to), hyp, tick.choice, used_velocity);
}

/// How much a search may assume beyond the reported state.
#[derive(Clone, Copy)]
struct Wide {
    velocities: Velocities,
    slack: f64,
    /// Client ticks that passed without a packet.
    idle: i32,
    /// Replaces the multiplier of the blocks around the start.
    stuck: Option<[f64; 3]>,
}

/// The poses the client can have at `ctx.from`. The pose follows the keys one tick late, and
/// swimming, gliding or a low ceiling shrink the box without the server being told.
fn poses(sc: &mut Scene<'_>, sprinted: bool) -> ([f64; 4], usize) {
    let ctx = sc.ctx;
    let mut out = [ctx.height; 4];
    let mut n = 1;
    let wet = fluid_height(sc, player_box(&ctx, ctx.from), false).0;
    if wet || sc.low_ceiling(ctx.from, 0.5) {
        let mut stands = |h: f64| {
            let b = physics::entity_box(ctx.from, 0.6, h);
            !sc.colliding(physics::inflate(b, -1.0e-7, -1.0e-7, -1.0e-7))
        };
        // With a block inside the player's box no pose fits, and the client keeps any.
        let boxed_in = !stands(1.5);
        let crawls = (wet && sprinted) || ctx.gliding || boxed_in;
        for h in [1.8, 1.5, 0.6] {
            if h != ctx.height && if h == 0.6 { crawls } else { boxed_in || stands(h) } {
                out[n] = h;
                n += 1;
            }
        }
    }
    (out, n)
}

/// Every key combination, and every version or timing detail that is not known for certain.
fn search_all(
    sc: &mut Scene<'_>,
    state: &PlayerPredictState,
    hyps: &[Hyp],
    wide: Wide,
    best: &mut Best,
    buf: &mut Vec<(Hyp, bool)>,
) {
    let base = sc.ctx;
    let new_input = base.version >= ProtocolVersion::V768;
    // Clients before 1.21.2 keep the sprint state through a respawn without repeating it.
    let may_sprint = base.sprinting || state.prev_sprint || (!new_input && !state.sprint_seen);
    let shift = shift_key(state, &base);
    let climbs = on_climbable_at(sc, base.to, base.gliding);

    // Impulses for each direction; slowed ones too while the pose may still be sneaking.
    // Which release squared the diagonal input is not certain, so both forms count.
    let mut inputs: Vec<(f64, f64, bool)> = Vec::with_capacity(24);
    // `LocalPlayer.isMovingSlowly`: whoever swims does not crouch, the sneak key only sinks them.
    let may_swim = may_sprint && fluid_height(sc, player_box(&base, base.from), false).0;
    let always_slow = state.prev_shift && shift && state.last_input_flags.is_some() && !may_swim;
    for (raw_f, raw_s) in DIRECTIONS {
        for slow in [None, Some(base.sneaking_speed)] {
            if slow.is_none() && always_slow {
                continue;
            }
            for square in [new_input, false] {
                let (strafe, forward) = modify_input(raw_s, raw_f, base.using_item, slow, square);
                let input = (forward, strafe, raw_f > 0.0);
                if !inputs.contains(&input) {
                    inputs.push(input);
                }
            }
        }
    }
    let shifts = [shift, if new_input { state.prev_shift } else { !shift }];
    let shifts = &shifts[..if shifts[0] == shifts[1] { 1 } else { 2 }];

    let (heights, count) = poses(sc, may_sprint);
    let body = physics::inflate(player_box(&base, base.from), -1.0e-3, -1.0e-3, -1.0e-3);
    let buried = sc.colliding(body);
    for alternate in [false, true] {
        for &height in &heights[..count] {
            sc.ctx.height = height;
            let mut surfaces = Surfaces::default();
            for h in hyps {
                starts(state, &base, *h, wide.velocities, buf);
                if buried {
                    dig_out(buf);
                }
                for ground in [true, false] {
                    if h.ground.is_some_and(|g| g != ground) {
                        continue;
                    }
                    let mut surface = surfaces.get(sc, ground);
                    surface.stuck = wide.stuck.or(surface.stuck);
                    let fluid = surface.in_water || surface.in_lava;
                    for &(start, used) in buf.iter() {
                        let tiny = |c: f64| c != 0.0 && c.abs() < STOP;
                        let close = |c: f64| (c.abs() - STOP).abs() < 2.0e-4;
                        let v = start.vel;
                        let stops: &[(bool, f64)] = if v.into_iter().any(close) {
                            &[
                                (true, STOP),
                                (false, STOP),
                                (true, STOP - 2.0e-4),
                                (true, STOP + 2.0e-4),
                                (false, STOP - 2.0e-4),
                                (false, STOP + 2.0e-4),
                            ]
                        } else if fluid || tiny(v[0]) || tiny(v[2]) {
                            &[(true, STOP), (false, STOP)]
                        } else {
                            &[(true, STOP)]
                        };
                        for &shift in shifts {
                            let mut rules = rules_of(&base, ground, shift);
                            // The exact release of each rule change is not known either.
                            rules.new_collision ^= alternate;
                            rules.late_effects ^= alternate;
                            for &(forward, strafe, ahead) in &inputs {
                                let s = base.sprinting;
                                for (sprint, fast_ground) in [(s, s), (s, !s), (!s, s), (!s, !s)] {
                                    // Sprinting needs the forward key; only the speed
                                    // attribute outlives it, by one tick on the ground.
                                    if ((sprint || fast_ground) && !may_sprint)
                                        || (sprint && !ahead && !surface.in_water)
                                        || (fast_ground != sprint && !ground)
                                        || (fast_ground && !sprint && !ahead && !state.prev_sprint)
                                    {
                                        continue;
                                    }
                                    for jump in [false, true] {
                                        // In the air the key only matters next to a ladder.
                                        if jump && !(ground || fluid || climbs || base.was_in_powder_snow) {
                                            continue;
                                        }
                                        for swimming in [false, true] {
                                            if swimming && !(sprint && surface.in_water) {
                                                continue;
                                            }
                                            for &(joint_stop, stop_below) in stops {
                                                let tick = Tick {
                                                    vel: start.vel,
                                                    // Without key packets a released jump key
                                                    // goes unnoticed.
                                                    delay: if new_input { h.delay - wide.idle } else { 0 },
                                                    choice: InputChoice {
                                                        forward,
                                                        strafe,
                                                        jump,
                                                        sprint,
                                                    },
                                                    fast_ground,
                                                    swimming,
                                                    sinking: shift,
                                                    joint_stop,
                                                    stop_below,
                                                    slack: wide.slack,
                                                    rules,
                                                };
                                                try_tick(sc, &surface, &tick, start.applied, used, best);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if best.matched() {
            break;
        }
    }
    sc.ctx.height = base.height;
}

/// Buffers reused between moves.
#[derive(Default)]
pub struct Scratch {
    boxes: Vec<(Aabb, Cell)>,
    starts: Vec<(Hyp, bool)>,
}

fn delta(ctx: &MoveContext<'_>) -> [f64; 3] {
    [
        ctx.to[0] - ctx.from[0],
        ctx.to[1] - ctx.from[1],
        ctx.to[2] - ctx.from[2],
    ]
}

/// The states after a tick whose movement was accepted without a replay.
fn accept_free(state: &mut PlayerPredictState, vels: &[[f64; 3]]) {
    let applied = state.next_seq;
    let hyps: Vec<Hyp> = vels
        .iter()
        .map(|&vel| Hyp {
            vel,
            ground: None,
            delay: 0,
            applied,
        })
        .collect();
    // Velocities the client has not answered yet may still be on the way.
    let unconfirmed = state
        .pending_velocities
        .iter()
        .find(|p| !p.confirmed)
        .map_or(applied, |p| p.seq - 1);
    let hyps: Vec<Hyp> = hyps
        .into_iter()
        .map(|h| Hyp {
            applied: unconfirmed,
            ..h
        })
        .collect();
    state.set_hyps(&hyps);
}

/// After a flying tick (`Player.travel`) and after an ordinary airborne one.
fn after_flight(d: [f64; 3]) -> [[f64; 3]; 2] {
    let (x, z) = (d[0] * BASE_DRAG, d[2] * BASE_DRAG);
    [[x, d[1] * 0.6, z], [x, (d[1] - GRAVITY) * VERTICAL_DRAG, z]]
}

/// Whether a sneaking player at `ctx.from` could be held back by an edge.
fn at_edge(sc: &mut Scene<'_>) -> bool {
    let bb = player_box(&sc.ctx, sc.ctx.from);
    [(0.3, 0.3), (0.3, -0.3), (-0.3, 0.3), (-0.3, -0.3)]
        .into_iter()
        .any(|(x, z)| back_off(sc, bb, [x, -GRAVITY, z], true, true) != [x, -GRAVITY, z])
}

/// Replays one client tick. `others` counts players and mobs that could push this player
/// (only asked when nothing else explains the move); `idle` is how many ticks may have
/// passed without a packet.
pub fn predict(
    state: &mut PlayerPredictState,
    ctx: &MoveContext<'_>,
    lag: &Lag,
    idle: i32,
    others: impl FnOnce() -> usize,
    scratch: &mut Scratch,
) -> PredictResult {
    let env = Env::of(ctx);
    if let Some(old) = state.env
        && old != env
    {
        // Attributes and effects are sent during the next tick at the latest.
        state.old_env.push_back(OldEnv {
            env: old,
            until: lag.sent + 2,
            since: ctx.now_nanos,
            spare: 1,
        });
        if state.old_env.len() > 4 {
            state.old_env.pop_front();
        }
    }
    state.env = Some(env);
    state.using_item.update(ctx.using_item, lag.sent);
    state.gliding.update(ctx.gliding, lag.sent);
    let confirmed = state.confirmed_tick;
    state.old_env.retain_mut(|o| {
        if confirmed < o.until {
            return ctx.now_nanos.saturating_sub(o.since) < 10_000_000_000;
        }
        o.spare = o.spare.wrapping_sub(1);
        o.spare == 0
    });

    let mut result = PredictResult {
        offset: 0.0,
        used_server_velocity: false,
        missed_knockback: false,
        knockback_offset: 0.0,
        max_slowed_horiz: f64::INFINITY,
        ground_spoof: false,
        entered_block: false,
    };
    if ctx.flying || ctx.game_mode == 3 {
        accept_free(state, &after_flight(delta(ctx)));
        state.initialized = true;
        finish_tick(state, ctx);
        return result;
    }
    if !state.initialized {
        state.initialized = true;
        if ctx.was_on_ground {
            state.vel = [0.0, -0.0784, 0.0];
        }
    }

    let mut best = Best::new(state);
    let mut sc = Scene::new(*ctx, &[], false, std::mem::take(&mut scratch.boxes));
    let buf = &mut scratch.starts;
    search_likely(&mut sc, state, state.last_choice, &mut best, buf);
    if !best.matched()
        && let Some(ctx) = warm(ctx).filter(|c| state.off_block > 0 || off_block(c))
    {
        // The keys are as good as known; only the speed is not.
        let frosted = std::mem::replace(&mut sc.ctx, ctx);
        search_likely(&mut sc, state, state.last_choice, &mut best, buf);
        sc.ctx = frosted;
    }

    let wide = Wide {
        velocities: Velocities::Confirmed,
        slack: 0.0,
        idle: 0,
        stuck: None,
    };
    // Without key packets, several key states explain a move that ends at an edge, under a low
    // ceiling (a jump that goes nowhere) or on a ladder, where a held jump key lifts the
    // player one tick later.
    let unclear = state.last_input_flags.is_none()
        && (on_climbable_at(&sc, ctx.to, ctx.gliding)
            || ctx.was_in_powder_snow
            // Swimming against a wall lifts the player out (`jumpOutOfFluid`).
            || fluid_height(&sc, player_box(ctx, ctx.from), false).0
            || (ctx.was_on_ground && sc.low_ceiling(ctx.from, 0.42))
            || ((ctx.sneaking || state.prev_shift) && at_edge(&mut sc)));
    // Nor does it show whether the player stood while it was launched without any input.
    let unclear = unclear || state.hyps().any(|h| h.ground.is_none());
    // Falling in one world can look like walking or jumping in the other.
    let shifting = lag.changed_near(state.settled_tick, cell(ctx.from), 3);
    let known_keys = best.matched() && !unclear && !shifting;
    if !known_keys {
        let mut hyps: Vec<Hyp> = state.hyps().collect();
        for i in 0..hyps.len() {
            if hyps[i].vel[1].abs() < 1.0E-6 && hyps[i].ground.unwrap_or(ctx.was_on_ground) {
                let mut h = hyps[i];
                h.vel[1] = -0.0784;
                hyps.push(h);
            }
        }
        search_all(&mut sc, state, &hyps, wide, &mut best, buf);

        let mut others = Some(others);
        if !best.matched() || shifting {
            // The client may still act on older effects, equipment and blocks.
            let worlds = lag.old_worlds(state.settled_tick, cell(ctx.from));
            let fresh = state
                .teleported_at
                .is_some_and(|t| ctx.now_nanos.saturating_sub(t) < 5_000_000_000);
            let views = state.views(ctx);
            let mut boxes = sc.into_buffer();
            for (w, world) in std::iter::once(&[][..])
                .chain(worlds.iter().map(Vec::as_slice))
                .enumerate()
            {
                for (v, view) in views.iter().enumerate() {
                    if w + v == 0 {
                        continue;
                    }
                    let explained = best.matched();
                    let mut old = Scene::new(*view, world, false, boxes);
                    search_all(&mut old, state, &hyps, wide, &mut best, buf);
                    boxes = old.into_buffer();
                    if !explained && best.matched() {
                        best.world = w;
                        if ctx.using_item && !view.using_item {
                            state.unslowed += 1.25;
                        }
                    }
                }
                // The other views of this world count too: they differ in what comes next.
                if best.matched() && !shifting {
                    break;
                }
            }
            if !best.matched() && fresh {
                // `travelInAir` without a chunk: a constant slow fall.
                let falling: Vec<Hyp> = hyps
                    .iter()
                    .map(|h| Hyp {
                        vel: [h.vel[0], -0.1 * VERTICAL_DRAG, h.vel[2]],
                        ground: Some(false),
                        ..*h
                    })
                    .collect();
                let mut fall = Best::new(state);
                let mut empty = Scene::new(*ctx, &[], true, boxes);
                search_all(&mut empty, state, &falling, wide, &mut fall, buf);
                boxes = empty.into_buffer();
                if fall.matched() {
                    best = fall;
                }
            }
            if !best.matched()
                && let Some(left) = state.left
            {
                let mut here = Scene::new(*ctx, &[], false, boxes);
                let stuck = stuck_at(&here, left);
                if stuck.is_some() {
                    search_all(&mut here, state, &hyps, Wide { stuck, ..wide }, &mut best, buf);
                }
                boxes = here.into_buffer();
            }
            // Ticks that moved less than the client reports.
            let mut rest = hyps.clone();
            if idle > 0 && ctx.was_on_ground {
                // Standing on something, even if it is gone by now.
                rest.push(Hyp {
                    vel: [0.0, -GRAVITY * VERTICAL_DRAG, 0.0],
                    ground: Some(true),
                    ..hyps[0]
                });
            }
            for i in 1..=idle {
                if best.matched() {
                    break;
                }
                let mut still = Best::new(state);
                let mut here = Scene::new(MoveContext { to: ctx.from, ..*ctx }, &[], false, boxes);
                // Server velocities did not arrive before the player started moving.
                let waiting = Wide {
                    idle: i,
                    velocities: Velocities::Ignored,
                    ..wide
                };
                search_all(&mut here, state, &rest, waiting, &mut still, buf);
                boxes = here.into_buffer();
                still.fits.retain(|h| {
                    !rest
                        .iter()
                        .any(|r| r.ground == h.ground && r.applied == h.applied && dist(r.vel, h.vel) < MATCH)
                });
                if i > 1 && still.fits.is_empty() {
                    break;
                }
                rest.extend(still.fits);
                let mut now = Scene::new(*ctx, &[], false, boxes);
                search_all(&mut now, state, &rest, Wide { idle: i, ..wide }, &mut best, buf);
                boxes = now.into_buffer();
            }
            if !best.matched()
                && let Some(others) = others.take()
            {
                let n = others().min(3);
                if n > 0 {
                    let pushed = Wide {
                        slack: PUSH * n as f64,
                        ..wide
                    };
                    for (w, world) in std::iter::once(&[][..])
                        .chain(worlds.iter().map(Vec::as_slice))
                        .enumerate()
                    {
                        let mut near = Scene::new(*ctx, world, false, boxes);
                        search_all(&mut near, state, &rest, pushed, &mut best, buf);
                        boxes = near.into_buffer();
                        if best.matched() {
                            best.world = w;
                            break;
                        }
                    }
                }
            }
            if !best.matched() {
                boxes = unexplained(state, ctx, &hyps, wide, &mut best, &mut result, boxes, buf);
            }
            let world = best.world.checked_sub(1).map_or(&[][..], |w| &worlds[w]);
            sc = Scene::new(*ctx, world, false, boxes);
            finish(state, ctx, lag, &mut sc, &best, &mut result, worlds.is_empty());
            scratch.boxes = sc.into_buffer();
            finish_tick(state, ctx);
            return result;
        }
    }
    let mut boxes = sc.into_buffer();
    // Gravity, levitation and drag act after the position is settled: when the client may
    // still use older effects, this move does not tell which, but the next one will.
    if !state.old_env.is_empty() || confirmed < state.gliding.other_until {
        let choice = best.choice;
        for view in state.views(ctx).iter().skip(1) {
            let mut old = Scene::new(*view, &[], false, boxes);
            if known_keys {
                search_likely(&mut old, state, choice, &mut best, buf);
            } else {
                let hyps: Vec<Hyp> = state.hyps().collect();
                search_all(&mut old, state, &hyps, wide, &mut best, buf);
            }
            boxes = old.into_buffer();
        }
    }
    let mut sc = Scene::new(*ctx, &[], false, boxes);
    finish(state, ctx, lag, &mut sc, &best, &mut result, true);
    scratch.boxes = sc.into_buffer();
    finish_tick(state, ctx);
    result
}

/// Nothing the client can do on its own explains the move: exceptions with their own limits,
/// then knockback that was not taken.
#[allow(clippy::too_many_arguments)]
fn unexplained<'a>(
    state: &mut PlayerPredictState,
    ctx: &MoveContext<'a>,
    hyps: &[Hyp],
    wide: Wide,
    best: &mut Best,
    result: &mut PredictResult,
    boxes: Vec<(Aabb, Cell)>,
    buf: &mut Vec<(Hyp, bool)>,
) -> Vec<(Aabb, Cell)> {
    let d = delta(ctx);
    let speed = |v: [f64; 3]| horizontal2(v).sqrt();
    let free = |best: &mut Best, state: &mut PlayerPredictState, vels: &[[f64; 3]]| {
        accept_free(state, vels);
        best.offset = 0.0;
        best.fits = state.hyps().collect();
        best.hyp = best.fits[0];
    };
    // Flight the server ended or refused goes on until the client hears about it.
    let flies = state.may_fly_until_told() || state.old_env.iter().any(|o| o.env.flying);
    if flies && speed(d) <= (speed(state.vel) + 0.2).max(1.2) && d[1].abs() <= state.vel[1].abs() + 0.6 {
        free(best, state, &after_flight(d));
        return boxes;
    }
    // Riptide: the client launches itself (up to 3 blocks per tick) and bounces off targets.
    let v = state.vel;
    let limit = 3.3 + (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if ctx.spin_ticks > 0 && dist(ctx.from, ctx.to) <= limit {
        let mut vels = vec![after_flight(d)[1]];
        vels.push(vels[0].map(|c| c * -0.2));
        vels.push(d);
        free(best, state, &vels);
        return boxes;
    }

    let mut sc = Scene::new(*ctx, &[], false, boxes);
    if new_bounce(&mut sc, state, d) {
        free(best, state, &after_flight(d)[1..]);
        return sc.into_buffer();
    }
    let owed = state
        .pending_velocities
        .iter()
        .rev()
        .find(|p| p.confirmed)
        .map_or(0, |p| p.seq);
    if hyps.iter().all(|h| h.applied < owed) && best.offset > 0.05 {
        let mut without = Best::new(state);
        let ignored = Wide {
            velocities: Velocities::Ignored,
            ..wide
        };
        search_all(&mut sc, state, hyps, ignored, &mut without, buf);
        if without.offset < best.offset {
            result.missed_knockback = true;
            result.knockback_offset = best.offset;
            *best = without;
            // Ignored once is enough: do not report the same velocity again.
            best.hyp.applied = best.hyp.applied.max(owed);
            for f in &mut best.fits {
                f.applied = f.applied.max(owed);
            }
        }
    }
    if ctx.using_item {
        let accel =
            ctx.unfrosted_speed.unwrap_or(ctx.move_speed) * SPRINT_SPEED * ITEM_USE_SPEED_MULTIPLIER * 1.1;
        result.max_slowed_horiz = state.hyps().map(|h| speed(h.vel)).fold(0.0, f64::max) + accel;
    }
    sc.into_buffer()
}

/// Stores the outcome and checks what the replay alone does not: the ground flag and blocks.
fn finish(
    state: &mut PlayerPredictState,
    ctx: &MoveContext<'_>,
    lag: &Lag,
    sc: &mut Scene<'_>,
    best: &Best,
    result: &mut PredictResult,
    one_world: bool,
) {
    result.offset = best.offset;
    result.used_server_velocity = best.used_velocity;
    let grounded = if best.matched() {
        best.fits.iter().any(|h| h.ground != Some(false))
    } else {
        false
    };
    let near = || !one_world || lag.changed_near(state.settled_tick, cell(ctx.to), 2);
    if ctx.on_ground && !grounded && !sc.supported(ctx.from, ctx.to, 0.05) && !near() {
        result.ground_spoof = true;
    }
    // Collisions stop a client exactly at a surface. Any overlap it reports itself is wrong,
    // and from then on vanilla would let it walk on through the block.
    let shrunk = |pos: [f64; 3], height: f64| {
        physics::inflate(physics::entity_box(pos, 0.6, height), -1.0e-6, -1.0e-6, -1.0e-6)
    };
    let enters = |sc: &mut Scene<'_>, height: f64| {
        sc.colliding(shrunk(ctx.to, height)) && !sc.colliding(shrunk(ctx.from, height))
    };
    result.entered_block = !ctx.gliding && enters(sc, ctx.height) && !near() && {
        // Not when only the head of a pose the client has already left is in the way.
        let (heights, count) = poses(sc, ctx.sprinting || state.prev_sprint);
        let lowest = heights[..count].iter().copied().fold(ctx.height, f64::min);
        enters(sc, lowest)
    };

    state.last_choice = best.choice.or(state.last_choice);
    if best.matched() {
        // The closest one first; the list may have been full before it was found.
        let closest = |h: &Hyp| h.vel == best.hyp.vel && h.ground == best.hyp.ground;
        let mut hyps = vec![best.hyp];
        hyps.extend(best.fits.iter().filter(|h| !closest(h)));
        if ctx.on_ground && !grounded && sc.supported(ctx.from, ctx.to, 1.0e-3) {
            // It really stands there: an unreported tick came first, so it already touched
            // the ground in this one.
            hyps.push(Hyp {
                vel: [best.hyp.vel[0], -GRAVITY * VERTICAL_DRAG, best.hyp.vel[2]],
                ground: Some(true),
                ..best.hyp
            });
        }
        state.set_hyps(&hyps);
    } else {
        let mut h = best.hyp;
        h.ground = None;
        // A small error has been counted; the client's real speed goes on from where it is,
        // so do not count its consequences again on every following tick. Only for rare
        // errors: a steady one is a cheat, and its speed must not become the new normal.
        let d = delta(ctx);
        let mut real = h;
        if best.offset > 0.001 && f64::from(state.forgiven) + best.offset < 0.05 {
            state.forgiven += best.offset as f32;
            real.vel[0] = d[0] * BASE_DRAG;
            real.vel[2] = d[2] * BASE_DRAG;
        }
        let both = [h, real];
        state.set_hyps(&both[..if real.vel == h.vel { 1 } else { 2 }]);
    }
}

fn finish_tick(state: &mut PlayerPredictState, ctx: &MoveContext<'_>) {
    state.attacks = 0;
    state.last_pos = ctx.to;
    state.settled_tick = state.confirmed_tick;
    state.left = None;
    state.prev_shift = shift_key(state, ctx);
    state.prev_sprint = ctx.sprinting;
    state.sprint_seen |= ctx.sprinting;
    state.prev_rot = Some((ctx.yaw, ctx.pitch));
    state.unslowed = (state.unslowed - 0.25).max(0.0);
    state.forgiven = (state.forgiven - 0.0002).max(0.0);
    if ctx.unfrosted_speed.is_some() || state.off_block > 0 {
        state.off_block = if off_block(ctx) {
            2
        } else {
            state.off_block.saturating_sub(1)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn predict_step(st: &mut PlayerPredictState, ctx: &MoveContext<'_>) -> PredictResult {
        predict(st, ctx, &Lag::default(), 0, || 0, &mut Scratch::default())
    }

    fn scene<'a>(ctx: &MoveContext<'a>) -> Scene<'a> {
        Scene::new(*ctx, &[], false, Vec::new())
    }

    fn apply(sc: &mut Scene<'_>, bb: Aabb, delta: [f64; 3], surface: &SurfaceProps) -> MoveState {
        let rules = rules_of(&sc.ctx, sc.ctx.was_on_ground, sc.ctx.sneaking);
        apply_move(sc, bb, delta, surface, rules, 0.0, f64::MAX).unwrap()
    }

    fn simulate_candidate(
        sc: &mut Scene<'_>,
        surface: &SurfaceProps,
        vel: [f64; 3],
        choice: InputChoice,
        delay: i32,
    ) -> ([f64; 3], [f64; 3], i32) {
        let tick = Tick {
            vel,
            delay,
            choice,
            fast_ground: choice.sprint,
            swimming: false,
            sinking: false,
            joint_stop: true,
            stop_below: STOP,
            slack: 0.0,
            rules: rules_of(&sc.ctx, sc.ctx.was_on_ground, sc.ctx.sneaking),
        };
        let r = replay(sc, surface, &tick, f64::MAX).unwrap();
        (r.pos, r.vel, r.delay)
    }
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
            sneaking_speed: 0.3,
            nearby_mobs: 0,
            move_speed: 0.1,
            unfrosted_speed: None,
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
    fn a_waterfall_behind_the_wall_does_not_keep_a_swimmer_in() {
        let b = table();
        let mut w = flat_world();
        let water = b
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for z in 0..=3 {
            w.set_block(0, 64, z, water, b);
            w.set_block(1, 64, z, water, b);
            // The player's side is open above the water; it runs down beside the box.
            w.set_block(2, 64, z, b.state("minecraft:stone", &[]).unwrap(), b);
            w.set_block(2, 65, z, water, b);
            w.set_block(2, 66, z, water, b);
        }
        // The tick that reaches the wall ends with `jumpOutOfFluid`.
        let mut st = state([0.1, 0.0, 0.0], 0);
        let mut c = make_ctx(&w, [1.65, 64.5, 1.5], [1.7, 64.5, 1.5], false);
        c.in_water = true;
        predict_step(&mut st, &c);
        assert_eq!(st.vel[1], 0.3_f32 as f64);
    }

    #[test]
    fn a_swimmer_who_sneaks_sinks_at_full_speed() {
        let b = table();
        let mut w = flat_world();
        let water = b
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for x in 0..=3 {
            for y in 64..=72 {
                for z in 0..=3 {
                    w.set_block(x, y, z, water, b);
                }
            }
        }
        let from = [1.5, 68.0, 1.5];
        let input = INPUT_FRICTION * (0.02_f32 as f64);
        let sink = -(0.04_f32 as f64);
        // `Player.travel` pulls the sinking swimmer towards the level view: vy += (0 - vy) * 0.06.
        let to = [1.5, 68.0 + sink * 0.94, 1.5 + input];
        let keys = 1 | PlayerInput::SPRINT | PlayerInput::SHIFT;
        let offset = |sprinting| {
            let mut st = state([0.0; 3], keys);
            (st.prev_shift, st.prev_sprint) = (true, sprinting);
            let mut c = make_ctx(&w, from, to, false);
            (c.in_water, c.sprinting, c.sneaking) = (true, sprinting, true);
            predict_step(&mut st, &c).offset
        };
        assert!(offset(true) < 1.0e-9, "offset {}", offset(true));
        assert!(offset(false) > 0.01, "a crouching diver stays slow");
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
        let mut sc = scene(&c);
        let surface = surface_props(&mut sc, c.was_on_ground);
        let bb = physics::entity_box(from, 0.6, 1.8);
        let st = apply(&mut sc, bb, [0.4, -0.0784, 0.0], &surface);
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
        let mut sc = scene(&c);
        let surface = surface_props(&mut sc, c.was_on_ground);
        let bb = physics::entity_box(from, 0.6, 1.8);
        // Moving -0.6 from 64.5 collides with the slime top at 64.0 and clips to -0.5.
        let st = apply(&mut sc, bb, [0.0, -0.6, 0.0], &surface);
        assert!((st.movement[1] + 0.5).abs() < 1.0e-12, "{:?}", st.movement);
        assert!(
            (st.entity_delta[1] - 0.6).abs() < 1.0e-12,
            "slime bounce: {:?}",
            st.entity_delta
        );

        let mut sneaking = make_ctx(&w, from, [0.5, 64.0, 0.5], false);
        sneaking.sneaking = true;
        let mut sc = scene(&sneaking);
        let surface2 = surface_props(&mut sc, sneaking.was_on_ground);
        let st2 = apply(&mut sc, bb, [0.0, -0.6, 0.0], &surface2);
        assert_eq!(st2.entity_delta[1], 0.0, "sneaking suppresses the bounce");
    }

    #[test]
    fn higher_bed_bounce_is_accepted_from_26_2_clients_only() {
        let b = table();
        let mut w = flat_world();
        let bed = b.state("minecraft:red_bed", &[]).unwrap();
        w.set_block(0, 64, 0, bed, b);
        // Landed with -0.8: 1.21.11 bounces with 0.66 of it, 26.2 with a little more.
        let after = |f: f64| (0.8 * f - GRAVITY) * VERTICAL_DRAG;
        let from = [0.5, 64.5625, 0.5];
        let offset = |version, rise: f64| {
            let mut c = make_ctx(&w, from, [0.5, from[1] + rise, 0.5], false);
            c.version = version;
            c.on_ground = false;
            predict_step(&mut state([0.0, after(0.66), 0.0], 0), &c).offset
        };
        assert!(offset(ProtocolVersion::V774, after(0.75)) > 0.01);
        assert_eq!(offset(ProtocolVersion::V776, after(0.75)), 0.0);
        assert_eq!(
            offset(ProtocolVersion::V779, after(0.66)),
            0.0,
            "the old factor still fits"
        );
        assert!(
            offset(ProtocolVersion::V779, 1.2) > 0.1,
            "not higher than the fall"
        );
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
        assert_eq!(jump_factor_at(&mut scene(&c), from, true), 0.5_f32 as f64);
        assert_eq!(speed_factor_at(&mut scene(&c), from, true), 0.4_f32 as f64);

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
        let scaf = surface_props(&mut scene(&scaf_ctx), false);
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
        let (x, y) = modify_input(1.0, 1.0, false, None, true);
        let diag = std::f64::consts::FRAC_1_SQRT_2;
        assert!((x - diag).abs() < 1.0e-12, "x {x}");
        assert!((y - diag).abs() < 1.0e-12, "y {y}");

        // Single axis stays at 0.98; square movement only rescales diagonals.
        let (x, y) = modify_input(0.0, 1.0, false, None, true);
        assert_eq!(x, 0.0);
        assert_eq!(y, 0.98_f32 as f64);

        // Sneaking diagonal: each axis 0.98 * 0.3 = 0.294, length 0.294 * sqrt(2).
        // distanceToUnitSquare = sqrt(2), modifiedLength = 0.588, per-axis 0.41578.
        let sneak = 0.98_f32 as f64 * 0.3_f32 as f64;
        let (sx, sy) = modify_input(1.0, 1.0, false, Some(0.3_f32 as f64), true);
        let expect = sneak * std::f64::consts::SQRT_2;
        assert!((sx - expect).abs() < 1.0e-12, "sx {sx}");
        assert!((sy - expect).abs() < 1.0e-12, "sy {sy}");
        // Below 1.21.2 the sneak diagonal was only scaled, not squared off.
        let (lx, ly) = modify_input(1.0, 1.0, false, Some(0.3_f32 as f64), false);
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
        assert!(on_climbable_at(&scene(&c), from, false));
        // Fall flying does not disable trapdoors (only CAN_GLIDE_THROUGH blocks).
        assert!(on_climbable_at(&scene(&c), from, true));

        // Mismatched facing: not usable as a ladder.
        let open_south = b
            .state(
                "minecraft:oak_trapdoor",
                &[("open".into(), "true".into()), ("facing".into(), "south".into())],
            )
            .unwrap();
        w.set_block(0, 65, 0, open_south, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&scene(&c), from, false));

        // Closed trapdoor: not climbable.
        let closed_north = b
            .state(
                "minecraft:oak_trapdoor",
                &[("open".into(), "false".into()), ("facing".into(), "north".into())],
            )
            .unwrap();
        w.set_block(0, 65, 0, closed_north, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&scene(&c), from, false));

        // Open trapdoor without a ladder below: not climbable.
        let stone = b.state("minecraft:stone", &[]).unwrap();
        w.set_block(0, 64, 0, stone, b);
        w.set_block(0, 65, 0, open_north, b);
        let c = make_ctx(&w, from, from, false);
        assert!(!on_climbable_at(&scene(&c), from, false));

        // Vines in CAN_GLIDE_THROUGH stop being climbable while fall flying.
        let vine = b.state("minecraft:vine", &[]).unwrap();
        w.set_block(4, 65, 0, vine, b);
        let vine_from = [4.5, 65.0, 0.5];
        let c_vine = make_ctx(&w, vine_from, vine_from, false);
        assert!(on_climbable_at(&scene(&c_vine), vine_from, false));
        assert!(!on_climbable_at(&scene(&c_vine), vine_from, true));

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
        let mut sc = scene(&c);
        let surface = surface_props(&mut sc, c.was_on_ground);
        assert!(surface.climbable);
        let choice = InputChoice {
            forward: 0.0,
            strafe: 0.0,
            jump: false,
            sprint: false,
        };
        let (pos, vel, _) = simulate_candidate(&mut sc, &surface, [0.5, 0.1, 0.5], choice, 0);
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
        let mut sc = scene(&c);
        let surface = surface_props(&mut sc, c.was_on_ground);
        let (pos, vel, _) = simulate_candidate(&mut sc, &surface, [0.3, 0.0, 0.0], choice, 0);
        assert!(pos == from, "blocked x keeps the position: {pos:?}");
        assert!(
            (vel[1] - (0.2 - GRAVITY) * VERTICAL_DRAG).abs() < 1.0e-12,
            "ladder lift vel {vel:?}"
        );
    }
}
