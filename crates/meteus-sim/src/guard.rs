//! The anticheat seam. `meteus-guard` (P7) implements [`Guard`]; instances call it at the
//! points Grim hooks today, with the server's own state instead of a per-player world copy.
//!
//! Transactions: when the guard asks for them, every player gets a `ping` at the end of each
//! tick; the matching `pong` tells the guard which server state the client has applied. All
//! velocity the server gives a player goes through `Instance::set_velocity`, so the guard's
//! movement prediction knows it (no "exempt" calls as with Grim).

use mc_data::blocks::{BlockState, BlockTable};
use mc_proto::ProtocolVersion;
use mc_world::chunk::World;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Accept,
    /// Put the player back where the server last accepted them.
    Setback,
}

/// Full player movement snapshot passed to [`Guard::movement_ctx`].
#[derive(Clone, Copy)]
pub struct MoveContext<'a> {
    pub player: Uuid,
    pub version: ProtocolVersion,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub was_on_ground: bool,
    /// What the client last reported (`START_SPRINTING`/`STOP_SPRINTING`). After a sprint hit
    /// the server stops counting the player as sprinting while the client may run on.
    pub sprinting: bool,
    pub sneaking: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub gliding: bool,
    pub game_mode: u8,
    /// Using an item that slows the client down (spears do not).
    pub using_item: bool,
    /// `Attributes.SNEAKING_SPEED` (0.3, more with Swift Sneak).
    pub sneaking_speed: f64,
    /// Mobs close enough to push the player.
    pub nearby_mobs: usize,
    pub move_speed: f64,
    /// `move_speed` without the slowdown of freezing, while there is one. The client drops
    /// that part whenever it is not above a block.
    pub unfrosted_speed: Option<f64>,
    pub jump_boost_amp: Option<u8>,
    pub speed_amp: Option<u8>,
    pub slowness_amp: Option<u8>,
    pub slow_falling: bool,
    pub levitation_amp: Option<u8>,
    pub spin_ticks: i32,
    pub in_water: bool,
    pub in_lava: bool,
    /// `LivingEntity.hasEffect(MobEffects.DOLPHINS_GRACE)`.
    pub dolphins_grace: bool,
    /// `Attributes.WATER_MOVEMENT_EFFICIENCY` (Depth Strider etc.) attribute sum.
    pub water_movement_efficiency: f64,
    /// `LivingEntity.hasEffect(MobEffects.WEAVING)` (cobweb slow is halved).
    pub has_weaving: bool,
    /// `PowderSnowBlock.canEntityWalkOnPowderSnow` (leather boots for players).
    pub can_walk_on_powder_snow: bool,
    /// `Entity.wasInPowderSnow` (the previous tick's `isInPowderSnow`).
    pub was_in_powder_snow: bool,
    /// `Entity.fallDistance` at the start of the tick (`> 2.5` selects powder snow's
    /// falling collision shape).
    pub fall_distance: f64,
    pub eye_height: f64,
    pub height: f64,
    pub world: &'a World,
    pub blocks: &'a BlockTable,
    pub now_nanos: u64,
}

/// Full melee attack snapshot passed to [`Guard::attack`].
pub struct AttackContext<'a> {
    pub attacker: Uuid,
    pub target: Uuid,
    pub attacker_eye: [f64; 3],
    pub target_box: crate::physics::Aabb,
    pub creative: bool,
    pub reach_attribute: f64,
    pub world: &'a World,
    pub blocks: &'a BlockTable,
}

/// Anticheat alert emitted for staff notification and auditing.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardAlert {
    pub player: Uuid,
    pub check: String,
    pub vl: f64,
    pub verbose: String,
    pub setback: bool,
    pub cancelled: bool,
}

pub trait Guard: Send {
    /// A position/rotation from the client, before the server applies it.
    fn movement(&mut self, _player: Uuid, _from: [f64; 3], _to: [f64; 3], _on_ground: bool) -> Verdict {
        Verdict::Accept
    }

    /// Rich movement check with full server world, physics, and effect context.
    fn movement_ctx(&mut self, ctx: &MoveContext<'_>) -> Verdict {
        self.movement(ctx.player, ctx.from, ctx.to, ctx.on_ground)
    }

    /// Client 1.21.2+ (`V768+`) input flags (`PlayServerboundPlayerInput`).
    fn player_input(&mut self, _player: Uuid, _flags: u8) {}

    /// A serverbound packet from `player` arrived at `now_nanos` (the owning instance's
    /// monotonic clock). Lets checks that run outside movement packets (Reach, ClientBrand)
    /// decay their VL against the real packet time instead of the last movement time.
    fn packet_time(&mut self, _player: Uuid, _now_nanos: u64) {}

    /// Melee attack check (`false` = cancel hit).
    fn attack(&mut self, _ctx: &AttackContext<'_>) -> bool {
        true
    }

    /// Digging or placing at `pos` (`false` = refuse, the block is resent).
    fn block_action(&mut self, _player: Uuid, _pos: mc_types::BlockPos) -> bool {
        true
    }

    /// The server set the player's velocity (knockback, launch pads, explosions).
    fn velocity(&mut self, _player: Uuid, _velocity: [f64; 3], _transaction: Option<i32>) {}

    /// An explosion packet adds `delta` to the client's own velocity; the server's own value
    /// becomes `velocity`.
    fn impulse(&mut self, player: Uuid, _delta: [f64; 3], velocity: [f64; 3], transaction: Option<i32>) {
        self.velocity(player, velocity, transaction);
    }

    /// A rocket attached to a gliding player ticked and gave it `velocity`. The client
    /// simulates its copy of the rocket itself, so nothing is sent.
    fn rocket_boost(&mut self, player: Uuid, velocity: [f64; 3]) {
        self.velocity(player, velocity, None);
    }

    /// The client attacked something (whether or not the server accepts the attack).
    fn attack_sent(&mut self, _player: Uuid) {}

    /// The client switched its flight on or off; `accepted` is the server's decision.
    fn client_flight(&mut self, _player: Uuid, _flying: bool, _accepted: bool) {}

    /// A block changed. Players learn about it at the end of the running tick.
    fn block_changed(&mut self, _pos: mc_types::BlockPos, _old: BlockState, _new: BlockState) {}

    /// Server initiated a teleport to `pos` with `teleport_id`.
    fn on_teleport(&mut self, _player: Uuid, _pos: [f64; 3], _teleport_id: i32) {}

    /// Client acknowledged server teleport `teleport_id`.
    fn teleport_confirmed(&mut self, _player: Uuid, _teleport_id: i32) {}

    /// Client brand reported via `minecraft:brand`.
    fn client_brand(&mut self, _player: Uuid, _brand: &str) {}

    /// Whether players should get a transaction `ping` every tick.
    fn wants_transactions(&self) -> bool {
        false
    }

    /// The end-of-tick transaction `id` was sent to every player.
    fn transactions_sent(&mut self, _id: i32, _now_nanos: u64) {}

    /// The client answered transaction `id`.
    fn transaction(&mut self, _player: Uuid, _id: i32) {}

    /// Drains queued anticheat alerts.
    fn drain_alerts(&mut self) -> Vec<GuardAlert> {
        Vec::new()
    }

    fn player_left(&mut self, _player: Uuid) {}
}

/// No checks (development, and instances without anticheat).
pub struct NoGuard;

impl Guard for NoGuard {}
