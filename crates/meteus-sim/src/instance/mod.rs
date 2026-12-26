//! One instance: a world, the players in it, and (later) its game. Runs single-threaded on
//! the scheduler; everything here is plain `&mut self` code.

mod buckets;
mod changes;
#[cfg(test)]
mod changes_reference;
mod clouds;
mod combat;
#[cfg(test)]
mod combat_tests;
mod containers;
pub mod cosmetic;
mod crossbows;
pub mod cushions;
mod dragon;
mod drops;
mod experience;
mod explosion;
mod fire;
mod fireworks;
mod fishing;
mod fluids;
pub mod frost;
mod gliding;
mod mobs;
#[cfg(test)]
mod output_tests;
mod pairing;
mod pathfinding;
pub(crate) mod placement;
mod shapes;
mod signs;
mod spikes;
mod stations;
#[cfg(test)]
mod tests;
mod ticks;
pub use explosion::{Explosion, ExplosiveKind, Interaction};
pub use fire::load_flammable;
pub use fluids::FluidKind;
pub use region::RegionSnapshot;
mod projectiles;
mod random_ticks;
mod region;
mod riptide;
mod usage;
mod weather;
mod windcharge;

use crate::entity::{ITEM_TRACKING_RANGE, ItemEntity, merge_stacks, stacks_mergeable};
use crate::globals::Globals;
use crate::hooks::{self as hk, Event, LeaveReason, Registry, Setup};
use crate::hub::HubMsg;
use crate::item::ItemStack;
use crate::maps::MapStore;
use crate::menu::{ClickCx, Inventory, Menu, MenuKind, OFFHAND, Sync};
use crate::mining::Miner;
use crate::physics;
use crate::profile::SimProfile;
use crate::tracker::{EntityTracker, Movement, in_range};
use crate::{InMsg, Inbox, PlayerCarry};
use crossbeam_channel::Sender;
use crossbeam_queue::SegQueue;
use mc_data::blocks::BlockState;
use mc_nbt::{Compound, Tag};
use mc_proto::ProtocolVersion;
use mc_proto::buf::{Writer, pack_degrees};
use mc_proto::ids::PacketKind as K;
use mc_proto::packets::display::InitializeBorder;
use mc_proto::packets::inventory::*;
use mc_proto::packets::login::GameProfile;
use mc_proto::packets::play::*;
use mc_proto::packets::{Packet, decode, encode, split};
use mc_proto::{Direction, State};
use mc_types::BlockPos;
use mc_types::ChunkPos;
use mc_world::chunk::{Template, World};
use meteus_runtime::{InstanceId, Runnable};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

const KEEPALIVE_INTERVAL_TICKS: u64 = 300; // 15 s, like vanilla
const KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(30);

/// A fast, non-cryptographic hasher for the per-instance sets the tracker walks O(n²) times a
/// tick (pairing, `sendChanges`, chunk sends). Their keys are internal state, never chosen by a
/// client, so SipHash's HashDoS resistance buys nothing and only costs ~5x per lookup.
#[derive(Clone, Copy, Default)]
pub struct FastHasher(u64);

impl FastHasher {
    #[inline]
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            self.add(u64::from_le_bytes([
                c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7],
            ]));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut buf = [0u8; 8];
            buf[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(buf));
        }
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.add(u64::from(v));
    }
    #[inline]
    fn write_i32(&mut self, v: i32) {
        self.add(u64::from(v as u32));
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.add(v);
    }
    #[inline]
    fn write_i64(&mut self, v: i64) {
        self.add(v as u64);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.add(v as u64);
    }
}

/// `HashSet` with [`FastHasher`].
type FastSet<T> = HashSet<T, std::hash::BuildHasherDefault<FastHasher>>;
/// `HashMap` with [`FastHasher`].
type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FastHasher>>;

/// The players tracking an entity: looked up for every entity and player on every tick.
pub type Viewers = FastSet<Uuid>;

/// A dense bit set over player slots (`index in players`), used to mirror a player's
/// `seen_by` for O(1) membership tests in the per-tick tracking loops.
#[derive(Clone, Default)]
struct SlotSet {
    words: Vec<u64>,
    count: u32,
}

impl SlotSet {
    #[inline]
    fn contains(&self, i: usize) -> bool {
        self.words
            .get(i >> 6)
            .is_some_and(|w| w & (1u64 << (i & 63)) != 0)
    }

    #[inline]
    fn insert(&mut self, i: usize) {
        let word = i >> 6;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let bit = 1u64 << (i & 63);
        if self.words[word] & bit == 0 {
            self.words[word] |= bit;
            self.count += 1;
        }
    }

    #[inline]
    fn remove(&mut self, i: usize) {
        let Some(w) = self.words.get_mut(i >> 6) else {
            return;
        };
        let bit = 1u64 << (i & 63);
        if *w & bit != 0 {
            *w &= !bit;
            self.count -= 1;
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A player at slot `removed` left and the old tail (`last`) moved into its slot.
    fn remap_removed(&mut self, removed: usize, last: usize) {
        self.remove(removed);
        if last != removed && self.contains(last) {
            self.remove(last);
            self.insert(removed);
        }
    }
}

/// One packet encoded once per protocol version and shared by every recipient that tick:
/// the exact bytes each player would have encoded individually, without the per-recipient
/// buffer and `Arc` allocations.
#[derive(Default)]
struct VersionBodies {
    encoded: u16,
    bodies: [Option<Arc<Vec<u8>>>; ProtocolVersion::ALL.len()],
}

impl VersionBodies {
    fn get_with<P: Packet>(&mut self, v: ProtocolVersion, make: impl FnOnce() -> P) -> Option<Arc<Vec<u8>>> {
        let i = v.index();
        let bit = 1u16 << i;
        if self.encoded & bit == 0 {
            self.encoded |= bit;
            let p = make();
            let mut body = Vec::with_capacity(64);
            match encode(&p, v, &mut body) {
                Ok(()) => self.bodies[i] = Some(Arc::new(body)),
                Err(e) => tracing::warn!("not sent {}: {e}", P::KIND.name()),
            }
        }
        self.bodies[i].clone()
    }
}

/// Which chunks a client has and wants (vanilla `PlayerChunkSender` pacing).
struct ChunkView {
    center: ChunkPos,
    radius: i32,
    sent: FastSet<ChunkPos>,
    pending: FastSet<ChunkPos>,
    desired_per_tick: f32,
    quota: f32,
    unacked: i32,
    max_unacked: i32,
}

/// Vanilla `ChunkTrackingView.isWithinDistance` (cylindrical view, no outer ring).
fn in_view(center: ChunkPos, r: i32, x: i32, z: i32) -> bool {
    let dx = ((x - center.x).abs() - 1).max(0) as i64;
    let dz = ((z - center.z).abs() - 1).max(0) as i64;
    dx * dx + dz * dz < (r as i64) * (r as i64)
}

/// `Mth.wrapDegrees(float)`: the interaction packets carry the rotation that must be used
/// for their ray cast, even when the preceding movement packet has not been accepted yet.
fn wrap_degrees(value: f32) -> f32 {
    let mut wrapped = value % 360.0;
    if wrapped >= 180.0 {
        wrapped -= 360.0;
    }
    if wrapped < -180.0 {
        wrapped += 360.0;
    }
    wrapped
}

impl ChunkView {
    fn new(center: ChunkPos, radius: i32) -> Self {
        let mut v = Self {
            center,
            radius,
            sent: FastSet::default(),
            pending: FastSet::default(),
            desired_per_tick: 9.0,
            quota: 0.0,
            unacked: 0,
            max_unacked: 1,
        };
        v.fill();
        v
    }

    fn fill(&mut self) {
        let (c, r) = (self.center, self.radius);
        for x in c.x - r - 1..=c.x + r + 1 {
            for z in c.z - r - 1..=c.z + r + 1 {
                let p = ChunkPos::new(x, z);
                if in_view(c, r, x, z) && !self.sent.contains(&p) {
                    self.pending.insert(p);
                }
            }
        }
    }

    /// Moves the center; returns chunks the client must forget.
    fn recenter(&mut self, center: ChunkPos) -> Vec<ChunkPos> {
        self.center = center;
        let (c, r) = (center, self.radius);
        self.pending.retain(|p| in_view(c, r, p.x, p.z));
        let gone: Vec<ChunkPos> = self
            .sent
            .iter()
            .filter(|p| !in_view(c, r, p.x, p.z))
            .copied()
            .collect();
        for p in &gone {
            self.sent.remove(p);
        }
        self.fill();
        gone
    }
}

struct Player {
    carry: Box<PlayerCarry>,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    on_ground: bool,
    /// What other clients were last told (1/4096 block units, packed angles).
    /// Vanilla ServerEntity state for this player as seen by others.
    tracker: EntityTracker,
    /// Players currently tracking this player (they have its entity).
    seen_by: FastSet<Uuid>,
    /// `seen_by` by player slot, kept in sync by `track` and `remove` (dense, no hashing).
    seen_slots: SlotSet,
    /// The other direction: slots of the players this player tracks.
    tracks: SlotSet,
    /// Players who must not see this player (per-pair visibility; also hides from tab).
    hidden_from: FastSet<Uuid>,
    /// Shared entity flags (0x02 sneaking, 0x08 sprinting).
    flags: u8,
    sneaking: bool,
    sprinting: bool,
    /// The client's own sprint state. The server clears `sprinting` after a sprint hit
    /// without the client necessarily stopping (`Player.attack`).
    client_sprinting: bool,
    /// Ticks during which a sprint change of the client may have crossed a movement speed update,
    /// and whether one did, so the update has to be repeated.
    speed_in_flight: u8,
    speed_crossed: bool,
    invisible: bool,
    invisible_override: bool,
    glowing: bool,
    flying: bool,
    may_fly: bool,
    fall_fly_ticks: u32,
    /// Riptide auto-spin state (`autoSpinAttackTicks` and its weapon snapshot).
    spin_ticks: i32,
    spin_item: Option<ItemStack>,
    spin_previous_pos: [f64; 3],
    pose: i32,
    data_dirty: bool,
    pending_teleport: Option<i32>,
    next_teleport: i32,
    keepalive: Option<(i64, Instant)>,
    latency: i32,
    view: ChunkView,
    inventory: Inventory,
    /// `InventoryMenu` (container 0).
    inv_menu: Menu,
    /// An open container menu (ids 1..=100).
    open_menu: Option<Menu>,
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    game_mode: u8,
    dig: Dig,
    /// Health, food, attributes, velocity (`LivingEntity` state).
    living: crate::living::Living,
    combat_rules: Option<hk::CombatRules>,
    /// Movement of the last client move (`getKnownMovement`).
    last_move: [f64; 3],
    /// Current dimension key (alternates on instance moves).
    dimension: &'static str,
    /// The item being used (eating, drinking, a raised shield).
    using: Option<usage::Using>,
    /// Item cooldown group -> tick it ends.
    cooldowns: std::collections::HashMap<String, u64>,
    /// `clientLoadedTimeoutTimer`: ticks until the player counts as loaded without telling
    /// us (0 = loaded). Unloaded players cannot be damaged.
    load_timer: i32,
    /// Touching lava this tick (no burning damage then).
    in_lava: bool,
    /// `Entity.isInPowderSnow` after the last accepted move (`wasInPowderSnow` next tick).
    in_powder_snow: bool,
    /// Next container menu id (1..=100).
    next_menu_id: i32,
    menu_generation: u64,
    /// The ender chest whose contents the player is looking at.
    ender_at: Option<BlockPos>,
    /// Highest block-change sequence to acknowledge at the end of the tick (-1 = none).
    ack: i32,
    /// Entities recently hit during a Spear (`KineticWeapon`) charge: entity_id -> tick.
    stabbed_entities: std::collections::HashMap<i32, u64>,
    list_display_name: Option<mc_text::Component>,
    /// Team identifier for BedWars / team-based AI targeting.
    team: Option<String>,
    /// Hides worn armor from other viewers (BedWars invisibility).
    hide_armor: bool,
    /// Items shown in empty armor slots (visual only, never in the inventory).
    cosmetic_armor: Option<Box<cosmetic::CosmeticArmor>>,
    equipment_dirty: bool,
    /// The cushion the player sits on.
    seat: Option<i32>,
}

/// `ServerPlayerGameMode` block-breaking state.
#[derive(Clone, Copy, Debug, Default)]
struct Dig {
    destroying: bool,
    pos: Option<BlockPos>,
    start_tick: i32,
    last_sent: i32,
    /// (position, start tick) of a destroy the client finished before the server agreed.
    delayed: Option<(BlockPos, i32)>,
    /// Side being hit: 26.3 clients get the hit particles and sounds from the server.
    face: u8,
}

impl Player {
    fn gliding(&self) -> bool {
        self.flags & 0x80 != 0
    }
    fn height(&self) -> f64 {
        if self.gliding() {
            0.6
        } else if self.sneaking {
            1.5
        } else {
            1.8
        }
    }
    fn eye_height(&self) -> f64 {
        if self.gliding() {
            0.4
        } else if self.sneaking {
            1.27
        } else {
            1.62
        }
    }
    fn uuid(&self) -> Uuid {
        self.carry.profile.id
    }
    fn send<P: mc_proto::packets::Packet>(&self, p: &P) {
        self.carry.tx.send(p);
    }
}

fn text(s: &str) -> Tag {
    let mut c = Compound::new();
    c.insert("text", s);
    Tag::Compound(c)
}

pub struct Instance {
    name: String,
    maps: Arc<MapStore>,
    template: Arc<Template>,
    world: World,
    spawn: [f64; 3],
    spawn_yaw: f32,
    view_distance: i32,
    globals: Arc<Globals>,
    hub: Sender<HubMsg>,
    queue: Arc<SegQueue<InMsg>>,
    players: Vec<Player>,
    /// `uuid -> index in players`; kept in sync by the two places that change `players`
    /// (`add` pushes, `remove` swaps the tail into the hole).
    by_uuid: FastMap<Uuid, usize>,
    ticks: u64,
    day_time: i64,
    registry: Arc<Registry>,
    profile: Arc<SimProfile>,
    resources: HashMap<TypeId, Box<dyn Any + Send>>,
    services: Arc<crate::Services>,
    guard: Box<dyn crate::guard::Guard>,
    /// Alerts already logged, until someone drains them.
    guard_alerts: Vec<crate::guard::GuardAlert>,
    /// Next transaction id (negative, like Grim's, to stay clear of other ping users).
    next_transaction: i32,
    /// Blocks changed since the last broadcast.
    block_changes: Vec<BlockPos>,
    rng: Rng,
    /// Item entities.
    items: Vec<ItemEntity>,
    /// Arrows, snowballs, eggs, pearls, potions, fireballs.
    projectiles: Vec<projectiles::Projectile>,
    /// Primed TNT and end crystals.
    explosives: Vec<explosion::Explosive>,
    /// Pathfinding and static mobs (creeper, iron golem, silverfish, villager, snow golem).
    mobs: Vec<mobs::Mob>,
    /// Lingering potion, creeper effect, and dragon breath clouds.
    clouds: Vec<clouds::AreaEffectCloud>,
    /// Ender dragons (each owns 9 consecutive entity ids).
    dragons: Vec<dragon::EnderDragon>,
    /// Active fishing bobbers (at most one per player).
    fishing_bobbers: Vec<fishing::FishingBobber>,
    /// `lastDamageCancelled`: the last `hurt` was cancelled by a hook.
    damage_cancelled: bool,
    /// Scheduled block and fluid ticks, pending neighbour updates.
    world_ticks: ticks::WorldTicks,
    /// Container block entities (chests, barrels, shulker boxes, furnaces).
    block_entities: HashMap<BlockPos, containers::BlockEntity>,
    /// Players looking into each ender chest.
    ender_viewers: HashMap<BlockPos, i32>,
    /// Experience orbs.
    orbs: Vec<experience::Orb>,
    /// Sign position -> the player and side currently authorized to submit an edit.
    sign_editors: HashMap<BlockPos, (Uuid, bool)>,
    /// Freezing, ice balls and brittle ice.
    frost: frost::FrostRules,
    /// Cushions (26.3) and who sits on them.
    cushions: Vec<cushions::Cushion>,
    weather: weather::Weather,
    lightning: Vec<weather::Lightning>,
    world_border: Option<(f64, f64, f64)>,
    physics_enabled: bool,
    start_instant: Instant,
    last_tick_ms: f64,
    /// Buffers of the player tracker, reused between ticks.
    changes: changes::ChangeBuffers,
    pairs: pairing::PairBuffers,
    #[cfg(test)]
    unbatched: bool,
}

/// Small xorshift generator for gameplay randomness that needs no Java-exact sequence.
struct Rng(u64);

impl Rng {
    fn next_u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }

    fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Uniform in `0..bound` (`bound > 0`).
    fn next_int(&mut self, bound: i32) -> i32 {
        ((self.next_f64() * bound.max(1) as f64) as i32).min(bound.max(1) - 1)
    }
}

impl Instance {
    pub fn spawn(
        ctx: &crate::SimContext,
        name: &str,
        template: Arc<Template>,
        spawn: ([f64; 3], f32),
        setup: &Setup,
    ) -> (Inbox, InstanceId) {
        Self::spawn_with_services(
            ctx,
            name,
            template,
            spawn,
            setup,
            Arc::new(crate::Services::default()),
        )
    }

    pub fn spawn_with_services(
        ctx: &crate::SimContext,
        name: &str,
        template: Arc<Template>,
        spawn: ([f64; 3], f32),
        setup: &Setup,
        services: Arc<crate::Services>,
    ) -> (Inbox, InstanceId) {
        let inst = Self::new_with_services(ctx, name, template, spawn, setup, services);
        let queue = inst.queue.clone();
        let handle = ctx.sched.spawn(Box::new(inst));
        let id = handle.id();
        (Inbox { queue, handle }, id)
    }

    pub fn new(
        ctx: &crate::SimContext,
        name: &str,
        template: Arc<Template>,
        spawn: ([f64; 3], f32),
        setup: &Setup,
    ) -> Self {
        Self::new_with_services(
            ctx,
            name,
            template,
            spawn,
            setup,
            Arc::new(crate::Services::default()),
        )
    }

    pub fn new_with_services(
        ctx: &crate::SimContext,
        name: &str,
        template: Arc<Template>,
        spawn: ([f64; 3], f32),
        setup: &Setup,
        services: Arc<crate::Services>,
    ) -> Self {
        let mut registry = Registry::default();
        for install in &services.installers {
            install(&mut registry);
        }
        (setup.install)(&mut registry);
        crate::dev::install_server_cmd(&mut registry);
        let queue = Arc::new(SegQueue::new());
        let world = template.instantiate();
        let inst = Instance {
            name: name.into(),
            maps: ctx.maps.clone(),
            template,
            world,
            spawn: spawn.0,
            spawn_yaw: spawn.1,
            view_distance: setup.profile.view_distance,
            globals: ctx.globals.clone(),
            hub: ctx.hub.clone(),
            queue: queue.clone(),
            players: Vec::new(),
            by_uuid: FastMap::default(),
            ticks: 0,
            day_time: setup.profile.initial_day_time.max(0),
            registry: Arc::new(registry),
            profile: Arc::new(setup.profile.clone()),
            resources: HashMap::new(),
            services,
            guard: (setup.guard)(),
            guard_alerts: Vec::new(),
            next_transaction: -1,
            block_changes: Vec::new(),
            rng: Rng(0x9E37_79B9_7F4A_7C15 ^ std::process::id() as u64),
            items: Vec::new(),
            projectiles: Vec::new(),
            explosives: Vec::new(),
            mobs: Vec::new(),
            clouds: Vec::new(),
            dragons: Vec::new(),
            fishing_bobbers: Vec::new(),
            damage_cancelled: false,
            world_ticks: ticks::WorldTicks::default(),
            block_entities: HashMap::new(),
            ender_viewers: HashMap::new(),
            orbs: Vec::new(),
            sign_editors: HashMap::new(),
            frost: frost::FrostRules::default(),
            cushions: Vec::new(),
            weather: weather::Weather::default(),
            lightning: Vec::new(),
            world_border: None,
            physics_enabled: true,
            start_instant: Instant::now(),
            last_tick_ms: 0.0,
            changes: Default::default(),
            pairs: Default::default(),
            #[cfg(test)]
            unbatched: false,
        };
        let mut inst = inst;
        (setup.init)(&mut inst);
        inst
    }

    // ------------------------------------------------------------ public API (games, hooks)

    pub(super) fn next_entity_uuid(&self, id: i32) -> Uuid {
        Uuid::from_u128(((id as u128) << 64) | self.ticks as u128 | 0x4000_0000_0000_0000_8000_0000_0000)
    }

    fn time_packet(&self) -> SetTime {
        SetTime {
            game_time: self.ticks as i64,
            day_time: self.day_time,
            tick_day_time: self.profile.day_cycle,
        }
    }

    pub fn day_time(&self) -> i64 {
        self.day_time
    }

    /// Changes the instance clock and immediately synchronizes every player in it.
    pub fn set_day_time(&mut self, day_time: i64) {
        self.day_time = day_time.max(0);
        let time = self.time_packet();
        let mut bodies = VersionBodies::default();
        for player in &self.players {
            if let Some(body) = bodies.get_with(player.carry.version, || time) {
                player.carry.tx.send_body_shared(body);
            }
        }
    }

    /// Fires an event through the game's hooks.
    pub fn fire<E: Event>(&mut self, ev: &mut E) {
        let reg = self.registry.clone();
        hk::dispatch(&reg, self, ev);
    }

    pub fn push_input(&self, msg: InMsg) {
        self.queue.push(msg);
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn profile(&self) -> &SimProfile {
        &self.profile
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    pub fn item_table(&self) -> &mc_data::items::ItemTable {
        &self.globals.items
    }

    pub fn block_table(&self) -> &mc_data::blocks::BlockTable {
        &self.maps.blocks
    }

    pub fn players(&self) -> Vec<Uuid> {
        self.players.iter().map(Player::uuid).collect()
    }

    pub fn game_profile(&self, u: Uuid) -> Option<&mc_proto::packets::login::GameProfile> {
        Some(&self.players[self.index(u)?].carry.profile)
    }

    pub fn player_name(&self, u: Uuid) -> Option<&str> {
        self.index(u).map(|i| self.players[i].carry.profile.name.as_str())
    }

    pub fn position(&self, u: Uuid) -> Option<[f64; 3]> {
        self.index(u).map(|i| self.players[i].pos)
    }

    pub fn rotation(&self, u: Uuid) -> Option<(f32, f32)> {
        self.index(u)
            .map(|i| (self.players[i].yaw, self.players[i].pitch))
    }

    pub fn on_ground(&self, u: Uuid) -> Option<bool> {
        self.index(u).map(|i| self.players[i].on_ground)
    }

    pub fn allow_flight(&self, u: Uuid) -> bool {
        self.index(u).is_some_and(|i| {
            let p = &self.players[i];
            p.may_fly || matches!(p.game_mode, 1 | 3)
        })
    }

    pub fn set_allow_flight(&mut self, u: Uuid, allow: bool) {
        if let Some(i) = self.index(u) {
            self.players[i].may_fly = allow;
            if !allow && !matches!(self.players[i].game_mode, 1 | 3) {
                self.players[i].flying = false;
            }
            Self::send_abilities(&self.players[i]);
        }
    }

    pub fn is_sneaking(&self, u: Uuid) -> bool {
        self.index(u).is_some_and(|i| self.players[i].sneaking)
    }

    pub fn is_flying(&self, u: Uuid) -> bool {
        self.index(u).is_some_and(|i| self.players[i].flying)
    }

    pub fn set_flying(&mut self, u: Uuid, flying: bool) {
        if let Some(i) = self.index(u) {
            self.players[i].flying =
                flying && (self.players[i].may_fly || matches!(self.players[i].game_mode, 1 | 3));
            Self::send_abilities(&self.players[i]);
        }
    }

    pub fn perms(&self, u: Uuid) -> u64 {
        self.index(u).map_or(0, |i| self.players[i].carry.perms)
    }

    pub fn set_perms(&mut self, u: Uuid, perms: u64) {
        if let Some(i) = self.index(u) {
            self.players[i].carry.perms = perms;
            let p = &self.players[i];
            p.send(
                &self
                    .registry
                    .commands
                    .packet(perms, &self.globals.ids[&p.carry.version].arg_types),
            );
        }
    }

    pub fn player_version(&self, u: Uuid) -> Option<ProtocolVersion> {
        self.index(u).map(|i| self.players[i].carry.version)
    }

    pub fn game_mode(&self, u: Uuid) -> Option<u8> {
        self.index(u).map(|i| self.players[i].game_mode)
    }

    pub fn set_game_mode_of(&mut self, u: Uuid, mode: u8) {
        if let Some(i) = self.index(u) {
            self.set_game_mode(i, mode);
        }
    }

    pub fn set_team(&mut self, u: Uuid, team: Option<String>) {
        if let Some(i) = self.index(u) {
            self.players[i].team = team;
        }
    }

    pub fn player_team(&self, u: Uuid) -> Option<&str> {
        self.index(u).and_then(|i| self.players[i].team.as_deref())
    }

    pub fn is_armor_hidden(&self, u: Uuid) -> bool {
        self.index(u).is_some_and(|i| self.players[i].hide_armor)
    }

    pub fn set_hide_armor(&mut self, u: Uuid, hide: bool) {
        let Some(i) = self.index(u) else {
            return;
        };
        if self.players[i].hide_armor == hide {
            return;
        }
        self.players[i].hide_armor = hide;
        let target = &self.players[i];
        let id = target.carry.entity_id;
        for (vi, o) in self.players.iter().enumerate() {
            if target.seen_slots.contains(vi) {
                let slots = self.player_equipment_slots(target, o.carry.version);
                o.send(&SetEquipment { entity_id: id, slots });
            }
        }
    }

    pub fn entity_position(&self, id: i32) -> Option<[f64; 3]> {
        self.projectiles
            .iter()
            .find(|p| !p.removed && p.id == id)
            .map(|p| p.pos)
            .or_else(|| self.mobs.iter().find(|m| !m.removed && m.id == id).map(|m| m.pos))
            .or_else(|| {
                self.dragons
                    .iter()
                    .find(|d| !d.removed && d.id == id)
                    .map(|d| d.pos)
            })
            .or_else(|| {
                self.items
                    .iter()
                    .find(|e| !e.removed && e.id == id)
                    .map(|e| e.pos)
            })
    }

    pub fn is_entity_alive(&self, id: i32) -> bool {
        self.entity_position(id).is_some()
    }

    pub fn send_packet_to<P: mc_proto::packets::Packet>(&self, u: Uuid, pkt: &P) {
        if let Some(i) = self.index(u) {
            self.players[i].send(pkt);
        }
    }

    pub fn entity_type_id_for(&self, u: Uuid, name: &str) -> Option<i32> {
        let i = self.index(u)?;
        let v = self.players[i].carry.version;
        self.globals.ids[&v].entity_types.get(name).copied()
    }

    /// The options a particle type carries after its id (`ParticleOptions`): white or red colours,
    /// full power, sand. A client that misses them drops the connection. Goes by the id, since a
    /// name the version lacks stands for another of its particles.
    fn particle_data(&self, id: i32, v: ProtocolVersion) -> Vec<u8> {
        let mut out = Vec::new();
        let ids = &self.globals.ids[&v].particles;
        let is = |name: &str| ids.get(name) == Some(&id);
        let state =
            |name: &str| self.proto_state(self.maps.blocks.state(name, &[]).unwrap_or(BlockState::AIR), v);
        if is("minecraft:dust") {
            if v < ProtocolVersion::V768 {
                for c in [1.0f32, 0.0, 0.0] {
                    out.put_f32(c);
                }
            } else {
                out.put_i32(0xFF_0000);
            }
            out.put_f32(1.2);
        } else if is("minecraft:block") || is("minecraft:falling_dust") {
            out.put_varint(state("minecraft:sand"));
        } else if is("minecraft:block_marker") {
            out.put_varint(state("minecraft:barrier"));
        } else if (is("minecraft:entity_effect") && v >= ProtocolVersion::V766)
            || (is("minecraft:flash") && v >= ProtocolVersion::V773)
        {
            out.put_i32(-1);
        } else if v >= ProtocolVersion::V778 && is("minecraft:current_down") {
            out.put_f32(0.6); // radius
        } else if v >= ProtocolVersion::V778 && is("minecraft:bubble_column_up") {
            out.put_f32(0.0); // chance to pop
        } else if v >= ProtocolVersion::V778 && is("minecraft:item_snowball") {
            out = self.globals.ids[&v].snowball_particle.clone();
        } else if v >= ProtocolVersion::V773 {
            if is("minecraft:effect") || is("minecraft:instant_effect") {
                out.put_i32(-1);
                out.put_f32(1.0);
            } else if is("minecraft:dragon_breath") {
                out.put_f32(1.0);
            }
        }
        out
    }

    /// Spawns a particle effect (`minecraft:level_particles`) for nearby players.
    pub fn spawn_particle(
        &self,
        pos: [f64; 3],
        name: &str,
        offset: [f32; 3],
        max_speed: f32,
        count: i32,
        long_distance: bool,
    ) {
        let range = if long_distance { 512.0 } else { 32.0 };
        let r2 = range * range;
        for o in &self.players {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - pos[k]).powi(2)).sum();
            if d2 > r2 {
                continue;
            }
            let v = o.carry.version;
            if let Some(&particle_id) = self.globals.ids[&v].particles.get(name) {
                o.send(&LevelParticles {
                    override_limiter: long_distance,
                    always_show: long_distance,
                    pos,
                    offset,
                    max_speed,
                    count,
                    particle_id,
                    extra: self.particle_data(particle_id, v),
                });
            }
        }
    }

    /// Sets an extra invisibility flag (e.g. Adventure-mode spectators) independent of potion effects.
    pub fn set_player_invisible(&mut self, u: Uuid, invisible: bool) {
        if let Some(i) = self.index(u) {
            self.players[i].invisible_override = invisible;
            if invisible {
                self.players[i].invisible = true;
            } else {
                let eff_inv = self.effect_amp(i, "minecraft:invisibility").is_some();
                self.players[i].invisible = eff_inv;
            }
            self.players[i].data_dirty = true;
        }
    }

    /// Sets a player's base `minecraft:attack_speed` attribute (e.g. `1024.0` for Combo kit).
    pub fn set_attack_speed_base(&mut self, u: Uuid, base: f64) {
        let attr = self.globals.attrs.attack_speed;
        if let Some(i) = self.index(u) {
            self.players[i].living.attrs.set_base(attr, base);
        }
    }

    /// Sets or clears a player's custom Tab list display name and broadcasts `UPDATE_DISPLAY_NAME`.
    pub fn set_player_list_name(&mut self, u: Uuid, display_name: Option<mc_text::Component>) {
        let Some(i) = self.index(u) else { return };
        if self.players[i].list_display_name == display_name {
            return;
        }
        self.players[i].list_display_name = display_name;
        let p = &self.players[i];
        for o in &self.players {
            o.send(&PlayerInfoUpdate {
                actions: info_action::UPDATE_DISPLAY_NAME,
                entries: vec![Self::info_entry_for(p, false, o.carry.version)],
            });
        }
    }

    /// `isChatMessageIllegal`: `§` and control characters would style or forge chat lines; the
    /// vanilla client cannot send them and the vanilla server disconnects.
    fn illegal_text(&self, u: Uuid, text: &str) -> bool {
        let illegal = text.chars().any(|c| c == '§' || c < ' ' || c == '\u{7f}');
        if illegal {
            self.kick_player(
                u,
                &mc_text::Component::text("허용되지 않는 문자가 포함되어 있습니다."),
            );
        }
        illegal
    }

    /// Disconnects a player from the instance with a chat component reason.
    pub fn kick_player(&self, u: Uuid, reason: &mc_text::Component) {
        if let Some(i) = self.index(u) {
            let p = &self.players[i];
            p.carry
                .tx
                .close_with(&PlayDisconnect(reason.to_nbt(p.carry.version.number())));
        }
    }

    pub fn send_message(&self, u: Uuid, msg: &mc_text::Component) {
        if let Some(i) = self.index(u) {
            let p = &self.players[i];
            p.send(&SystemChat {
                content: msg.to_nbt(p.carry.version.number()),
                overlay: false,
            });
        }
    }

    pub fn broadcast_message(&self, msg: &mc_text::Component) {
        for p in &self.players {
            p.send(&SystemChat {
                content: msg.to_nbt(p.carry.version.number()),
                overlay: false,
            });
        }
    }

    /// Puts a stack into the player's inventory (`Inventory.add`); returns what did not fit.
    pub fn give(&mut self, u: Uuid, mut stack: ItemStack) -> ItemStack {
        let g = self.globals.clone();
        if let Some(i) = self.index(u) {
            self.players[i].inventory.add(&mut stack, &g.items);
        }
        stack
    }

    pub fn inventory(&self, u: Uuid) -> Option<&Inventory> {
        self.index(u).map(|i| &self.players[i].inventory)
    }

    /// Changes are sent with the next tick's menu synchronization.
    pub fn inventory_mut(&mut self, u: Uuid) -> Option<&mut Inventory> {
        self.index(u).map(|i| &mut self.players[i].inventory)
    }

    pub fn teleport(&mut self, u: Uuid, pos: [f64; 3], rot: Option<(f32, f32)>) {
        if let Some(i) = self.index(u) {
            self.teleport_index(i, pos, rot);
        }
    }

    /// Replaces the active anticheat guard implementation (typically `MeteusGuard`).
    pub fn set_guard(&mut self, guard: Box<dyn crate::guard::Guard>) {
        self.guard = guard;
    }

    /// Drains queued anticheat alerts from the active guard.
    pub fn drain_guard_alerts(&mut self) -> Vec<crate::guard::GuardAlert> {
        let mut alerts = std::mem::take(&mut self.guard_alerts);
        alerts.extend(self.guard.drain_alerts());
        alerts
    }

    /// Writes new anticheat alerts to the log and keeps them for [`Self::drain_guard_alerts`].
    fn log_guard_alerts(&mut self) {
        const KEPT: usize = 256;
        const LOGGED_PER_TICK: usize = 10;
        for (n, alert) in self.guard.drain_alerts().into_iter().enumerate() {
            if n < LOGGED_PER_TICK {
                let name = self
                    .index(alert.player)
                    .map_or("?", |i| self.players[i].carry.profile.name.as_str());
                tracing::warn!(
                    "guard {}: {name} failed {} (VL {:.1}) {}{}",
                    self.name,
                    alert.check,
                    alert.vl,
                    alert.verbose,
                    if alert.setback || alert.cancelled {
                        " [blocked]"
                    } else {
                        ""
                    }
                );
            }
            if self.guard_alerts.len() < KEPT {
                self.guard_alerts.push(alert);
            }
        }
    }

    /// Records the client brand (`minecraft:brand`) and notifies the active guard.
    pub fn set_client_brand(&mut self, u: Uuid, brand: &str) {
        if let Some(i) = self.index(u) {
            self.players[i].carry.brand = Some(brand.to_owned());
        }
        self.guard
            .packet_time(u, self.start_instant.elapsed().as_nanos() as u64);
        self.guard.client_brand(u, brand);
    }

    fn teleport_index(&mut self, i: usize, pos: [f64; 3], rot: Option<(f32, f32)>) {
        let uuid = self.players[i].uuid();
        self.leave_seat(i);
        let p = &mut self.players[i];
        p.pos = pos;
        p.living.fall_distance = 0.0;
        p.living.reset_impulse_context();
        if let Some((y, x)) = rot {
            p.yaw = y;
            p.pitch = x;
        }
        let id = p.next_teleport;
        p.next_teleport += 1;
        p.pending_teleport = Some(id);
        p.tracker.needs_sync = true;
        p.send(&PlayerPosition {
            teleport_id: id,
            pos,
            delta: [0.0; 3],
            yaw: p.yaw,
            pitch: p.pitch,
            relatives: 0,
        });
        self.guard.on_teleport(uuid, pos, id);
    }

    /// Asks the hub to move the player to another instance.
    pub fn transfer(&self, u: Uuid, target: &str) {
        let _ = self.hub.send(HubMsg::Transfer {
            player: u,
            target: target.to_owned(),
        });
    }

    /// HUD packets for one player (recorded in its client mirror).
    pub fn hud(&mut self, u: Uuid) -> Option<crate::display::Hud<'_>> {
        let i = self.index(u)?;
        Some(crate::display::Hud::new(&mut self.players[i].carry))
    }

    pub fn block(&self, pos: BlockPos) -> BlockState {
        self.block_at(pos)
    }

    /// Sets a block without player context (game code); watchers get the change this tick.
    pub fn place(&mut self, pos: BlockPos, state: BlockState) -> bool {
        self.set_block(pos, state)
    }

    /// Configures a static square world border `(center_x, center_z, size)` for this instance
    /// and syncs `minecraft:initialize_border` to connected players.
    pub fn set_world_border(&mut self, center_x: f64, center_z: f64, size: f64) {
        self.world_border = Some((center_x, center_z, size));
        let pkt = InitializeBorder {
            center_x,
            center_z,
            old_size: size,
            new_size: size,
            lerp_time: 0,
            absolute_max_size: 29_999_984,
            warning_blocks: 5,
            warning_time: 15,
        };
        for p in &self.players {
            p.carry.tx.send(&pkt);
        }
    }

    /// Returns the configured static world border `(center_x, center_z, size)`, if any.
    pub fn world_border(&self) -> Option<(f64, f64, f64)> {
        self.world_border
    }

    pub fn physics_enabled(&self) -> bool {
        self.physics_enabled
    }

    pub fn set_physics_enabled(&mut self, enabled: bool) {
        self.physics_enabled = enabled;
    }

    /// Exports this instance's world to a Slime v13 file at `path` and invalidates
    /// its cached template if overwritten. Returns the number of saved chunks.
    pub fn save_slime(&self, path: &std::path::Path) -> Result<usize, String> {
        let biome_names = self.maps.biome_names();
        let sw = self.world.to_slime(&self.maps.blocks, &biome_names, 4671);
        let chunk_count = sw.chunks.len();
        let bytes = mc_world::slime::write(&sw).map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("slime.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(path, &bytes).map_err(|e2| format!("{e}; {e2}"))?;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            self.maps.invalidate_template(stem);
        }
        Ok(chunk_count)
    }

    /// Selects the game's template (before the first player, or between two matches). Players
    /// who stay for the next match get the new chunks where they are; the game moves them.
    pub fn use_map(&mut self, name: &str) -> Result<(), String> {
        let template = self.maps.template(name)?;
        if !self.players.is_empty() {
            let (old, new) = (self.template.dim, template.dim);
            if (old.min_section, old.sections) != (new.min_section, new.sections) {
                return Err("the players' world has another height".into());
            }
            self.close_block_menus();
            for p in &mut self.players {
                p.view.pending.extend(p.view.sent.drain());
            }
        }
        self.template = template;
        self.world = self.template.instantiate();
        // Containers, signs and scheduled ticks belong to the world that was just replaced.
        self.block_entities.clear();
        self.block_changes.clear();
        self.sign_editors.clear();
        self.world_ticks = ticks::WorldTicks::default();
        Ok(())
    }

    /// Generate immutable terrain once per map store. The callback runs only on a cache miss.
    pub fn generate_map(&mut self, name: &str, build: impl FnOnce(&mut dyn FnMut(BlockPos, BlockState))) {
        assert!(self.players.is_empty(), "generate_map during play");
        self.template = self.maps.generated(name, |world| {
            build(&mut |p, s| {
                world.set_block(p.x, p.y, p.z, s, &self.maps.blocks);
            });
        });
        self.world = self.template.instantiate();
    }

    /// Build a new arena before teleporting players into it. Invalidate watched chunks once
    /// instead of scheduling neighbor updates and hundreds of thousands of block packets.
    pub fn build_region(&mut self, build: impl FnOnce(&mut dyn FnMut(BlockPos, BlockState))) {
        let mut dirty = HashSet::new();
        build(&mut |p, s| {
            let old = self.world.block(p.x, p.y, p.z);
            if self.world.set_block(p.x, p.y, p.z, s, &self.maps.blocks) {
                dirty.insert(ChunkPos::new(p.x >> 4, p.z >> 4));
                // No neighbour update removes them here: the next container placed on this
                // spot would otherwise hold what the last arena left in it.
                if self.maps.blocks.block_of(old).block_entity.is_some() {
                    self.block_entities.remove(&p);
                    self.sign_editors.remove(&p);
                    self.world.remove_block_entity(p.x, p.y, p.z);
                }
            }
        });
        for cp in dirty {
            for player in &mut self.players {
                if player.view.sent.remove(&cp) {
                    player.view.pending.insert(cp);
                }
            }
        }
    }

    /// Changes the biome inside a box and sends the affected chunks again. False for a biome the
    /// registry does not have.
    pub fn fill_biome(&mut self, min: BlockPos, max: BlockPos, name: &str) -> bool {
        let Some(biome) = self.maps.biome_id(name) else {
            return false;
        };
        for cp in self
            .world
            .fill_biome([min.x, min.y, min.z], [max.x, max.y, max.z], biome)
        {
            for player in &mut self.players {
                if player.view.sent.remove(&cp) {
                    player.view.pending.insert(cp);
                }
            }
        }
        true
    }

    /// Restores every modified chunk in this instance back to its template `Arc<Chunk>` and
    /// queues chunk re-sends for viewing players. Returns the number of chunks reset.
    pub fn reset_sections_to_template(&mut self) -> usize {
        // Container contents live beside the chunks: a looted chest whose chunk was never
        // edited has to refill too, and nobody may keep a menu of the old contents.
        self.close_block_menus();
        self.block_entities.clear();
        self.world_ticks = ticks::WorldTicks::default();
        self.sign_editors.clear();
        // Contents live outside the chunks: a chest somebody filled is stale even where no block
        // changed. Untouched ones are read from the template again when opened.
        self.block_entities.clear();
        let mut reset_cps: HashSet<ChunkPos> = HashSet::new();
        for (&cp, ch) in &mut self.world.chunks {
            if let Some(tpl) = self.template.chunks.get(&cp)
                && !Arc::ptr_eq(tpl, ch)
            {
                *ch = Arc::clone(tpl);
                reset_cps.insert(cp);
            }
        }
        let extra: Vec<ChunkPos> = self
            .world
            .chunks
            .keys()
            .copied()
            .filter(|cp| !self.template.chunks.contains_key(cp))
            .collect();
        for cp in extra {
            self.world.chunks.remove(&cp);
            reset_cps.insert(cp);
        }
        if reset_cps.is_empty() {
            return 0;
        }
        self.block_changes
            .retain(|pos| !reset_cps.contains(&ChunkPos::new(pos.x >> 4, pos.z >> 4)));
        for &cp in &reset_cps {
            for p in &mut self.players {
                if p.view.sent.remove(&cp) {
                    p.view.pending.insert(cp);
                }
            }
        }
        reset_cps.len()
    }

    pub fn insert_resource<T: Any + Send>(&mut self, value: T) {
        self.resources.insert(TypeId::of::<T>(), Box::new(value));
    }

    pub fn service<T: Send + std::marker::Sync + 'static>(&self) -> Option<Arc<T>> {
        self.services.get::<T>()
    }

    pub fn resource<T: Any + Send>(&self) -> Option<&T> {
        self.resources
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref())
    }

    pub fn resource_mut<T: Any + Send>(&mut self) -> Option<&mut T> {
        self.resources
            .get_mut(&TypeId::of::<T>())
            .and_then(|b| b.downcast_mut())
    }

    /// Takes a resource out while `f` runs with the whole instance (events fired inside see
    /// the resource as absent), then puts it back.
    pub fn resource_scope<T: Any + Send, R>(
        &mut self,
        f: impl FnOnce(&mut Instance, &mut T) -> R,
    ) -> Option<R> {
        let mut b = self.resources.remove(&TypeId::of::<T>())?;
        let r = f(self, b.downcast_mut::<T>().expect("resource type"));
        self.resources.insert(TypeId::of::<T>(), b);
        Some(r)
    }

    /// The transaction for a ping right after a velocity packet: its pong proves the client
    /// applied it. The caller sends the ping.
    fn velocity_ping(&mut self) -> Option<i32> {
        self.guard.wants_transactions().then(|| {
            let id = self.next_transaction;
            self.next_transaction = if id == i32::MIN { -1 } else { id - 1 };
            id
        })
    }

    /// Tells the guard about a velocity; the returned transaction must be sent to the player
    /// right after the velocity packet.
    fn guard_velocity(&mut self, i: usize, velocity: [f64; 3]) -> Option<i32> {
        let u = self.players[i].uuid();
        let tx = self.velocity_ping();
        self.guard.velocity(u, velocity, tx);
        tx
    }

    /// Reports a `SetEntityMotion` that was just sent to the player.
    pub(super) fn notify_guard_velocity(&mut self, i: usize, velocity: [f64; 3]) {
        if let Some(id) = self.guard_velocity(i, velocity) {
            self.players[i].send(&PlayPing(id));
        }
    }

    /// Reports explosion knockback, which the client adds to its own velocity.
    pub(super) fn notify_guard_impulse(&mut self, i: usize, delta: [f64; 3]) {
        let u = self.players[i].uuid();
        let velocity = self.players[i].living.velocity;
        let tx = self.velocity_ping();
        self.guard.impulse(u, delta, velocity, tx);
        if let Some(id) = tx {
            self.players[i].send(&PlayPing(id));
        }
    }

    /// Gives the player a velocity (knockback, launch pads); the guard learns it with the
    /// transaction that follows when it uses transactions.
    pub fn set_velocity(&mut self, u: Uuid, velocity: [f64; 3]) {
        let Some(i) = self.index(u) else { return };
        self.players[i].living.velocity = velocity;
        let p = &self.players[i];
        p.send(&SetEntityMotion {
            id: p.carry.entity_id,
            velocity,
        });
        // A pending hurt velocity is reported by `track` later this tick with the final
        // value; reporting here too would queue an identical duplicate prediction.
        if !self.players[i].living.hurt_marked {
            self.notify_guard_velocity(i, velocity);
        }
    }

    /// End-of-tick transactions for the guard.
    fn send_transactions(&mut self) {
        if !self.guard.wants_transactions() || self.players.is_empty() {
            return;
        }
        let id = self.next_transaction;
        self.next_transaction = if id == i32::MIN { -1 } else { id - 1 };
        self.guard
            .transactions_sent(id, self.start_instant.elapsed().as_nanos() as u64);
        let mut bodies = VersionBodies::default();
        for p in &self.players {
            if let Some(body) = bodies.get_with(p.carry.version, || PlayPing(id)) {
                p.carry.tx.send_body_shared(body);
            }
        }
    }

    fn in_water_at(&self, pos: [f64; 3]) -> bool {
        let s = self.block_at(BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ));
        self.maps.blocks.info(s).fluid.is_some_and(|f| !f.lava)
    }

    pub fn latency(&self, u: Uuid) -> Option<i32> {
        self.index(u).map(|i| self.players[i].latency)
    }

    pub fn is_alive(&self, u: Uuid) -> bool {
        self.index(u)
            .is_some_and(|i| !self.players[i].living.dead && self.players[i].living.health > 0.0)
    }

    pub fn set_combat_rules(&mut self, u: Uuid, rules: hk::CombatRules) {
        if let Some(i) = self.index(u) {
            self.players[i].combat_rules = Some(rules);
            if rules.hunger_locked {
                // `FoodPolicy.apply`/`lock` also clear exhaustion when the hunger lock is on, so
                // exhaustion left over from before the kit cannot spend a food level right away.
                self.players[i].living.exhaustion = 0.0;
            }
        }
    }

    pub fn combat_scope(&self, u: Uuid) -> Option<hk::CombatScope> {
        (self.registry.combat_scope?)(self, u)
    }

    /// Revalidate both the thrower's original identity and the recipient on every impact.
    pub fn can_affect(
        &self,
        owner: Option<Uuid>,
        origin: Option<hk::CombatScope>,
        target: Uuid,
        direct: bool,
    ) -> bool {
        let Some(owner) = owner else { return true };
        if self.registry.combat_scope.is_none() {
            return true;
        }
        let (Some(origin), Some(recipient)) = (origin, self.combat_scope(target)) else {
            return false;
        };
        self.combat_scope(owner) == Some(origin)
            && origin.same_round(recipient)
            && (owner == target
                || ((!direct || origin.team != recipient.team) && self.can_see(owner, target)))
    }

    /// End lingering effects and shots when a player is no longer in their launch round.
    fn valid_origin(&self, owner: Option<Uuid>, origin: Option<hk::CombatScope>) -> bool {
        self.registry.combat_scope.is_none()
            || owner.is_none_or(|id| origin.is_some() && self.combat_scope(id) == origin)
    }

    pub fn clear_hazards(&mut self, u: Uuid) {
        if let Some(i) = self.index(u) {
            let player = &mut self.players[i];
            player.living.fall_distance = 0.0;
            player.living.fire_ticks = 0;
            player.living.frozen_ticks = 0;
            player.using = None;
            self.show_frost(i);
        }
    }

    /// Korean name of an item newer than 1.20.4 (`ice_ball` or `minecraft:ice_ball`).
    pub fn korean_item_name(&self, name: &str) -> Option<&str> {
        let id = self.globals.items.get(&name.to_ascii_lowercase())?;
        self.globals.ids[&ProtocolVersion::LATEST].items.new_item_name(id)
    }

    pub fn discard_dropped_items(&mut self, item: mc_data::items::ItemId) -> usize {
        let mut count = 0;
        for entity in &mut self.items {
            if !entity.removed && entity.stack.item == item {
                count += entity.stack.count as usize;
                entity.removed = true;
            }
        }
        count
    }

    /// Current health of a player (game code).
    pub fn health(&self, u: Uuid) -> Option<f32> {
        self.index(u).map(|i| self.players[i].living.health)
    }

    /// Sets health (clamped to max health); 0 or less kills through the normal death path.
    pub fn set_health(&mut self, u: Uuid, health: f32) {
        let Some(i) = self.index(u) else { return };
        let max = self.players[i].living.max_health(&self.globals.attrs);
        let clamped = health.min(max);
        if clamped <= 0.0 {
            if self.players[i].living.dead {
                return;
            }
            let ty = self.globals.combat.damage.index("minecraft:generic").unwrap_or(0);
            let src = vanilla_combat::DamageSource {
                ty,
                causing: None,
                direct: None,
                position: None,
            };
            self.players[i].living.health = 0.0;
            if !self.check_death_protection(i, &src) {
                self.die(i, &src);
            }
        } else {
            self.players[i].living.health = clamped;
        }
    }

    /// Updates the instance's `natural_regeneration` game rule.
    pub fn set_natural_regeneration(&mut self, enabled: bool) {
        Arc::make_mut(&mut self.profile).rules.natural_regeneration = enabled;
    }

    /// Duration in milliseconds of the most recent `tick()` call.
    pub fn last_tick_ms(&self) -> f64 {
        self.last_tick_ms
    }

    /// Removes non-player entities inside `[min, max]` (items, projectiles, explosives, mobs, clouds, orbs, bobbers).
    pub fn clear_entities_in_aabb(&mut self, min: [f64; 3], max: [f64; 3]) {
        let inside = |p: [f64; 3]| {
            p[0] >= min[0]
                && p[0] <= max[0]
                && p[1] >= min[1]
                && p[1] <= max[1]
                && p[2] >= min[2]
                && p[2] <= max[2]
        };
        for e in &mut self.items {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.projectiles {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.explosives {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.mobs {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.clouds {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.cushions {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.orbs {
            if inside(e.pos) {
                e.removed = true;
            }
        }
        for e in &mut self.fishing_bobbers {
            if inside(e.pos) {
                e.removed = true;
            }
        }
    }

    /// Marks all non-player entities in this instance for removal (for arena resets).
    pub fn clear_all_entities(&mut self) {
        self.clear_entities_in_aabb([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]);
        for d in &mut self.dragons {
            d.removed = true;
        }
        for l in &mut self.lightning {
            l.removed = true;
        }
    }

    pub fn set_max_health(&mut self, u: Uuid, max_health: f32) {
        let Some(i) = self.index(u) else { return };
        let mh = max_health.max(1.0);
        self.players[i]
            .living
            .attrs
            .set_base(self.globals.attrs.max_health, mh as f64);
        if self.players[i].living.health > mh {
            self.players[i].living.health = mh;
        }
    }

    pub fn set_food(&mut self, u: Uuid, food: i32, saturation: f32) {
        if let Some(i) = self.index(u) {
            self.players[i].living.food = food.clamp(0, 20);
            self.players[i].living.saturation = saturation.clamp(0.0, 20.0);
        }
    }

    /// Invisibility and glowing effects show in the shared entity flags.
    fn refresh_effect_flags(&mut self) {
        for i in 0..self.players.len() {
            let inv = self.effect_amp(i, "minecraft:invisibility").is_some();
            let glow = self.effect_amp(i, "minecraft:glowing").is_some();
            let p = &mut self.players[i];
            p.invisible = inv || p.invisible_override;
            p.glowing = glow;
        }
    }

    fn set_sneaking(&mut self, i: usize, sneaking: bool) {
        if self.players[i].sneaking == sneaking {
            return;
        }
        let uuid = self.players[i].uuid();
        let mut ev = hk::Sneak {
            player: uuid,
            sneaking,
            cancelled: false,
        };
        self.fire(&mut ev);
        if let Some(i) = self.index(uuid)
            && !ev.cancelled
        {
            self.players[i].sneaking = sneaking;
        }
    }

    fn index(&self, uuid: Uuid) -> Option<usize> {
        self.by_uuid.get(&uuid).copied()
    }

    fn info_entry(p: &Player, profile: bool) -> PlayerInfoEntry {
        Self::info_entry_for(p, profile, p.carry.version)
    }

    fn info_entry_for(p: &Player, profile: bool, viewer: ProtocolVersion) -> PlayerInfoEntry {
        PlayerInfoEntry {
            uuid: p.uuid(),
            profile: profile.then(|| GameProfile {
                id: p.carry.profile.id,
                name: p.carry.profile.name.clone(),
                properties: p.carry.profile.properties.clone(),
            }),
            game_mode: i32::from(p.game_mode),
            listed: true,
            latency: p.latency,
            display_name: p.list_display_name.as_ref().map(|c| c.to_nbt(viewer.number())),
            list_order: 0,
            show_hat: true,
        }
    }

    fn add_entity_for(&self, p: &Player, viewer: ProtocolVersion) -> AddEntity {
        AddEntity {
            id: p.carry.entity_id,
            uuid: p.uuid(),
            entity_type: self.globals.ids[&viewer].player_entity,
            pos: p.pos,
            velocity: [0.0; 3],
            pitch: pack_degrees(p.pitch),
            yaw: pack_degrees(p.yaw),
            head_yaw: pack_degrees(p.yaw),
            data: 0,
        }
    }

    fn player_equipment_slots(&self, target: &Player, v: ProtocolVersion) -> Vec<(u8, Option<WireStack>)> {
        let codec = &self.globals.ids[&v].items;
        let inv = &target.inventory;
        let slot_item = |slot: u8, stack: &ItemStack| -> (u8, Option<WireStack>) {
            if target.hide_armor && slot >= 2 {
                (slot, None)
            } else if slot >= 2
                && stack.is_empty()
                && let Some(armor) = &target.cosmetic_armor
            {
                (slot, codec.encode(&armor[slot as usize - 2]))
            } else {
                (slot, codec.encode(stack))
            }
        };
        vec![
            slot_item(0, inv.selected_item()),
            slot_item(1, &inv.items[OFFHAND]),
            slot_item(2, &inv.items[36]),
            slot_item(3, &inv.items[37]),
            slot_item(4, &inv.items[38]),
            slot_item(5, &inv.items[39]),
        ]
    }

    fn spawn_info(&self, v: ProtocolVersion, dimension: &str) -> SpawnInfo {
        SpawnInfo {
            dimension_type_id: self.globals.ids[&v].overworld_type,
            dimension_type_name: "minecraft:overworld".into(),
            dimension: dimension.into(),
            hashed_seed: 0,
            game_type: self.profile.default_game_mode,
            previous_game_type: -1,
            is_debug: false,
            is_flat: true,
            last_death: None,
            portal_cooldown: 0,
            sea_level: 63,
        }
    }

    fn attach(&mut self, mut carry: Box<PlayerCarry>) {
        let v = carry.version;
        let dimension = if carry.world_generation.is_multiple_of(2) {
            "minecraft:overworld"
        } else {
            "meteus:overworld_b"
        };
        if !carry.joined {
            carry.joined = true;
            carry.tx.send(&Login {
                entity_id: carry.entity_id,
                hardcore: false,
                dimensions: vec!["minecraft:overworld".into(), "meteus:overworld_b".into()],
                max_players: 2760,
                view_distance: self.view_distance,
                simulation_distance: self.view_distance,
                reduced_debug_info: false,
                show_death_screen: !self.profile.rules.immediate_respawn,
                do_limited_crafting: false,
                spawn: self.spawn_info(v, dimension),
                online_mode: carry.tx.online_mode,
                enforces_secure_chat: false,
            });
        } else {
            carry.tx.send(&Respawn {
                spawn: self.spawn_info(v, dimension),
                data_to_keep: 0,
            });
        }
        carry.world_generation = carry.world_generation.wrapping_add(1);

        let s = self.spawn;
        let yaw = self.spawn_yaw;
        let tx = carry.tx.clone();
        tx.send(&self.time_packet());
        for event in self.weather_packets() {
            tx.send(&event);
        }
        if let Some((center_x, center_z, size)) = self.world_border {
            tx.send(&InitializeBorder {
                center_x,
                center_z,
                old_size: size,
                new_size: size,
                lerp_time: 0,
                absolute_max_size: 29_999_984,
                warning_blocks: 5,
                warning_time: 15,
            });
        }
        tx.send(&SetDefaultSpawnPosition {
            dimension: dimension.into(),
            pos: mc_types::BlockPos::new(s[0].floor() as i32, s[1].floor() as i32, s[2].floor() as i32),
            yaw: 0.0,
            pitch: 0.0,
        });
        tx.send(&GameEvent {
            event: GameEvent::LEVEL_CHUNKS_LOAD_START,
            param: 0.0,
        });
        let center = ChunkPos::new((s[0].floor() as i32) >> 4, (s[2].floor() as i32) >> 4);
        tx.send(&SetChunkCacheCenter {
            x: center.x,
            z: center.z,
        });
        let radius = (carry.client_info.view_distance as i32).clamp(2, self.view_distance);
        tx.send(&SetHealth {
            health: 20.0,
            food: 20,
            saturation: 5.0,
        });
        // The command tree for this player's permissions.
        tx.send(
            &self
                .registry
                .commands
                .packet(carry.perms, &self.globals.ids[&carry.version].arg_types),
        );

        let carry_v = carry.version;
        let carry_brand = carry.brand.clone();
        let mut p = Player {
            carry,
            pos: s,
            yaw,
            pitch: 0.0,
            on_ground: true,
            tracker: EntityTracker::new(2, s, yaw, 0.0, yaw, true),
            seen_by: FastSet::default(),
            seen_slots: SlotSet::default(),
            tracks: SlotSet::default(),
            hidden_from: FastSet::default(),
            flags: 0,
            sneaking: false,
            sprinting: false,
            client_sprinting: false,
            speed_in_flight: 0,
            speed_crossed: false,
            invisible: false,
            invisible_override: false,
            glowing: false,
            flying: self.profile.default_game_mode == 3,
            may_fly: matches!(self.profile.default_game_mode, 1 | 3),
            fall_fly_ticks: 0,
            spin_ticks: 0,
            spin_item: None,
            spin_previous_pos: s,
            pose: 0,
            data_dirty: false,
            pending_teleport: None,
            next_teleport: 1,
            keepalive: None,
            latency: 0,
            view: ChunkView::new(center, radius),
            inventory: Inventory::default(),
            inv_menu: Menu::new(0, MenuKind::Player, carry_v >= ProtocolVersion::V768)
                .with_recipes(self.globals.recipes.clone()),
            open_menu: None,
            game_mode: self.profile.default_game_mode,
            dig: Dig::default(),
            living: crate::living::Living::new(&self.globals.combat),
            combat_rules: None,
            last_move: [0.0; 3],
            dimension,
            load_timer: 60,
            in_lava: false,
            in_powder_snow: false,
            next_menu_id: 1,
            menu_generation: 0,
            ender_at: None,
            using: None,
            cooldowns: std::collections::HashMap::new(),
            ack: -1,
            stabbed_entities: std::collections::HashMap::new(),
            list_display_name: None,
            team: None,
            hide_armor: false,
            cosmetic_armor: None,
            equipment_dirty: false,
            seat: None,
        };
        Self::send_abilities(&p);
        let initial_tp_id = p.next_teleport;
        p.pending_teleport = Some(initial_tp_id);
        p.send(&PlayerPosition {
            teleport_id: initial_tp_id,
            pos: s,
            delta: [0.0; 3],
            yaw,
            pitch: 0.0,
            relatives: 0,
        });
        p.next_teleport += 1;
        let uuid = p.uuid();
        self.guard.on_teleport(uuid, s, initial_tp_id);
        if let Some(brand) = carry_brand.as_deref() {
            self.guard
                .packet_time(uuid, self.start_instant.elapsed().as_nanos() as u64);
            self.guard.client_brand(uuid, brand);
        }
        p.send(&SetHeldSlot(p.inventory.selected as i32));
        let mut out = Vec::new();
        p.inv_menu.full_state(&p.inventory, &mut out);
        Self::send_syncs(&self.globals, &p, out);
        let x = &p.carry.xp;
        p.send(&SetExperience {
            progress: x.progress,
            level: x.level,
            total: x.total,
        });

        // Tab list: everyone (including the newcomer) to the newcomer; the newcomer to others.
        use info_action::*;
        let actions =
            ADD_PLAYER | UPDATE_GAME_MODE | UPDATE_LISTED | UPDATE_LATENCY | UPDATE_LIST_ORDER | UPDATE_HAT;
        let mut entries: Vec<PlayerInfoEntry> = self
            .players
            .iter()
            .map(|o| Self::info_entry_for(o, true, v))
            .collect();
        entries.push(Self::info_entry_for(&p, true, v));
        p.send(&PlayerInfoUpdate { actions, entries });
        for o in &self.players {
            let me = PlayerInfoUpdate {
                actions,
                entries: vec![Self::info_entry_for(&p, true, o.carry.version)],
            };
            o.send(&me);
        }
        tracing::info!(
            "{} entered {} (protocol {})",
            p.carry.profile.name,
            self.name,
            v.number()
        );
        let uuid = p.uuid();
        self.players.push(p);
        self.by_uuid.insert(uuid, self.players.len() - 1);
        self.fire(&mut hk::PlayerJoin { player: uuid });
    }

    /// Removes a player and tells everyone else.
    fn remove(&mut self, uuid: Uuid, reason: LeaveReason) -> Option<Player> {
        // Paper `PlayerList.remove` closes the menus before the quit event: what the cursor,
        // the crafting grid or a workstation held is in the inventory the hooks see.
        self.close_all_menus(uuid);
        self.index(uuid)?;
        self.fire(&mut hk::PlayerLeave { player: uuid, reason });
        self.clear_sign_editor(uuid);
        self.guard.player_left(uuid);
        if let Some(i) = self.index(uuid) {
            self.leave_seat(i);
        }
        // A hook may have opened another one.
        self.close_all_menus(uuid);
        let i = self.index(uuid)?;
        let dig = self.players[i].dig;
        if dig.destroying
            && let Some(pos) = dig.pos
        {
            self.destroy_block_progress(i, pos, -1);
        }
        let p = self.players.swap_remove(i);
        self.by_uuid.remove(&uuid);
        if i < self.players.len() {
            // `swap_remove` moved the former tail player into slot `i`.
            let moved = self.players[i].uuid();
            self.by_uuid.insert(moved, i);
        }
        let gone_entity = RemoveEntities(vec![p.carry.entity_id]);
        let gone_info = PlayerInfoRemove(vec![uuid]);
        // `p.seen_slots` still uses the pre-removal slots: the old tail moved into `i`.
        let old_last = self.players.len();
        for j in 0..self.players.len() {
            let old_j = if j == i { old_last } else { j };
            if p.seen_slots.contains(old_j) {
                self.players[j].send(&gone_entity);
            }
        }
        for o in &mut self.players {
            o.seen_by.remove(&uuid);
            o.seen_slots.remap_removed(i, old_last);
            o.tracks.remap_removed(i, old_last);
            o.hidden_from.remove(&uuid);
            o.send(&gone_info);
        }
        for e in &mut self.items {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.projectiles {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.explosives {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.mobs {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.dragons {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.clouds {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.cushions {
            e.forget(&uuid);
        }
        for e in &mut self.orbs {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.fishing_bobbers {
            e.seen_by.remove(&uuid);
        }
        for e in &mut self.lightning {
            e.seen_by.remove(&uuid);
        }
        let v = p.carry.version;
        let mut p = p;
        {
            let carry = &mut p.carry;
            let tx = carry.tx.clone();
            carry.mirror.clear(&tx, v);
        }
        // The leaving client forgets this instance's tab entries (entities go with the world).
        let others: Vec<Uuid> = self.players.iter().map(Player::uuid).collect();
        if !others.is_empty() {
            p.send(&PlayerInfoRemove(others));
        }
        p.send(&PlayerInfoRemove(vec![uuid]));
        Some(p)
    }

    fn handle_packet(&mut self, uuid: Uuid, body: &[u8]) {
        let Some(i) = self.index(uuid) else { return };
        let uuid = self.players[i].uuid();
        self.guard
            .packet_time(uuid, self.start_instant.elapsed().as_nanos() as u64);
        let v = self.players[i].carry.version;
        let Ok((kind, r)) = split(body, v, State::Play, Direction::Serverbound) else {
            return;
        };
        // Paper `isImmobile`: the dead cannot touch blocks, items or menus until they respawn.
        if self.players[i].living.dead
            && matches!(
                kind,
                K::PlayServerboundPlayerAction
                    | K::PlayServerboundUseItemOn
                    | K::PlayServerboundUseItem
                    | K::PlayServerboundSignUpdate
                    | K::PlayServerboundContainerClick
                    | K::PlayServerboundContainerButtonClick
                    | K::PlayServerboundRenameItem
                    | K::PlayServerboundSetCarriedItem
                    | K::PlayServerboundSetCreativeModeSlot
            )
        {
            return;
        }
        // `hasClientLoaded`: what is on its way when a player changes instance was meant for the
        // blocks and entity numbers of the old one.
        if self.players[i].load_timer > 0
            && matches!(
                kind,
                K::PlayServerboundPlayerAction
                    | K::PlayServerboundUseItemOn
                    | K::PlayServerboundUseItem
                    | K::PlayServerboundInteract
                    | K::PlayServerboundAttack
                    | K::PlayServerboundSpectateEntity
                    | K::PlayServerboundSpectatorAction
            )
        {
            return;
        }
        match kind {
            K::PlayServerboundAcceptTeleportation => {
                if let Ok(a) = decode::<AcceptTeleportation>(r, v) {
                    let confirmed = {
                        let p = &mut self.players[i];
                        if p.pending_teleport == Some(a.id) {
                            p.pending_teleport = None;
                            // Clients before 1.21.4 have no `player_loaded`; the spawn teleport
                            // confirmation stands in for it.
                            if p.carry.version < ProtocolVersion::V769 {
                                p.load_timer = 0;
                            }
                            true
                        } else {
                            false
                        }
                    };
                    if confirmed {
                        self.guard.teleport_confirmed(uuid, a.id);
                    }
                    // 26.3+ clients answer with the position older ones send right behind.
                    if let Some((pos, rot)) = a.at
                        && let Ok(moved) = mc_proto::packets::encode_to_vec(
                            &MovePlayerPosRot(MovePlayer {
                                pos: Some(pos),
                                rot: Some(rot),
                                on_ground: false,
                                horizontal_collision: false,
                            }),
                            v,
                        )
                    {
                        self.handle_packet(uuid, &moved);
                    }
                }
            }
            K::PlayServerboundMovePlayerPos
            | K::PlayServerboundMovePlayerPosRot
            | K::PlayServerboundMovePlayerRot
            | K::PlayServerboundMovePlayerStatusOnly => {
                let m = match kind {
                    K::PlayServerboundMovePlayerPos => decode::<MovePlayerPos>(r, v).map(|m| m.0),
                    K::PlayServerboundMovePlayerPosRot => decode::<MovePlayerPosRot>(r, v).map(|m| m.0),
                    K::PlayServerboundMovePlayerRot => decode::<MovePlayerRot>(r, v).map(|m| m.0),
                    _ => decode::<MovePlayerStatusOnly>(r, v).map(|m| m.0),
                };
                let Ok(m) = m else { return };
                // Vanilla ignores movement until the client confirmed the last teleport.
                if self.players[i].pending_teleport.is_some() {
                    return;
                }
                // `handleMovePlayer`: a passenger only turns its head.
                if self.players[i].seat.is_some() {
                    let p = &mut self.players[i];
                    if let Some((yaw, pitch)) = m.rot
                        && yaw.is_finite()
                        && pitch.is_finite()
                    {
                        p.yaw = yaw;
                        p.pitch = pitch.clamp(-90.0, 90.0);
                    }
                    p.last_move = [0.0; 3];
                    return;
                }
                let from = self.players[i].pos;
                let to = m.pos.unwrap_or(from);
                let (req_yaw, req_pitch) = m.rot.unwrap_or((self.players[i].yaw, self.players[i].pitch));
                let jump_boost_amp = self
                    .effect_amp(i, "minecraft:jump_boost")
                    .and_then(|a| u8::try_from(a).ok());
                let speed_amp = self
                    .effect_amp(i, "minecraft:speed")
                    .and_then(|a| u8::try_from(a).ok());
                let slowness_amp = self
                    .effect_amp(i, "minecraft:slowness")
                    .and_then(|a| u8::try_from(a).ok());
                let slow_falling = self.effect_amp(i, "minecraft:slow_falling").is_some();
                let levitation_amp = self
                    .effect_amp(i, "minecraft:levitation")
                    .and_then(|a| u8::try_from(a).ok());
                let in_water = {
                    let p = &self.players[i];
                    physics::in_water(
                        &self.world,
                        &self.maps.blocks,
                        physics::entity_box(from, 0.6, p.height()),
                    )
                };
                let dolphins_grace = self.effect_amp(i, "minecraft:dolphins_grace").is_some();
                let has_weaving = self.effect_amp(i, "minecraft:weaving").is_some();
                let water_movement_efficiency = self.players[i]
                    .living
                    .attrs
                    .value(self.globals.attrs.water_movement_efficiency);
                let can_walk_on_powder_snow = {
                    let stack = crate::living::equipped(&self.players[i].inventory, Some(36));
                    !stack.is_empty() && self.globals.items.info(stack.item).name == "minecraft:leather_boots"
                };
                let move_speed = self.players[i]
                    .living
                    .attrs
                    .value(self.globals.attrs.movement_speed);
                let unfrosted_speed = self.unfrosted_speed(i, move_speed);
                let sneaking_speed = self.players[i]
                    .living
                    .attrs
                    .value(self.globals.attrs.sneaking_speed);
                let nearby_mobs = if self.mobs.is_empty() {
                    0
                } else {
                    // Mobs push the player on its client (`LivingEntity.pushEntities`).
                    let area = physics::inflate(
                        physics::entity_box(from, 0.6, self.players[i].height()),
                        0.6,
                        0.5,
                        0.6,
                    );
                    self.mobs
                        .iter()
                        .filter(|m| !m.removed && physics::intersects(&area, &m.bounding_box()))
                        .count()
                };
                let now_nanos = self.start_instant.elapsed().as_nanos() as u64;
                let verdict = {
                    let p = &self.players[i];
                    let ctx = crate::guard::MoveContext {
                        player: uuid,
                        version: p.carry.version,
                        from,
                        to,
                        yaw: req_yaw,
                        pitch: req_pitch,
                        on_ground: m.on_ground,
                        was_on_ground: p.on_ground,
                        sprinting: p.client_sprinting,
                        sneaking: p.sneaking,
                        flying: p.flying,
                        may_fly: p.may_fly,
                        gliding: p.gliding(),
                        game_mode: p.game_mode,
                        using_item: p.using.as_ref().is_some_and(|u| {
                            // `UseEffects` of spears: no slowdown while charging.
                            !self.globals.uses.kinetic_weapons.contains_key(&u.item.item)
                        }),
                        sneaking_speed,
                        nearby_mobs,
                        move_speed,
                        unfrosted_speed,
                        jump_boost_amp,
                        speed_amp,
                        slowness_amp,
                        slow_falling,
                        levitation_amp,
                        spin_ticks: p.spin_ticks,
                        in_water,
                        in_lava: p.in_lava,
                        dolphins_grace,
                        water_movement_efficiency,
                        has_weaving,
                        can_walk_on_powder_snow,
                        was_in_powder_snow: p.in_powder_snow,
                        fall_distance: p.living.fall_distance,
                        eye_height: p.eye_height(),
                        height: p.height(),
                        world: &self.world,
                        blocks: &self.maps.blocks,
                        now_nanos,
                    };
                    self.guard.movement_ctx(&ctx)
                };
                if verdict == crate::guard::Verdict::Setback {
                    self.teleport_index(i, from, None);
                    return;
                }
                if let Some(pos) = m.pos
                    && pos.iter().all(|c| c.is_finite() && c.abs() < 3.0e7)
                {
                    if pos != from && !self.registry.hooks.player_move.is_empty() {
                        let mut ev = hk::PlayerMove {
                            player: uuid,
                            from,
                            to: pos,
                            cancelled: false,
                        };
                        self.fire(&mut ev);
                        let Some(i) = self.index(uuid) else { return };
                        if ev.cancelled {
                            self.teleport_index(i, from, None);
                            return;
                        }
                        if ev.to != pos && ev.to.iter().all(|v| v.is_finite() && v.abs() < 3.0e7) {
                            self.teleport_index(i, ev.to, None);
                            return;
                        }
                        // A hook that teleported the player (void recovery, arena move, ...)
                        // wins: this packet's position and rotation no longer apply, and the
                        // client has to confirm the teleport before its next move counts.
                        // Without this the teleport was overwritten a few lines below, which
                        // left the server position in the void and the spawn yaw unset.
                        if self.players[i].pending_teleport.is_some() {
                            return;
                        }
                    }
                    let Some(i) = self.index(uuid) else { return };
                    let p = &mut self.players[i];
                    let d = [pos[0] - p.pos[0], pos[1] - p.pos[1], pos[2] - p.pos[2]];
                    p.last_move = d;
                    // A client that leaves the ground moving up jumped (`jumpFromGround`).
                    if p.on_ground && !m.on_ground && d[1] > 0.0 {
                        p.living.add_exhaustion(if p.sprinting { 0.2 } else { 0.05 });
                    }
                    if p.sprinting && m.on_ground {
                        p.living
                            .add_exhaustion(0.1 * ((d[0] * d[0] + d[2] * d[2]).sqrt() as f32));
                    }
                    p.pos = pos;
                    let in_powder_snow = {
                        let p = &self.players[i];
                        physics::inside_powder_snow(
                            &self.world,
                            &self.maps.blocks,
                            from,
                            pos,
                            0.6,
                            p.height(),
                        )
                    };
                    let in_water = self.in_water_at(pos);
                    let p = &mut self.players[i];
                    p.in_powder_snow = in_powder_snow;
                    if p.game_mode != 3
                        && !p.living.dead
                        && let Some(fall) = p.living.check_fall(d[1], m.on_ground, in_water)
                    {
                        self.fall_damage(i, fall);
                    }
                }
                let Some(i) = self.index(uuid) else { return };
                let p = &mut self.players[i];
                if let Some((yaw, pitch)) = m.rot
                    && yaw.is_finite()
                    && pitch.is_finite()
                {
                    p.yaw = yaw;
                    p.pitch = pitch.clamp(-90.0, 90.0);
                }
                p.on_ground = m.on_ground;
            }
            K::PlayServerboundPlayerAbilities => {
                if let Ok(abilities) = decode::<PlayerAbilitiesIn>(r, v) {
                    let allowed = {
                        let p = &self.players[i];
                        p.may_fly || matches!(p.game_mode, 1 | 3)
                    };
                    if allowed {
                        let mut cancelled = false;
                        if !self.registry.hooks.toggle_flight.is_empty() {
                            let mut ev = hk::ToggleFlight {
                                player: uuid,
                                flying: abilities.flying,
                                cancelled: false,
                            };
                            self.fire(&mut ev);
                            cancelled = ev.cancelled;
                        }
                        if let Some(i) = self.index(uuid) {
                            if !cancelled {
                                self.players[i].flying = abilities.flying;
                            } else {
                                Self::send_abilities(&self.players[i]);
                            }
                        }
                    } else {
                        Self::send_abilities(&self.players[i]);
                    }
                    if let Some(i) = self.index(uuid) {
                        // A client whose flight was refused flies until it hears about it.
                        let accepted = !abilities.flying || self.players[i].flying;
                        self.guard.client_flight(uuid, abilities.flying, accepted);
                    }
                }
            }
            K::PlayServerboundPlayerInput => {
                if let Ok(inp) = decode::<PlayerInput>(r, v) {
                    let shift = inp.flags & PlayerInput::SHIFT != 0;
                    if shift && self.players[i].seat.is_some() {
                        self.stand_up(uuid);
                    }
                    // Older clients send this only while they sit.
                    if v < ProtocolVersion::V768 {
                        return;
                    }
                    let Some(i) = self.index(uuid) else { return };
                    self.guard.player_input(uuid, inp.flags);
                    self.set_sneaking(i, shift);
                }
            }
            K::PlayServerboundCustomPayload => {
                if let Ok(p) = decode::<PlayCustomPayloadIn>(r, v)
                    && p.0.channel == "minecraft:brand"
                    && let Ok(brand) = mc_proto::Reader::new(&p.0.data).string(32767)
                {
                    self.set_client_brand(uuid, &brand);
                }
            }
            K::PlayServerboundPlayerCommand => {
                if let Ok(c) = decode::<PlayerCommand>(r, v) {
                    match c.action {
                        PlayerAction::PressShift => self.set_sneaking(i, true),
                        PlayerAction::ReleaseShift => self.set_sneaking(i, false),
                        PlayerAction::StartFallFlying => self.start_gliding(i),
                        _ => {}
                    }
                    let Some(i) = self.index(uuid) else {
                        return;
                    };
                    let p = &mut self.players[i];
                    if matches!(
                        c.action,
                        PlayerAction::StartSprinting | PlayerAction::StopSprinting
                    ) && p.speed_in_flight > 0
                    {
                        p.speed_crossed = true;
                    }
                    match c.action {
                        PlayerAction::StartSprinting => {
                            p.sprinting = true;
                            p.client_sprinting = true;
                        }
                        PlayerAction::StopSprinting => {
                            p.sprinting = false;
                            p.client_sprinting = false;
                        }
                        _ => {}
                    }
                }
            }
            K::PlayServerboundSwing | K::PlayServerboundPunch => {
                if let Ok(sw) = decode::<Swing>(r, v) {
                    self.broadcast_swing(i, sw.hand, true);
                }
            }
            K::PlayServerboundChunkBatchReceived => {
                if let Ok(c) = decode::<ChunkBatchReceived>(r, v) {
                    // Vanilla PlayerChunkSender.onChunkBatchReceivedByClient.
                    let view = &mut self.players[i].view;
                    view.unacked = view.unacked.saturating_sub(1);
                    let d = c.desired_chunks_per_tick;
                    view.desired_per_tick = if d.is_nan() { 0.01 } else { d.clamp(0.01, 64.0) };
                    if view.unacked == 0 {
                        view.quota = 1.0;
                    }
                    view.max_unacked = 10;
                }
            }
            K::PlayServerboundKeepAlive => {
                if let Ok(k) = decode::<KeepAliveIn>(r, v) {
                    let p = &mut self.players[i];
                    if let Some((id, sent)) = p.keepalive
                        && id == k.0
                    {
                        // Vanilla smooths latency: (old * 3 + new) / 4.
                        let ms = sent.elapsed().as_millis() as i32;
                        p.latency = (p.latency * 3 + ms) / 4;
                        p.keepalive = None;
                    }
                }
            }
            K::PlayServerboundChat => {
                if let Ok(c) = decode::<Chat>(r, v) {
                    if self.illegal_text(uuid, &c.message) {
                        return;
                    }
                    let mut ev = hk::Chat {
                        player: uuid,
                        message: c.message,
                        rendered: None,
                        cancelled: false,
                    };
                    self.fire(&mut ev);
                    if !ev.cancelled {
                        let name = self.player_name(uuid).unwrap_or_default().to_owned();
                        let line = ev
                            .rendered
                            .unwrap_or_else(|| mc_text::Component::text(format!("<{name}> {}", ev.message)));
                        self.broadcast_message(&line);
                    }
                }
            }
            K::PlayServerboundChatCommand => {
                if let Ok(c) = decode::<ChatCommand>(r, v) {
                    if self.illegal_text(uuid, &c.command) {
                        return;
                    }
                    self.command(i, &c.command);
                }
            }
            K::PlayServerboundPlayerAction => {
                if let Ok(a) = decode::<PlayerActionIn>(r, v) {
                    self.player_action(i, a);
                }
            }
            K::PlayServerboundUseItemOn => {
                if let Ok(u) = decode::<UseItemOn>(r, v) {
                    self.use_item_on(i, u);
                }
            }
            K::PlayServerboundSignUpdate => {
                if let Ok(update) = decode::<SignUpdate>(r, v) {
                    self.update_sign(i, update);
                }
            }
            K::PlayServerboundPlayerLoaded => self.players[i].load_timer = 0,
            K::PlayServerboundInteract => {
                if let Ok(pk) = decode::<mc_proto::packets::combat::InteractEntity>(r, v) {
                    if pk.action == mc_proto::packets::combat::InteractAction::Attack {
                        self.guard.attack_sent(uuid);
                    }
                    self.interact_entity(i, pk);
                }
            }
            // Since 26.1 attacks and a spectator's clicks are packets of their own.
            K::PlayServerboundAttack
            | K::PlayServerboundSpectateEntity
            | K::PlayServerboundSpectatorAction => {
                use mc_proto::packets::combat::{
                    AttackEntity, InteractAction, InteractEntity, SpectateEntity,
                };
                let target = if kind == K::PlayServerboundAttack {
                    decode::<AttackEntity>(r, v).ok().map(|a| a.entity_id)
                } else {
                    decode::<SpectateEntity>(r, v).ok().and_then(|s| s.entity_id)
                };
                if let Some(entity_id) = target {
                    self.guard.attack_sent(uuid);
                    let sneaking = self.players[i].sneaking;
                    self.interact_entity(
                        i,
                        InteractEntity {
                            entity_id,
                            action: InteractAction::Attack,
                            sneaking,
                        },
                    );
                }
            }
            K::PlayServerboundClientCommand => {
                if let Ok(c) = decode::<mc_proto::packets::combat::ClientCommand>(r, v) {
                    self.client_command(i, c);
                }
            }
            K::PlayServerboundPong => {
                if let Ok(p) = decode::<PlayPong>(r, v) {
                    self.guard.transaction(uuid, p.0);
                }
            }
            K::PlayServerboundUseItem => {
                if let Ok(u) = decode::<UseItem>(r, v) {
                    let p = &mut self.players[i];
                    p.ack = p.ack.max(u.sequence);
                    // `ServerGamePacketListenerImpl.handleUseItem` snaps to the rotation in
                    // this packet before firing the interaction event and calling Item.use.
                    // Using the last movement rotation makes buckets/projectiles act on a
                    // stale ray when that movement was delayed or rejected.
                    // Clients before 1.21 (protocol 767) do not send it: their last movement
                    // rotation stands.
                    if v >= ProtocolVersion::V767 && u.yaw.is_finite() && u.pitch.is_finite() {
                        p.yaw = wrap_degrees(u.yaw);
                        p.pitch = wrap_degrees(u.pitch).clamp(-90.0, 90.0);
                    }
                    let mut ev = hk::Interact {
                        player: uuid,
                        action: hk::InteractAction::RightClickAir,
                        pos: None,
                        face: 0,
                        hand: u.hand,
                        cancelled: false,
                    };
                    self.fire(&mut ev);
                    if !ev.cancelled
                        && let Some(i) = self.index(uuid)
                        && self.players[i].game_mode != 3
                        && !self.use_bucket(i, u.hand)
                        && let Some(i) = self.index(uuid)
                        && !self.use_boost_rocket(i, u.hand)
                        && let Some(i) = self.index(uuid)
                        && !self.use_fishing_rod(i, u.hand)
                        && let Some(i) = self.index(uuid)
                        && !self.throw_item(i, u.hand)
                        && let Some(i) = self.index(uuid)
                        && !self.equip_from_hand(i, u.hand)
                        && let Some(i) = self.index(uuid)
                    {
                        // Eating, drawing or blocking does not swing the arm.
                        self.start_using(i, u.hand);
                    } else if !ev.cancelled && self.index(uuid).is_some() {
                        self.swing_for_use(uuid, u.hand);
                    }
                }
            }
            K::PlayServerboundContainerClick => {
                if let Ok(c) = decode::<ContainerClick>(r, v) {
                    self.container_click(i, &c);
                }
            }
            K::PlayServerboundContainerButtonClick => {
                if let Ok(c) = decode::<ContainerButtonClick>(r, v) {
                    self.enchant_click(i, c.container_id, c.button);
                }
            }
            K::PlayServerboundRenameItem => {
                if let Ok(c) = decode::<RenameItem>(r, v) {
                    self.anvil_rename(i, &c.0);
                }
            }
            K::PlayServerboundContainerClose => {
                if let Ok(c) = decode::<ContainerCloseIn>(r, v) {
                    if self.menu_id(uuid) == Some(c.0) {
                        self.fire(&mut hk::ClientMenuClose {
                            player: uuid,
                            container: c.0,
                        });
                    }
                    if let Some(i) = self.index(uuid) {
                        self.close_menu(i, c.0);
                    }
                }
            }
            K::PlayServerboundSetCarriedItem => {
                if let Ok(c) = decode::<SetCarriedItemIn>(r, v)
                    && (0..9).contains(&c.0)
                {
                    let slot = c.0 as usize;
                    if self.players[i].inventory.selected != slot {
                        self.players[i].inventory.selected = slot;
                        self.stop_using(i);
                    }
                }
            }
            K::PlayServerboundSetCreativeModeSlot => {
                if let Ok(c) = decode::<SetCreativeModeSlot>(r, v) {
                    self.creative_slot(i, &c);
                }
            }
            K::PlayServerboundCommandSuggestion => {
                if let Ok(q) = decode::<CommandSuggestion>(r, v) {
                    let perms = self.players[i].carry.perms;
                    let reg = self.registry.clone();
                    let s = reg
                        .commands
                        .suggest(&q.command, perms, |sq| match reg.suggest.get(&sq.node) {
                            Some(f) => f(self, uuid, sq.remaining),
                            None => (0, Vec::new()),
                        });
                    self.players[i].send(&CommandSuggestions {
                        id: q.id,
                        start: s.start as i32,
                        length: s.length as i32,
                        matches: s.matches.into_iter().map(|m| (m, None)).collect(),
                    });
                }
            }
            _ => {}
        }
    }

    /// Dispatch using the same restrictions and permissions as a client packet.
    pub fn execute_command(&mut self, p: Uuid, line: &str) {
        if let Some(i) = self.index(p) {
            self.command(i, line.trim_start_matches('/'));
        }
    }

    /// Runs a command line (without `/`) through the instance's command tree.
    fn command(&mut self, i: usize, line: &str) {
        let uuid = self.players[i].uuid();
        let mut ev = hk::CommandPreprocess {
            player: uuid,
            line: line.to_owned(),
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            return;
        }
        let line = ev.line;
        let Some(i) = self.index(uuid) else { return };
        let perms = self.players[i].carry.perms;
        let reg = self.registry.clone();
        match reg.commands.parse(&line, perms) {
            Ok(parsed) => (parsed.handler.0)(self, uuid, &parsed),
            Err(e) => {
                let p = &self.players[i];
                let content = e.to_component(&line).to_nbt(p.carry.version.number());
                p.send(&SystemChat {
                    content,
                    overlay: false,
                });
            }
        }
    }

    /// `Level.setBlock`: changes the world and queues the change for the watching players.
    fn set_block(&mut self, pos: BlockPos, state: BlockState) -> bool {
        let old = self.block_at(pos);
        let changed = self.set_block_quiet(pos, state);
        if changed {
            self.block_changed(pos, old, state);
        }
        changed
    }

    /// `setBlock` with `UPDATE_NONE`... but still sent to clients: no neighbour reactions.
    fn set_block_quiet(&mut self, pos: BlockPos, state: BlockState) -> bool {
        let old = self.block_at(pos);
        let changed = self
            .world
            .set_block(pos.x, pos.y, pos.z, state, &self.maps.blocks);
        if changed {
            self.block_changes.push(pos);
            self.guard.block_changed(pos, old, state);
        }
        changed
    }

    fn block_at(&self, pos: BlockPos) -> BlockState {
        self.world.block(pos.x, pos.y, pos.z)
    }

    fn proto_state(&self, s: BlockState, v: ProtocolVersion) -> i32 {
        match &self.maps.tables[&v].chunk.block_remap {
            Some(m) => m.get(s.0 as usize).copied().unwrap_or(0) as i32,
            None => s.0 as i32,
        }
    }

    fn send_block(&self, i: usize, pos: BlockPos) {
        let p = &self.players[i];
        let state = self.proto_state(self.block_at(pos), p.carry.version);
        p.send(&BlockUpdate { pos, state });
    }

    /// `ChunkHolder.broadcastChanges`: one `block_update` for a single change in a section,
    /// `section_blocks_update` for more, to every player that has the chunk.
    fn broadcast_blocks(&mut self) {
        if self.block_changes.is_empty() {
            return;
        }
        let mut changes = std::mem::take(&mut self.block_changes);
        changes.sort_unstable_by_key(|p| (p.x >> 4, p.z >> 4, p.y >> 4, p.x, p.y, p.z));
        changes.dedup();
        let mut start = 0;
        while start < changes.len() {
            let sec = |p: &BlockPos| (p.x >> 4, p.y >> 4, p.z >> 4);
            let key = sec(&changes[start]);
            let end = start + changes[start..].iter().take_while(|p| sec(p) == key).count();
            let group = &changes[start..end];
            let chunk = ChunkPos::new(key.0, key.2);
            // The block states only depend on the protocol version: read the blocks once and
            // encode once per version instead of once per player.
            let states: Vec<_> = group.iter().map(|q| self.block_at(*q)).collect();
            let single = group.len() == 1;
            let mut cache = VersionBodies::default();
            for p in &self.players {
                if !p.view.sent.contains(&chunk) {
                    continue;
                }
                let v = p.carry.version;
                if single {
                    if let Some(body) = cache.get_with(v, || BlockUpdate {
                        pos: group[0],
                        state: self.proto_state(states[0], v),
                    }) {
                        p.carry.tx.send_body_shared(body);
                    }
                } else {
                    let section = [key.0, key.1, key.2];
                    if let Some(body) = cache.get_with(v, || SectionBlocksUpdate {
                        section,
                        blocks: group
                            .iter()
                            .zip(states.iter())
                            .map(|(q, st)| {
                                let local = (((q.x & 15) << 8) | ((q.z & 15) << 4) | (q.y & 15)) as u16;
                                (local, self.proto_state(*st, v))
                            })
                            .collect(),
                    }) {
                        p.carry.tx.send_body_shared(body);
                    }
                }
            }
            start = end;
        }
    }

    /// `ServerGamePacketListenerImpl.tick`: acknowledge predicted block changes.
    fn send_acks(&mut self) {
        for p in &mut self.players {
            if p.ack > -1 {
                p.send(&BlockChangedAck(p.ack));
                p.ack = -1;
            }
        }
    }

    fn set_game_mode(&mut self, i: usize, mode: u8) {
        self.players[i].game_mode = mode;
        self.players[i].may_fly = matches!(mode, 1 | 3);
        if mode == 3 {
            self.players[i].flying = true;
            self.stop_using(i);
        } else if mode != 1 {
            self.players[i].flying = false;
        }
        Self::send_abilities(&self.players[i]);
        self.players[i].send(&GameEvent {
            event: 3,
            param: mode as f32,
        });
        let uuid = self.players[i].uuid();
        for o in &self.players {
            o.send(&PlayerInfoUpdate {
                actions: info_action::UPDATE_GAME_MODE,
                entries: vec![PlayerInfoEntry {
                    game_mode: mode as i32,
                    ..Self::info_entry(&self.players[i], false)
                }],
            });
            let _ = uuid;
        }
    }

    /// `WorldBorder.isWithinBounds(BlockPos)`.
    fn in_world_border(&self, pos: BlockPos) -> bool {
        self.world_border.is_none_or(|(x, z, size)| {
            let r = size / 2.0;
            (x - r..x + r).contains(&(pos.x as f64)) && (z - r..z + r).contains(&(pos.z as f64))
        })
    }

    /// `isWithinBlockInteractionRange(pos, 1.0)`: eye to block box within reach + 1.
    fn within_reach(&self, i: usize, pos: BlockPos) -> bool {
        let p = &self.players[i];
        let range = if p.game_mode == 1 { 5.0 } else { 4.5 } + 1.0;
        let eye = [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]];
        let lo = [pos.x as f64, pos.y as f64, pos.z as f64];
        let mut d2 = 0.0;
        for k in 0..3 {
            let d = (lo[k] - eye[k]).max(0.0).max(eye[k] - (lo[k] + 1.0));
            d2 += d * d;
        }
        d2 < range * range
    }

    fn miner<'a>(&self, i: usize, p: &'a Player) -> Miner<'a> {
        let eye = BlockPos::new(
            p.pos[0].floor() as i32,
            (p.pos[1] + p.eye_height()).floor() as i32,
            p.pos[2].floor() as i32,
        );
        let eye_in_water = self
            .maps
            .blocks
            .info(self.block_at(eye))
            .fluid
            .is_some_and(|f| !f.lava);
        let haste_amp = match (
            self.effect_amp(i, "minecraft:haste"),
            self.effect_amp(i, "minecraft:conduit_power"),
        ) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let fatigue_amp = self.effect_amp(i, "minecraft:mining_fatigue");
        Miner {
            held: p.inventory.selected_item(),
            helmet: &p.inventory.items[39],
            on_ground: p.on_ground,
            eye_in_water,
            haste_amp,
            fatigue_amp,
        }
    }

    fn destroy_progress(&self, i: usize, state: BlockState) -> f32 {
        let p = &self.players[i];
        self.maps
            .mining
            .destroy_progress(self.miner(i, p), state, &self.maps.blocks)
    }

    /// `ServerLevel.destroyBlockProgress`: crack animation for other players within 32 blocks.
    fn destroy_block_progress(&self, i: usize, pos: BlockPos, progress: i32) {
        let me = &self.players[i];
        let pk = BlockDestruction {
            id: me.carry.entity_id,
            pos,
            progress: progress as i8,
        };
        for o in &self.players {
            if o.uuid() == me.uuid() || me.hidden_from.contains(&o.uuid()) {
                continue;
            }
            let d = [
                pos.x as f64 - o.pos[0],
                pos.y as f64 - o.pos[1],
                pos.z as f64 - o.pos[2],
            ];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 1024.0 {
                o.send(&pk);
            }
        }
    }

    /// `blockActionRestricted`: adventure (without `can_break`) and spectator.
    fn restricted(&self, i: usize) -> bool {
        matches!(self.players[i].game_mode, 2 | 3)
    }

    fn player_action(&mut self, i: usize, a: PlayerActionIn) {
        match a.action {
            DigAction::StartDestroy | DigAction::AbortDestroy | DigAction::StopDestroy => {
                let p = &mut self.players[i];
                p.ack = p.ack.max(a.sequence);
                if a.action == DigAction::StartDestroy {
                    p.dig.face = a.face;
                }
                self.block_break_action(i, a.pos, a.action);
            }
            DigAction::DropItem | DigAction::DropAll => {
                if self.players[i].game_mode == 3 {
                    return;
                }
                let p = &mut self.players[i];
                let sel = p.inventory.selected;
                let n = if a.action == DigAction::DropAll {
                    p.inventory.items[sel].count
                } else {
                    1
                };
                let dropped = p.inventory.items[sel].split(n);
                self.drop_items(i, vec![dropped]);
            }
            DigAction::SwapHands => {
                if self.players[i].game_mode != 3 {
                    let sel = self.players[i].inventory.selected;
                    self.players[i].inventory.items.swap(sel, OFFHAND);
                    self.stop_using(i);
                }
            }
            DigAction::ReleaseUseItem => self.release_using(i),
            DigAction::CancelUseItem => self.stop_using(i),
            DigAction::ChangeDestroyDirection => self.players[i].dig.face = a.face,
            DigAction::Stab => self.piercing_jab(i),
        }
    }

    /// `ServerPlayerGameMode.handleBlockBreakAction`.
    fn block_break_action(&mut self, i: usize, pos: BlockPos, action: DigAction) {
        if !self.within_reach(i, pos) {
            return; // Paper: silently ignore unreasonably far digging
        }
        let uuid = self.players[i].uuid();
        if !self.guard.block_action(uuid, pos) {
            self.send_block(i, pos);
            return;
        }
        let max_y = self.world.dim.min_y() + self.world.dim.sections as i32 * 16 - 1;
        if pos.y > max_y {
            self.send_block(i, pos);
            return;
        }
        let tick = self.ticks as i32;
        match action {
            DigAction::StartDestroy => {
                let uuid = self.players[i].uuid();
                let mut ev = hk::Interact {
                    player: uuid,
                    action: hk::InteractAction::LeftClickBlock,
                    pos: Some(pos),
                    face: 1,
                    hand: 0,
                    cancelled: false,
                };
                self.fire(&mut ev);
                let Some(i) = self.index(uuid) else { return };
                if ev.cancelled {
                    self.send_block(i, pos);
                    return;
                }
                if !self.in_world_border(pos) {
                    self.send_block(i, pos); // `Level.mayInteract`
                    return;
                }
                if self.players[i].game_mode == 1 {
                    self.destroy_and_ack(i, pos);
                    return;
                }
                if self.restricted(i) {
                    self.send_block(i, pos);
                    return;
                }
                let state = self.block_at(pos);
                let air = self.maps.blocks.info(state).is_air;
                let mut f = if air { 1.0 } else { self.destroy_progress(i, state) };
                self.players[i].dig.start_tick = tick;
                if !air {
                    let mut ev = hk::BlockDamage {
                        player: uuid,
                        pos,
                        state,
                        insta_break: f >= 1.0,
                        cancelled: false,
                    };
                    self.fire(&mut ev);
                    let Some(i2) = self.index(uuid) else { return };
                    if ev.cancelled {
                        let _ = i2;
                        return;
                    }
                    if ev.insta_break {
                        f = 2.0;
                    }
                }
                let Some(i) = self.index(uuid) else { return };
                if !air && f >= 1.0 {
                    self.destroy_and_ack(i, pos);
                } else {
                    if self.players[i].dig.destroying
                        && let Some(old) = self.players[i].dig.pos
                    {
                        self.send_block(i, old);
                    }
                    let stage = (f * 10.0) as i32;
                    let d = &mut self.players[i].dig;
                    d.destroying = true;
                    d.pos = Some(pos);
                    d.last_sent = stage;
                    self.destroy_block_progress(i, pos, stage);
                }
            }
            DigAction::StopDestroy => {
                if self.players[i].dig.pos == Some(pos) {
                    let elapsed = tick - self.players[i].dig.start_tick;
                    let state = self.block_at(pos);
                    if !self.maps.blocks.info(state).is_air {
                        let f = self.destroy_progress(i, state) * (elapsed + 1) as f32;
                        if f >= 0.7 {
                            // Forget the position: a bare STOP for a block put back here
                            // later must not count the time since this dig started.
                            self.players[i].dig.destroying = false;
                            self.players[i].dig.pos = None;
                            self.destroy_block_progress(i, pos, -1);
                            self.destroy_and_ack(i, pos);
                            return;
                        }
                        let d = &mut self.players[i].dig;
                        if d.delayed.is_none() {
                            d.destroying = false;
                            d.delayed = Some((pos, d.start_tick));
                        }
                    }
                }
            }
            _ => {
                let d = &mut self.players[i].dig;
                d.destroying = false;
                let old = d.pos;
                if old.is_some() && old != Some(pos) {
                    d.pos = None;
                    if let Some(o) = old {
                        self.destroy_block_progress(i, o, -1);
                    }
                }
                self.destroy_block_progress(i, pos, -1);
            }
        }
    }

    /// `ServerPlayerGameMode.tick`: delayed destroys and crack progress.
    fn tick_digging(&mut self) {
        let tick = self.ticks as i32;
        let uuids: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
        for uuid in uuids {
            let Some(i) = self.index(uuid) else { continue };
            let d = self.players[i].dig;
            if let Some((pos, start)) = d.delayed {
                let state = self.block_at(pos);
                if self.maps.blocks.info(state).is_air {
                    self.players[i].dig.delayed = None;
                } else if self.increment_progress(i, state, pos, start, tick) >= 1.0 {
                    let d = &mut self.players[i].dig;
                    d.delayed = None;
                    if !d.destroying && d.pos == Some(pos) {
                        d.pos = None;
                    }
                    self.destroy_block(i, pos);
                }
            } else if d.destroying
                && let Some(pos) = d.pos
            {
                let state = self.block_at(pos);
                if self.maps.blocks.info(state).is_air {
                    self.destroy_block_progress(i, pos, -1);
                    let d = &mut self.players[i].dig;
                    d.last_sent = -1;
                    d.destroying = false;
                } else {
                    self.increment_progress(i, state, pos, d.start_tick, tick);
                    self.mining_feedback(i, pos, d, tick);
                }
            }
        }
    }

    /// Up to 26.2 the client makes the hit particles and sounds of its own mining; since
    /// 26.3 it waits for level events 2019 (particles) and 2020 (with the sound).
    fn mining_feedback(&self, i: usize, pos: BlockPos, dig: Dig, tick: i32) {
        let p = &self.players[i];
        if p.carry.version < ProtocolVersion::V777 {
            return;
        }
        p.send(&LevelEvent {
            event: if (tick - dig.start_tick) % 4 == 0 {
                2020
            } else {
                2019
            },
            pos,
            data: i32::from(dig.face.min(5)),
            global: false,
        });
    }

    fn increment_progress(
        &mut self,
        i: usize,
        state: BlockState,
        pos: BlockPos,
        start: i32,
        tick: i32,
    ) -> f32 {
        let f = self.destroy_progress(i, state) * (tick - start + 1) as f32;
        let stage = (f * 10.0) as i32;
        if stage != self.players[i].dig.last_sent {
            self.destroy_block_progress(i, pos, stage);
            self.players[i].dig.last_sent = stage;
        }
        f
    }

    fn destroy_and_ack(&mut self, i: usize, pos: BlockPos) {
        if !self.destroy_block(i, pos) {
            self.send_block(i, pos);
        }
    }

    /// `ServerPlayerGameMode.destroyBlock` (drops arrive with loot tables in P4).
    fn destroy_block(&mut self, i: usize, pos: BlockPos) -> bool {
        let state = self.block_at(pos);
        let p = &self.players[i];
        let held = p.inventory.selected_item().clone();
        if p.game_mode == 1
            && let Some(tool) = self.maps.mining.tool(&held)
            && !tool.can_destroy_blocks_in_creative
        {
            return false;
        }
        if self.maps.blocks.info(state).is_air || self.restricted(i) {
            return false;
        }
        let uuid = self.players[i].uuid();
        let mut ev = hk::BlockBreak {
            player: uuid,
            pos,
            state,
            drop_items: true,
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(uuid) else { return false };
        if ev.cancelled {
            return false;
        }
        if self.players[i].game_mode == 1 {
            self.creative_partner(pos, state);
        }
        // `Block.playerDestroy`: loot with the tool as it was before it took damage, and
        // with the block entity as it was before the block went (shulker contents).
        let creative_box = (self.players[i].game_mode == 1
            && ev.drop_items
            && self.is_class(state, "ShulkerBoxBlock")
            && self.shulker_contents(pos).is_some())
        .then(|| self.block_drops(pos, state, Some(&held), true, None));
        let drops = if self.players[i].game_mode != 1
            && ev.drop_items
            && self.maps.mining.has_correct_tool(&held, state, &self.maps.blocks)
        {
            Some(self.block_drops(pos, state, Some(&held), true, None))
        } else {
            None
        };
        self.set_block(pos, self.legacy_block(self.fluid_of(state)));
        // `ShulkerBoxBlock.playerWillDestroy`: a filled box drops in creative as well.
        for s in creative_box.into_iter().flatten() {
            self.pop_resource(pos, s);
        }
        if let Some(drops) = drops {
            for s in drops {
                self.pop_resource(pos, s);
            }
            let name = self.maps.blocks.block_of(state).name.clone();
            self.ore_experience(pos, &name, &held);
        }
        let Some(i) = self.index(uuid) else { return true };
        // `ItemStack.mineBlock`: tools take damage outside creative.
        if self.players[i].game_mode != 1
            && self.maps.blocks.info(state).destroy_speed != 0.0
            && let Some(tool) = self.maps.mining.tool(&held)
        {
            let amount = tool.damage_per_block;
            self.damage_held(i, amount);
        }
        true
    }

    /// `ItemStack.hurtAndBreak` for the main hand (Unbreaking removes each point with
    /// probability level / (level + 1)).
    fn damage_held(&mut self, i: usize, amount: i32) {
        let sel = self.players[i].inventory.selected;
        self.damage_slot(i, sel, amount);
    }

    /// `ItemStack.hurtAndBreak` for any inventory slot.
    fn damage_slot(&mut self, i: usize, slot: usize, amount: i32) {
        let g = self.globals.clone();
        let roll = self.random_f32s(amount.max(0) as usize);
        let p = &mut self.players[i];
        let s = &mut p.inventory.items[slot];
        let max = s.max_damage(&g.items);
        if s.is_empty() || max <= 0 || s.get(crate::item::CompKind::Unbreakable).is_some() {
            return;
        }
        let unbreaking = crate::mining::enchantment_level(s, "minecraft:unbreaking");
        let chance = unbreaking as f32 / (unbreaking as f32 + 1.0);
        let taken = roll.iter().filter(|r| unbreaking == 0 || **r >= chance).count() as i32;
        if taken == 0 {
            return;
        }
        let dmg = match s.get(crate::item::CompKind::Damage) {
            Some(crate::item::Comp::Damage(d)) => *d,
            _ => 0,
        } + taken;
        if dmg >= max {
            s.shrink(1);
        } else {
            s.set(crate::item::Comp::Damage(dmg));
        }
    }

    fn random_f32s(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.rng.next_f32()).collect()
    }

    /// `ServerGamePacketListenerImpl.handleUseItemOn` + `BlockItem.place` (default state;
    /// per-block placement rules and block interactions arrive with P4).
    fn use_item_on(&mut self, i: usize, u: UseItemOn) {
        let p = &mut self.players[i];
        p.ack = p.ack.max(u.sequence);
        let pos = u.pos;
        if !self.within_reach(i, pos) {
            return;
        }
        let who = self.players[i].uuid();
        if !self.guard.block_action(who, pos) {
            self.send_block(i, pos);
            return;
        }
        // Written so that NaN fails too.
        if !u.cursor.iter().all(|c| (*c as f64 - 0.5).abs() < 1.000_000_1) {
            return;
        }
        let face = u.face.clamp(0, 5) as usize;
        const OFF: [[i32; 3]; 6] = [
            [0, -1, 0],
            [0, 1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [-1, 0, 0],
            [1, 0, 0],
        ];
        let rel = BlockPos::new(pos.x + OFF[face][0], pos.y + OFF[face][1], pos.z + OFF[face][2]);
        let max_y = self.world.dim.min_y() + self.world.dim.sections as i32 * 16 - 1;
        let uuid = self.players[i].uuid();
        let mut ev = hk::Interact {
            player: uuid,
            action: hk::InteractAction::RightClickBlock,
            pos: Some(pos),
            face: face as u8,
            hand: u.hand,
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(uuid) else { return };
        if ev.cancelled {
            self.send_block(i, pos);
            self.send_block(i, rel);
            return;
        }
        let hand = u.hand;
        let before = (self.block_at(pos), self.block_at(rel));
        let mut used = true;
        if !self.in_world_border(pos) {
            // `Level.mayInteract`: nothing outside the border reacts.
            used = false;
        } else if self.use_sign(i, u.hand, pos) {
            // A sign opened its text editor.
        } else if self.use_container(i, u.hand, pos) {
            // A container or crafting table opened its menu.
        } else if self.players[i].game_mode == 3 {
            // Spectators only open menus.
            used = false;
        } else if self.use_openable(i, u.hand, pos) {
            // A door, trapdoor or fence gate opened or closed.
        } else if self.use_explosive_block(i, u.hand, pos) {
            // The block used the click (TNT lit, anchor charged or exploded).
        } else if self.restricted(i) {
            // `ItemStack.useOn`: no item works on blocks without `mayBuild`.
            used = false;
        } else if self.use_fire_item(i, u.hand, pos, u.face) {
            // Flint and steel or a fire charge lit the face.
        } else if self.use_end_crystal(i, u.hand, pos) {
            // End crystals are items, not blocks.
        } else if self.use_cushion(i, u.hand, pos, u.face) {
            // So are cushions.
        } else if self.use_firework_on(i, &u) {
            // A rocket launches from the clicked face.
        } else if pos.y <= max_y && self.players[i].pending_teleport.is_none() {
            self.place_block(i, u, pos, rel, max_y);
            used = before != (self.block_at(pos), self.block_at(rel));
        } else {
            if pos.y > max_y {
                self.too_high(i, max_y);
            }
            used = false;
        }
        if used {
            self.swing_for_use(uuid, hand);
        }
        self.send_block(i, pos);
        self.send_block(i, rel);
    }

    /// Shows a player's arm swing to the players tracking them. `attack` = a punch, which a
    /// spear shows as a stab: up to 26.2 the viewer's client picks that from the item it
    /// sees, since 26.3 the packet says it.
    fn broadcast_swing(&self, i: usize, hand: i32, attack: bool) {
        let p = &self.players[i];
        let entity_id = p.carry.entity_id;
        let swing = Animate {
            entity_id,
            action: if hand == 1 { 3 } else { 0 },
        };
        let stab = (attack && hand != 1)
            .then(|| {
                self.globals
                    .uses
                    .stab_durations
                    .get(&p.inventory.selected_item().item)
            })
            .flatten()
            .map(|&duration| SwingAnimation {
                entity_id,
                hand: 0,
                kind: SwingAnimation::STAB,
                duration,
            });
        let mut cache = VersionBodies::default();
        for (vi, o) in self.players.iter().enumerate() {
            if !p.seen_slots.contains(vi) {
                continue;
            }
            let v = o.carry.version;
            let body = match stab {
                Some(stab) if v >= ProtocolVersion::V777 => cache.get_with(v, || stab),
                _ => cache.get_with(v, || swing),
            };
            if let Some(body) = body {
                o.carry.tx.send_body_shared(body);
            }
        }
    }

    /// The swing after a successful right click. Clients up to 26.2 report it themselves;
    /// since 26.3 only punches are reported and the server swings the arm for the others.
    pub(super) fn swing_for_use(&self, player: Uuid, hand: i32) {
        if let Some(i) = self.index(player)
            && self.players[i].carry.version >= ProtocolVersion::V777
        {
            self.broadcast_swing(i, hand, false);
        }
    }

    fn too_high(&self, i: usize, max_y: i32) {
        let p = &self.players[i];
        let content = mc_text::Component::translatable("build.tooHigh", vec![max_y.to_string().into()])
            .color(mc_text::Named::Red)
            .to_nbt(p.carry.version.number());
        p.send(&SystemChat {
            content,
            overlay: true,
        });
    }

    /// `BlockItem.place`: the placement context, the block's state for it, room for it,
    /// the hook, then the block (and its other half), the sound and the item.
    fn place_block(&mut self, i: usize, u: UseItemOn, clicked: BlockPos, _rel: BlockPos, max_y: i32) {
        use placement::{Dir, PlaceCx};
        let g = self.globals.clone();
        if self.restricted(i) {
            return;
        }
        let p = &self.players[i];
        let slot = if u.hand == 1 {
            OFFHAND
        } else {
            p.inventory.selected
        };
        let held = p.inventory.items[slot].clone();
        if held.is_empty() {
            return;
        }
        let Some(block) = g.items.info(held.item).block.clone() else {
            return;
        };
        let face = Dir::from_index(u.face.clamp(0, 5) as usize);
        let mut cx = PlaceCx {
            hit: clicked,
            face,
            click: [
                clicked.x as f64 + u.cursor[0] as f64,
                clicked.y as f64 + u.cursor[1] as f64,
                clicked.z as f64 + u.cursor[2] as f64,
            ],
            item: held,
            yaw: p.yaw,
            pitch: p.pitch,
            sneaking: p.sneaking,
            creative: p.game_mode == 1,
            replace_clicked: true,
        };
        cx.replace_clicked = self.can_be_replaced(self.block_at(clicked), &cx, true);
        let target = cx.pos();
        if !cx.replace_clicked && !self.can_be_replaced(self.block_at(target), &cx, false) {
            return;
        }
        if target.y > max_y {
            if u.face == 1 {
                self.too_high(i, max_y);
            }
            return;
        }
        if target.y < self.world.dim.min_y() {
            return;
        }
        let Some(st) = self.placement_state(&cx, &block) else {
            return;
        };
        let Some(state) = self.resolve(&st) else {
            return;
        };
        // `Level.isUnobstructed`: nothing that blocks building (living entities except
        // spectators, TNT, crystals) inside the new collision shape. Paper lets the placer
        // build through players hidden from them.
        let blocks = &self.maps.blocks;
        let shape = &blocks.shapes[blocks.info(state).collision as usize];
        let me = self.players[i].uuid();
        let bodies = self
            .players
            .iter()
            .filter(|o| o.game_mode != 3 && !o.hidden_from.contains(&me))
            .map(|o| physics::entity_box(o.pos, 0.6, o.height()))
            .chain(self.mobs.iter().filter(|m| !m.removed).map(|m| m.bounding_box()))
            .chain(
                self.explosives
                    .iter()
                    .filter(|e| !e.removed)
                    .map(|e| e.bounding_box()),
            );
        for pb in bodies {
            let hit = shape.iter().any(|b| {
                let bb = [
                    target.x as f64 + b[0],
                    target.y as f64 + b[1],
                    target.z as f64 + b[2],
                    target.x as f64 + b[3],
                    target.y as f64 + b[4],
                    target.z as f64 + b[5],
                ];
                (0..3).all(|k| bb[k] < pb[k + 3] - 1e-7 && bb[k + 3] > pb[k] + 1e-7)
            });
            if hit {
                return;
            }
        }
        let uuid = self.players[i].uuid();
        let mut ev = hk::BlockPlace {
            player: uuid,
            pos: target,
            state,
            against: clicked,
            hand: u.hand,
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(uuid) else { return };
        if ev.cancelled {
            return;
        }
        let state = ev.state;
        // `DoubleHighBlockItem`: clear the space above first (water stays water).
        let placed = self.st(state);
        let two_high = self.is_class(state, "DoorBlock") || self.is_class(state, "DoublePlantBlock");
        if two_high {
            let above = placement::off(target, Dir::Up);
            let keep = if self
                .fluid_of(self.block_at(above))
                .is_some_and(|f| !f.lava && f.source)
            {
                self.maps
                    .blocks
                    .state("minecraft:water", &[("level".into(), "0".into())])
            } else {
                Some(BlockState::AIR)
            };
            if let Some(k) = keep {
                self.set_block_quiet(above, k);
            }
        }
        self.set_block(target, state);
        self.refresh_connected_shape(target);
        let state = self.block_at(target);
        self.placed_sign(i, target, state);
        self.placed_container(target, &cx.item);
        // `setPlacedBy`: the other half.
        if two_high {
            let above = placement::off(target, Dir::Up);
            let water = self
                .fluid_of(self.block_at(above))
                .is_some_and(|f| !f.lava && f.source);
            let mut upper = placed.clone();
            upper.set("half", "upper").set("waterlogged", water);
            if let Some(s) = self.resolve(&upper) {
                self.set_block(above, s);
            }
        } else if self.is_class(state, "BedBlock")
            && let Some(f) = placed.get("facing").and_then(Dir::parse)
        {
            let mut head = placed.clone();
            head.set("part", "head");
            if let Some(s) = self.resolve(&head) {
                self.set_block(placement::off(target, f), s);
            }
        }
        let snd = &self.maps.blocks.sound_types[self.maps.blocks.info(state).sound as usize];
        let (name, vol, pitch) = (snd.place.clone(), (snd.volume + 1.0) / 2.0, snd.pitch * 0.8);
        let c = [
            target.x as f64 + 0.5,
            target.y as f64 + 0.5,
            target.z as f64 + 0.5,
        ];
        self.play_sound_except(uuid, c, &name, 4, vol, pitch);
        let p = &mut self.players[i];
        if p.game_mode != 1 {
            p.inventory.items[slot].shrink(1);
        }
        self.after_place(target);
    }

    /// ASP's `AbstractContainerMenu.forceHeldSlot` sends the entire active menu.
    fn force_held_slot(&mut self, i: usize) {
        let p = &mut self.players[i];
        let mut out = Vec::new();
        match &mut p.open_menu {
            Some(menu) => menu.full_state(&p.inventory, &mut out),
            None => p.inv_menu.full_state(&p.inventory, &mut out),
        }
        Self::send_syncs(&self.globals, p, out);
    }

    /// Sends menu synchronization in the player's protocol.
    fn send_syncs(g: &Globals, p: &Player, out: Vec<Sync>) {
        let v = p.carry.version;
        let ip = &g.ids[&v].items;
        for m in out {
            match m {
                Sync::Slot {
                    container,
                    state_id,
                    slot,
                    item,
                } => p.send(&ContainerSetSlot {
                    container_id: container,
                    state_id,
                    slot,
                    item: ip.encode(&item),
                }),
                Sync::Carried { state_id, item } => {
                    if v >= ProtocolVersion::V768 {
                        p.send(&SetCursorItem(ip.encode(&item)));
                    } else {
                        p.send(&ContainerSetSlot {
                            container_id: -1,
                            state_id,
                            slot: -1,
                            item: ip.encode(&item),
                        });
                    }
                }
                Sync::Content {
                    container,
                    state_id,
                    items,
                    carried,
                } => p.send(&ContainerSetContent {
                    container_id: container,
                    state_id,
                    items: items.iter().map(|s| ip.encode(s)).collect(),
                    carried: ip.encode(&carried),
                }),
                Sync::Data { container, id, value } => p.send(&ContainerSetData {
                    container_id: container,
                    id,
                    value,
                }),
            }
        }
    }

    fn container_click(&mut self, i: usize, c: &ContainerClick) {
        let uuid = self.players[i].uuid();
        let generation = self.players[i].menu_generation;
        if self.menu_id(uuid).unwrap_or(0) != c.container_id {
            return;
        }
        let mut ev = hk::InventoryClick {
            player: uuid,
            container: c.container_id,
            slot: c.slot,
            button: c.button,
            click: c.click,
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(uuid) else { return };
        if self.players[i].menu_generation != generation || self.menu_id(uuid).unwrap_or(0) != c.container_id
        {
            return;
        }
        // `stillValid`, checked again at the click: the block may have gone, been reset or
        // been left behind since the last tick.
        if !self.menu_still_valid(i) {
            self.players[i].send(&ContainerCloseOut(c.container_id));
            self.close_menu(i, c.container_id);
            return;
        }
        let deny = ev.cancelled;
        let g = self.globals.clone();
        let p = &mut self.players[i];
        if p.game_mode == 3
            && p.open_menu
                .as_ref()
                .is_none_or(|m| m.interactive && m.view.is_none())
        {
            return; // spectators cannot click (CraftBukkit cancels; broadcastChanges resyncs)
        }
        let ip = &g.ids[&p.carry.version].items;
        let mut drops = Vec::new();
        let mut out = Vec::new();
        let creative = p.game_mode == 1;
        let menu = match &mut p.open_menu {
            Some(m) if m.id == c.container_id => m,
            _ => &mut p.inv_menu,
        };
        let mut cx = ClickCx {
            inv: &mut p.inventory,
            items: &g.items,
            ip,
            creative,
            drops: &mut drops,
            out: &mut out,
        };
        // A cancelled click is not applied; the synchronization below corrects the client.
        let interactive = menu.interactive;
        menu.interactive = interactive && !deny;
        menu.handle_click(&mut cx, c);
        menu.interactive = interactive;
        Self::send_syncs(&g, p, out);
        // The container is written back and the workstation charged before the drop hooks
        // run: a hook that closes the menu would leave the taken items in the block too.
        if self.players[i]
            .open_menu
            .as_ref()
            .is_some_and(|m| m.id == c.container_id && m.interactive && !deny)
        {
            self.container_menu_changed(i);
            self.station_after_click(i);
        }
        if let Some(i) = self.index(uuid) {
            self.drop_items(i, drops);
        }
    }

    /// Closes the open container and empties the inventory menu's cursor and crafting grid.
    fn close_all_menus(&mut self, uuid: Uuid) {
        let open = self.menu_id(uuid);
        for id in open.into_iter().chain([0]) {
            if let Some(i) = self.index(uuid) {
                self.close_menu(i, id);
            }
        }
    }

    /// `handleContainerClose` / `doCloseContainer`.
    fn close_menu(&mut self, i: usize, id: i32) {
        let uuid = self.players[i].uuid();
        if self.menu_id(uuid).unwrap_or(0) != id {
            return;
        }
        self.fire(&mut hk::InventoryClose {
            player: uuid,
            container: id,
        });
        let Some(i) = self.index(uuid) else { return };
        let g = self.globals.clone();
        let p = &mut self.players[i];
        let mut source = None;
        let mut drops = match p.open_menu.take() {
            Some(mut m) if m.id == id => {
                source = Some(m.source.clone());
                p.inv_menu.transfer_state(&m);
                m.removed(&mut p.inventory, &g.items)
            }
            other => {
                p.open_menu = other;
                Vec::new()
            }
        };
        if id == 0 {
            drops.extend(p.inv_menu.removed(&mut p.inventory, &g.items));
        }
        self.drop_items(i, drops);
        if let Some(src) = source {
            self.container_closed(i, &src);
        }
    }

    /// `handleSetCreativeModeSlot` (stacks without data components; others resync).
    fn creative_slot(&mut self, i: usize, c: &SetCreativeModeSlot) {
        let g = self.globals.clone();
        if self.players[i].game_mode != 1 {
            return;
        }
        let v = self.players[i].carry.version;
        let ip = &g.ids[&v].items;
        let Decoded::Known(cs) = &c.item else {
            // Components are not taken from clients: show what the slot really holds.
            self.force_held_slot(i);
            return;
        };
        let Some(stack) = ip.decode_plain(cs) else {
            // `decode_plain` now rejects out-of-range counts as well, so the resync that used
            // to happen below has to move here. An unknown item id stays a no-op.
            if let ClientStack::Item {
                id,
                patch: ClientPatch::None,
                ..
            } = cs
                && ip.item_from(*id).is_some()
            {
                self.force_held_slot(i);
            }
            return;
        };
        if let ClientStack::Item { count, .. } = cs {
            let max = stack.max_stack_size(&g.items);
            if !(1..=max).contains(count) {
                self.force_held_slot(i);
                return;
            }
        }
        let p = &mut self.players[i];
        if (1..46).contains(&c.slot) {
            let mut inv = std::mem::take(&mut p.inventory);
            let menu = &mut p.inv_menu;
            menu.set_slot(&mut inv, c.slot as usize, stack);
            p.inventory = inv;
        } else if c.slot == -1 && !stack.is_empty() {
            self.drop_items(i, vec![stack]);
        }
    }

    /// `Player.drop(stack, false, true)`: the stack flies forward from the eyes.
    fn drop_items(&mut self, i: usize, drops: Vec<ItemStack>) {
        let uuid = self.players[i].uuid();
        for d in drops {
            if d.is_empty() {
                continue;
            }
            let mut ev = hk::ItemDrop {
                player: uuid,
                stack: d,
                cancelled: false,
            };
            self.fire(&mut ev);
            let Some(i) = self.index(uuid) else { return };
            let mut d = ev.stack;
            if ev.cancelled {
                // Paper puts a cancelled drop back into the inventory. Resync the active
                // menu so the client does not keep its predicted slot removal; a stack
                // that no longer fits is still dropped so items are never destroyed.
                let g = self.globals.clone();
                let (changed, left) = self.players[i].inventory.place_back(d, &g.items);
                if !changed.is_empty() {
                    self.force_held_slot(i);
                }
                match left {
                    None => continue,
                    Some(left) => d = left,
                }
            }
            let (pos, yaw, pitch, eye) = {
                let p = &self.players[i];
                (p.pos, p.yaw, p.pitch, p.eye_height())
            };
            let (sp, cp) = (pitch.to_radians().sin(), pitch.to_radians().cos());
            let (sy, cy) = (yaw.to_radians().sin(), yaw.to_radians().cos());
            let f5 = self.rng.next_f32() * std::f32::consts::TAU;
            let f6 = 0.02 * self.rng.next_f32();
            let r = self.rng.next_f32() - self.rng.next_f32();
            let vel = [
                (-sy * cp * 0.3) as f64 + (f5 as f64).cos() * f6 as f64,
                (-sp * 0.3 + 0.1 + r * 0.1) as f64,
                (cy * cp * 0.3) as f64 + (f5 as f64).sin() * f6 as f64,
            ];
            let at = [pos[0], pos[1] + eye - 0.3, pos[2]];
            let mut e = self.new_item(at, vel, d);
            e.pickup_delay = 40;
            self.items.push(e);
        }
    }

    /// A new item entity (not yet in the world).
    fn new_item(&mut self, pos: [f64; 3], vel: [f64; 3], stack: ItemStack) -> ItemEntity {
        let id = self.globals.allocate_entity_ids(1);
        let hi = ((self.rng.next_f32().to_bits() as u64) << 32) | self.rng.next_f32().to_bits() as u64;
        let lo = ((self.rng.next_f32().to_bits() as u64) << 32) | self.rng.next_f32().to_bits() as u64;
        let uuid =
            uuid::Builder::from_random_bytes(((hi as u128) << 64 | lo as u128).to_be_bytes()).into_uuid();
        ItemEntity::new(id, uuid, pos, vel, stack)
    }

    /// Spawns an item entity (game code: generators, block drops).
    pub fn spawn_item(&mut self, pos: [f64; 3], vel: [f64; 3], stack: ItemStack, pickup_delay: i32) {
        let mut e = self.new_item(pos, vel, stack);
        e.pickup_delay = pickup_delay;
        self.items.push(e);
    }

    /// Spawns a non-merging item entity (BedWars generator drops) and returns its entity id.
    pub fn spawn_non_merging_item(
        &mut self,
        pos: [f64; 3],
        vel: [f64; 3],
        stack: ItemStack,
        pickup_delay: i32,
    ) -> i32 {
        let mut e = self.new_item(pos, vel, stack);
        e.pickup_delay = pickup_delay;
        e.can_merge = false;
        let id = e.id;
        self.items.push(e);
        id
    }

    /// Counts items of `item_name` (by stack count) within `radius` blocks of `pos`.
    pub fn count_nearby_items(&self, pos: [f64; 3], radius: f64, item_name: &str) -> i32 {
        let Some(target_id) = self.globals.items.get(item_name) else {
            return 0;
        };
        let r2 = radius * radius;
        self.items
            .iter()
            .filter(|e| {
                !e.removed
                    && e.stack.item == target_id
                    && (0..3).map(|a| (e.pos[a] - pos[a]).powi(2)).sum::<f64>() <= r2
            })
            .map(|e| e.stack.count)
            .sum()
    }

    /// `ItemEntity.tick` for every item, then merging (`mergeWithNeighbours`).
    fn tick_items(&mut self) {
        let g = self.globals.clone();
        for e in &mut self.items {
            e.tick(&self.world, &self.maps.blocks);
        }
        // Spatial hash of mergeable items (2×2 block cells) so merge ticks stay local
        // instead of scanning every item pair when loot or explosions scatter many stacks.
        const CELL: f64 = 2.0;
        let boxes: Vec<[f64; 6]> = self.items.iter().map(ItemEntity::bounding_box).collect();
        let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for (k, e) in self.items.iter().enumerate() {
            if !e.mergeable(&g.items) {
                continue;
            }
            let b = boxes[k];
            let (x0, x1) = ((b[0] / CELL).floor() as i32, (b[3] / CELL).floor() as i32);
            let (z0, z1) = ((b[2] / CELL).floor() as i32, (b[5] / CELL).floor() as i32);
            for cx in x0..=x1 {
                for cz in z0..=z1 {
                    grid.entry((cx, cz)).or_default().push(k);
                }
            }
        }
        let mut candidates: Vec<usize> = Vec::new();
        for a in 0..self.items.len() {
            let interval = if self.items[a].moved_block { 2 } else { 40 };
            if self.items[a].tick_count % interval != 0 || !self.items[a].mergeable(&g.items) {
                continue;
            }
            let area = physics::inflate(boxes[a], 0.5, 0.0, 0.5);
            candidates.clear();
            let (x0, x1) = ((area[0] / CELL).floor() as i32, (area[3] / CELL).floor() as i32);
            let (z0, z1) = ((area[2] / CELL).floor() as i32, (area[5] / CELL).floor() as i32);
            for cx in x0..=x1 {
                for cz in z0..=z1 {
                    if let Some(list) = grid.get(&(cx, cz)) {
                        candidates.extend_from_slice(list);
                    }
                }
            }
            candidates.sort_unstable();
            candidates.dedup();
            for &b in &candidates {
                if a == b || !self.items[b].mergeable(&g.items) || !physics::intersects(&area, &boxes[b]) {
                    continue;
                }
                if self.items[a].target != self.items[b].target
                    || !stacks_mergeable(&self.items[a].stack, &self.items[b].stack, &g.items)
                {
                    continue;
                }
                // The smaller stack moves into the larger one.
                let (dest, origin) = if self.items[b].stack.count < self.items[a].stack.count {
                    (a, b)
                } else {
                    (b, a)
                };
                let (lo, hi) = if dest < origin {
                    (dest, origin)
                } else {
                    (origin, dest)
                };
                let (left, right) = self.items.split_at_mut(hi);
                let (d, o) = if dest == lo {
                    (&mut left[lo], &mut right[0])
                } else {
                    (&mut right[0], &mut left[lo])
                };
                merge_stacks(&mut d.stack, &mut o.stack, &g.items);
                d.pickup_delay = d.pickup_delay.max(o.pickup_delay);
                d.age = d.age.min(o.age);
                d.data_dirty = true;
                o.data_dirty = true;
                if o.stack.is_empty() {
                    o.removed = true;
                }
                if self.items[a].removed {
                    break;
                }
            }
        }
    }

    /// `Player.aiStep` touching items within the box inflated by (1, 0.5, 1).
    fn pickup_items(&mut self) {
        let g = self.globals.clone();
        for i in 0..self.players.len() {
            if self.players[i].game_mode == 3 || self.players[i].living.dead {
                continue;
            }
            let p = &self.players[i];
            let reach = physics::inflate(physics::entity_box(p.pos, 0.6, p.height()), 1.0, 0.5, 1.0);
            let me = p.uuid();
            let collector = p.carry.entity_id;
            for k in 0..self.items.len() {
                let e = &self.items[k];
                if e.removed || e.pickup_delay > 0 || !physics::intersects(&reach, &e.bounding_box()) {
                    continue;
                }
                if e.target.is_some_and(|t| t != me) {
                    continue;
                }
                if !self.registry.hooks.item_pickup.is_empty() {
                    let mut ev = hk::ItemPickup {
                        player: me,
                        item_entity: e.id,
                        stack: e.stack.clone(),
                        cancelled: false,
                    };
                    let reg = self.registry.clone();
                    hk::dispatch(&reg, self, &mut ev);
                    if ev.cancelled || self.index(me) != Some(i) || k >= self.items.len() {
                        continue;
                    }
                }
                let e = &self.items[k];
                let count = e.stack.count;
                let mut stack = e.stack.clone();
                if !self.players[i].inventory.add(&mut stack, &g.items) {
                    continue;
                }
                let take = TakeItemEntity {
                    item: e.id,
                    collector,
                    amount: count,
                };
                for o in &self.players {
                    if o.uuid() == me || e.seen_by.contains(&o.uuid()) {
                        o.send(&take);
                    }
                }
                let e = &mut self.items[k];
                e.pickup_delay = 0;
                if stack.is_empty() {
                    e.removed = true;
                } else {
                    e.stack = stack;
                    e.data_dirty = true;
                }
            }
        }
    }

    fn item_data(globals: &Globals, e: &ItemEntity, v: ProtocolVersion) -> SetEntityData {
        let mut raw = Vec::new();
        put_slot(&mut raw, globals.ids[&v].items.encode(&e.stack).as_ref(), v);
        SetEntityData {
            entity_id: e.id,
            entries: vec![DataEntry {
                index: 8,
                serializer: 7,
                value: DataValue::Raw(raw),
            }],
        }
    }

    /// Starts and stops tracking of items.
    fn pair_items(&mut self) {
        // Items lie together (generators, a dropped inventory): each viewer looks up a chunk
        // once. Every viewer gets its packets in item order.
        let mut chunks: Vec<ChunkPos> = Vec::new();
        let chunk_of: Vec<usize> = self
            .items
            .iter()
            .map(|e| {
                let c = ChunkPos::new((e.pos[0].floor() as i32) >> 4, (e.pos[2].floor() as i32) >> 4);
                chunks.iter().rposition(|x| *x == c).unwrap_or_else(|| {
                    chunks.push(c);
                    chunks.len() - 1
                })
            })
            .collect();
        let n = self.players.len();
        let mut sent: Vec<Option<bool>> = Vec::new();
        // Nearly every item is tracked by everyone or no one.
        let by_all: Vec<bool> = self.items.iter().map(|e| e.seen_by.len() == n).collect();
        for viewer in &self.players {
            sent.clear();
            sent.resize(chunks.len(), None);
            let vu = viewer.uuid();
            for (k, e) in self.items.iter_mut().enumerate() {
                let tracked = by_all[k] || e.seen_by.contains(&vu);
                let should = in_range(viewer.pos, e.pos, ITEM_TRACKING_RANGE, self.view_distance) && {
                    let c = chunk_of[k];
                    *sent[c].get_or_insert_with(|| viewer.view.sent.contains(&chunks[c]))
                };
                let v = viewer.carry.version;
                if should && !tracked {
                    viewer.send(&AddEntity {
                        id: e.id,
                        uuid: e.uuid,
                        entity_type: self.globals.ids[&v].item_entity,
                        pos: e.pos,
                        velocity: e.vel,
                        pitch: 0,
                        yaw: 0,
                        head_yaw: 0,
                        data: 0,
                    });
                    viewer.send(&Self::item_data(&self.globals, e, v));
                    e.seen_by.insert(vu);
                } else if !should && tracked {
                    viewer.send(&RemoveEntities(vec![e.id]));
                    e.seen_by.remove(&vu);
                }
            }
        }
    }

    /// Tracking of item entities: pairing by range and chunk, `sendChanges`, removal.
    fn track_items(&mut self) {
        // Removed items disappear for their viewers.
        let mut k = 0;
        while k < self.items.len() {
            if self.items[k].removed {
                let e = self.items.swap_remove(k);
                let gone = RemoveEntities(vec![e.id]);
                for o in &self.players {
                    if e.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        if self.items.is_empty() {
            return;
        }
        #[cfg(test)]
        if self.unbatched {
            self.pair_items_unbatched();
        }
        self.pair_items();
        for k in 0..self.items.len() {
            let e = &mut self.items[k];
            if e.seen_by.is_empty() {
                let (pos, vel) = (e.pos, e.vel);
                e.tracker.idle_moving(pos, 0.0, 0.0, 0.0, vel);
                e.data_dirty = false;
                continue;
            }
            let ch = e
                .tracker
                .send_changes_moving(e.pos, 0.0, 0.0, 0.0, e.on_ground, e.data_dirty, e.vel);
            if ch.send_data {
                e.data_dirty = false;
            }
            let e = &self.items[k];
            // Nothing to tell anyone this tick: skip the viewer walk.
            if ch.motion.is_none() && ch.movement == Movement::None && !ch.send_data && ch.head.is_none() {
                continue;
            }
            let id = e.id;
            let mut data_cache = VersionBodies::default();
            let mut motion_cache = VersionBodies::default();
            let mut move_cache = VersionBodies::default();
            let mut sync_cache = VersionBodies::default();
            for o in &self.players {
                if !e.seen_by.contains(&o.uuid()) {
                    continue;
                }
                let v = o.carry.version;
                if let Some(m) = ch.motion
                    && let Some(body) = motion_cache.get_with(v, || SetEntityMotion { id, velocity: m })
                {
                    o.carry.tx.send_body_shared(body);
                }
                match ch.movement {
                    Movement::None => {}
                    Movement::Pos(d) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityPos(MoveEntity {
                                id,
                                delta: Some(d),
                                rot: None,
                                on_ground: e.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::Rot(y, x) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityRot(MoveEntity {
                                id,
                                delta: None,
                                rot: Some((y, x)),
                                on_ground: e.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::PosRot(d, y, x) => {
                        if let Some(body) = move_cache.get_with(v, || {
                            MoveEntityPosRot(MoveEntity {
                                id,
                                delta: Some(d),
                                rot: Some((y, x)),
                                on_ground: e.on_ground,
                            })
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                    Movement::Sync => {
                        if v >= ProtocolVersion::V768 {
                            if let Some(body) = sync_cache.get_with(v, || EntityPositionSync {
                                id,
                                pos: e.pos,
                                delta: e.vel,
                                yaw: 0.0,
                                pitch: 0.0,
                                head_yaw: 0.0,
                                on_ground: e.on_ground,
                            }) {
                                o.carry.tx.send_body_shared(body);
                            }
                        } else if let Some(body) = sync_cache.get_with(v, || TeleportEntityLegacy {
                            id,
                            pos: e.pos,
                            yaw: 0,
                            pitch: 0,
                            on_ground: e.on_ground,
                        }) {
                            o.carry.tx.send_body_shared(body);
                        }
                    }
                }
                if ch.send_data
                    && let Some(body) = data_cache.get_with(v, || Self::item_data(&self.globals, e, v))
                {
                    o.carry.tx.send_body_shared(body);
                }
            }
        }
    }

    /// `ServerPlayer.tick`: `containerMenu.broadcastChanges()`.
    fn sync_menus(&mut self) {
        let g = self.globals.clone();
        for p in &mut self.players {
            let ip = &g.ids[&p.carry.version].items;
            let mut out = Vec::new();
            match &mut p.open_menu {
                Some(m) => m.broadcast_changes(&p.inventory, ip, &mut out),
                None => p.inv_menu.broadcast_changes(&p.inventory, ip, &mut out),
            }
            if !out.is_empty() {
                Self::send_syncs(&g, p, out);
            }
        }
    }

    /// Shared-flag and pose upkeep (vanilla `updatePlayerPose` runs in the player tick).
    fn update_poses(&mut self) {
        for p in &mut self.players {
            let mut flags = p.flags & !(0x01 | 0x02 | 0x08 | 0x20 | 0x40);
            if p.sneaking {
                flags |= 0x02;
            }
            if p.invisible {
                flags |= 0x20;
            }
            if p.living.fire_ticks > 0 {
                flags |= 0x01;
            }
            if p.glowing {
                flags |= 0x40;
            }
            if p.sprinting {
                flags |= 0x08;
            }
            // Pose ordinals: STANDING 0, CROUCHING 5.
            let pose = if p.gliding() {
                1
            } else if p.sneaking {
                5
            } else {
                0
            };
            if flags != p.flags || pose != p.pose {
                p.flags = flags;
                p.pose = pose;
                p.data_dirty = true;
            }
        }
    }

    /// Entity flags, use state and pose in each supported protocol.
    fn player_data(p: &Player, v: ProtocolVersion) -> Option<SetEntityData> {
        let mut living = 0u8;
        if let Some(u) = &p.using {
            living |= 0x01;
            if u.hand == 1 {
                living |= 0x02;
            }
        }
        if p.spin_ticks > 0 {
            living |= 0x04;
        }
        let mut entries = vec![
            DataEntry {
                index: 0,
                serializer: 0,
                value: DataValue::Byte(p.flags as i8),
            },
            DataEntry {
                index: 8,
                serializer: 0,
                value: DataValue::Byte(living as i8),
            },
        ];
        entries.push(DataEntry {
            index: 6,
            serializer: mc_proto::entity_data::pose(v),
            value: DataValue::Pose(p.pose),
        });
        if p.living.frozen_shown > 0 {
            entries.push(frost::frozen_entry(p.living.frozen_shown));
        }
        Some(SetEntityData {
            entity_id: p.carry.entity_id,
            entries,
        })
    }

    /// Vanilla `ChunkMap.tick` for players: update who tracks whom, then `sendChanges`.
    fn track(&mut self) {
        #[cfg(test)]
        if self.unbatched {
            self.pair_players_unbatched();
            return self.send_player_changes_unbatched();
        }
        self.pair_players();
        self.send_player_changes();
    }

    /// Hides `target` from `viewer` (per-pair visibility, Bukkit `hidePlayer` semantics:
    /// no entity, no tab entry, no interaction).
    pub fn set_visible(&mut self, viewer: Uuid, target: Uuid, visible: bool) {
        let Some(ti) = self.index(target) else { return };
        let changed = if visible {
            self.players[ti].hidden_from.remove(&viewer)
        } else {
            self.players[ti].hidden_from.insert(viewer)
        };
        if !changed {
            return;
        }
        let Some(vi) = self.index(viewer) else { return };
        let t = &self.players[ti];
        let v = &self.players[vi];
        if visible {
            use info_action::*;
            let actions = ADD_PLAYER
                | UPDATE_GAME_MODE
                | UPDATE_LISTED
                | UPDATE_LATENCY
                | UPDATE_LIST_ORDER
                | UPDATE_HAT;
            v.send(&PlayerInfoUpdate {
                actions,
                entries: vec![Self::info_entry_for(t, true, v.carry.version)],
            });
        } else {
            v.send(&PlayerInfoRemove(vec![target]));
        }
        // The tracker adds or removes the entity on the next tick.
    }

    /// Whether `viewer` may see (and interact with) `target`.
    pub fn can_see(&self, viewer: Uuid, target: Uuid) -> bool {
        self.index(target)
            .is_some_and(|ti| !self.players[ti].hidden_from.contains(&viewer))
    }

    /// Sends the next chunk batch to every player (vanilla `sendNextChunks`), and keeps
    /// the view centered on the player.
    fn send_chunks(&mut self) {
        let dim = self.world.dim;
        for p in &mut self.players {
            let here = ChunkPos::new((p.pos[0].floor() as i32) >> 4, (p.pos[2].floor() as i32) >> 4);
            if here != p.view.center {
                p.carry.tx.send(&SetChunkCacheCenter { x: here.x, z: here.z });
                for g in p.view.recenter(here) {
                    p.carry.tx.send(&ForgetLevelChunk { x: g.x, z: g.z });
                }
            }
            let view = &mut p.view;
            if view.unacked >= view.max_unacked {
                continue;
            }
            let max = view.desired_per_tick.max(1.0);
            view.quota = (view.quota + view.desired_per_tick).min(max);
            if view.quota < 1.0 || view.pending.is_empty() {
                continue;
            }
            let take = if view.pending.len() as f32 <= view.quota.floor() {
                view.pending.len()
            } else {
                view.quota.floor() as usize
            };
            let c = view.center;
            let key = move |q: &ChunkPos| {
                let (dx, dz) = ((q.x - c.x) as i64, (q.z - c.z) as i64);
                dx * dx + dz * dz
            };
            let mut list: Vec<ChunkPos> = view.pending.iter().copied().collect();
            if list.len() > take && take > 0 {
                // Only the `take` nearest chunks go out this tick: partition instead of sorting
                // the whole pending set, then order just the batch.
                list.select_nth_unstable_by_key(take - 1, key);
                list.truncate(take);
            }
            list.sort_unstable_by_key(key);
            if list.is_empty() {
                continue;
            }
            view.unacked += 1;
            let v = p.carry.version;
            p.carry.tx.send(&ChunkBatchStart);
            for q in &list {
                view.pending.remove(q);
                view.sent.insert(*q);
                let (body, cached) = match self.world.chunk(*q) {
                    Some(ch) => {
                        let shared = self.template.chunks.get(q).is_some_and(|t| Arc::ptr_eq(t, ch));
                        (self.maps.chunk_body(ch, dim, v, shared), shared)
                    }
                    None => (self.maps.void_body(*q, dim, v), true),
                };
                if cached {
                    p.carry.tx.send_cached(body);
                } else {
                    p.carry.tx.send_body_shared(body.body().clone());
                }
            }
            p.carry.tx.send(&ChunkBatchFinished {
                batch_size: list.len() as i32,
            });
            view.quota -= list.len() as f32;
        }
    }

    fn keepalive(&mut self) {
        let now = Instant::now();
        let mut timed_out = Vec::new();
        for p in &mut self.players {
            match p.keepalive {
                Some((_, sent)) if now - sent > KEEPALIVE_TIMEOUT => timed_out.push(p.uuid()),
                Some(_) => {}
                None if self.ticks.is_multiple_of(KEEPALIVE_INTERVAL_TICKS) => {
                    // `now.elapsed()` is always ~0 right after `Instant::now()`, so mix the
                    // tick and the connection's entity id for a distinct keep-alive id.
                    let id = (self.ticks as i64).wrapping_mul(0x9E37_79B9_7F4A_7C15u64 as i64)
                        ^ p.carry.entity_id as i64;
                    p.keepalive = Some((id, now));
                    p.send(&KeepAliveOut(id));
                }
                None => {}
            }
        }
        for u in timed_out {
            if let Some(p) = self.remove(u, LeaveReason::Disconnect) {
                p.carry.tx.close_with(&PlayDisconnect(text("Timed out")));
                let _ = self.hub.send(HubMsg::Disconnected {
                    player: u,
                    entity_id: p.carry.entity_id,
                });
            }
        }
    }
}

impl Runnable for Instance {
    fn drain(&mut self) {
        self.drain_for(Duration::MAX);
    }

    fn drain_for(&mut self, budget: Duration) -> bool {
        let start = Instant::now();
        // Everything this drain sends (a hit's knockback goes out right away) is one write per
        // touched player once the cork is released.
        let _cork = meteus_net::cork();
        while let Some(m) = self.queue.pop() {
            match m {
                InMsg::Attach(carry) => self.attach(carry),
                InMsg::Packet { player, body } => self.handle_packet(player, &body),
                InMsg::Detach { player, ticket } => {
                    if let Some(p) = self.remove(player, LeaveReason::Transfer) {
                        let _ = self.hub.send(HubMsg::Detached {
                            carry: p.carry,
                            ticket,
                        });
                    }
                }
                InMsg::Disconnected { player } => {
                    if let Some(p) = self.remove(player, LeaveReason::Disconnect) {
                        tracing::info!("{} left {}", p.carry.profile.name, self.name);
                    }
                }
                InMsg::Barrier(done) => drop(done),
            }
            if start.elapsed() >= budget {
                return !self.queue.is_empty();
            }
        }
        false
    }

    fn tick(&mut self) {
        let tick_start = Instant::now();
        // The whole tick is one write per player.
        let cork = meteus_net::cork();
        self.ticks += 1;
        if self.profile.day_cycle {
            self.day_time = self.day_time.saturating_add(1);
        }
        self.tick_weather();
        if self.ticks.is_multiple_of(20) {
            let time = self.time_packet();
            let mut bodies = VersionBodies::default();
            for player in &self.players {
                if let Some(body) = bodies.get_with(player.carry.version, || time) {
                    player.carry.tx.send_body_shared(body);
                }
            }
        }
        let tick = self.ticks;
        self.fire(&mut hk::Tick { tick });
        self.run_scheduled_ticks();
        self.run_random_ticks();
        self.tick_effects();
        self.tick_frost();
        self.tick_brittle_ice();
        self.tick_gliding();
        self.update_poses();
        self.tick_living();
        self.tick_using();
        self.tick_crossbows();
        self.refresh_effect_flags();
        self.tick_items();
        self.tick_projectiles();
        self.tick_fishing_bobbers();
        self.tick_explosives();
        self.tick_mobs();
        self.tick_dragons();
        self.tick_clouds();
        self.tick_cushions();
        self.tick_lightning();
        self.tick_furnaces();
        self.check_open_containers();
        self.check_sign_editors();
        let uuids: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
        for uuid in uuids {
            if let Some(i) = self.index(uuid) {
                let lava = self.fire_and_lava_contact(i);
                if let Some(i) = self.index(uuid) {
                    self.players[i].in_lava = lava;
                }
            }
        }
        self.tick_fire();
        self.tick_orbs();
        self.pickup_items();
        self.pickup_arrows();
        self.pickup_orbs();
        self.tick_digging();
        self.sync_menus();
        self.broadcast_blocks();
        self.send_acks();
        self.track();
        self.track_items();
        self.track_projectiles();
        self.track_fishing_bobbers();
        self.track_explosives();
        self.track_mobs();
        self.track_dragons();
        self.track_clouds();
        self.track_cushions();
        self.track_lightning();
        self.track_orbs();
        self.send_chunks();
        self.keepalive();
        self.send_transactions();
        self.log_guard_alerts();
        drop(cork);
        self.last_tick_ms = tick_start.elapsed().as_secs_f64() * 1000.0;
    }
}
