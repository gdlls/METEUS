//! Game hooks: events fired at the exact points where Paper fires its Bukkit events, with
//! priorities, cancellation and read-only monitors, plus the per-instance registry a game
//! fills in (`Setup::install`).
//!
//! Events carry ids, not references (`player: Uuid`, `pos: BlockPos`). A handler gets
//! `&mut Instance`, so it can read and change everything; game state lives in instance
//! resources (`Instance::resource_scope`), which keeps nested events safe.
//!
//! Paper locations (for porting plugin listeners):
//! | Event | Paper event | Fired |
//! |---|---|---|
//! | `PlayerJoin` | `PlayerJoinEvent` / world change | the player entered the instance |
//! | `PlayerLeave` | `PlayerQuitEvent` / world change | before the player is removed |
//! | `Chat` | `AsyncChatEvent` | chat message, before broadcasting |
//! | `CommandPreprocess` | `PlayerCommandPreprocessEvent` | before parsing a command |
//! | `Interact` | `PlayerInteractEvent` | left/right click on a block or the air |
//! | `BlockDamage` | `BlockDamageEvent` | digging starts (survival) |
//! | `BlockBreak` | `BlockBreakEvent` | `ServerPlayerGameMode.destroyBlock` |
//! | `BlockPlace` | `BlockPlaceEvent` | after `BlockItem.place` decided the state, before setting it |
//! | `BucketUse` | `PlayerBucketEmptyEvent` / `PlayerBucketFillEvent` | before the fluid changes |
//! | `ItemConsume` | `PlayerItemConsumeEvent` | eating/drinking finished, before the effects |
//! | `SignChange` | `SignChangeEvent` | a player submits four edited sign lines |
//! | `ItemDrop` | `PlayerDropItemEvent` | Q / clicking outside / overflow |
//! | `ItemPickup` | `EntityPickupItemEvent` | an item touches a player |
//! | `InventoryClick` | `InventoryClickEvent` | before `doClick` |
//! | `InventoryClose` | `InventoryCloseEvent` | a menu closes |
//! | `PlayerMove` | `PlayerMoveEvent` | position/rotation from the client (cancel = back) |
//! | `Sneak` | `PlayerToggleSneakEvent` | sneaking starts/stops |
//! | `ToggleGlide` | `EntityToggleGlideEvent` | starting or stopping fall flying |
//! | `ElytraBoost` | `PlayerElytraBoostEvent` | rocket attachment, before spawn and consumption |
//! | `EntityDamage` | `EntityDamageEvent` | after the modifiers are computed, before health changes |
//! | `PlayerDeath` | `PlayerDeathEvent` | health reached 0 |
//! | `PlayerRespawn` | `PlayerRespawnEvent` | the client asked to respawn |
//! | `PlayerAttack` | `PrePlayerAttackEntityEvent` | before `Player.attack` |
//! | `CrossbowLoad` | `EntityLoadCrossbowEvent` | before loading and consuming ammunition |
//! | `ShootBow` | `EntityShootBowEvent` | after shot velocity, before spawning and weapon damage |
//! | `PlayerLaunchProjectile` | `PlayerLaunchProjectileEvent` | thrown item or block-used rocket, before spawning and consumption |
//! | `ProjectileLaunch` | `ProjectileLaunchEvent` | adding a projectile, after item/weapon events and before tracking |
//! | `ExplosionPrime` | `ExplosionPrimeEvent` | TNT fuse ran out, a fireball hit, a crystal was hit |
//! | `Explode` | `EntityExplodeEvent` / `BlockExplodeEvent` | after entities were hurt, before blocks break |
//! | `FireworkExplode` | `FireworkExplodeEvent` | before particles, radial damage and removal |
//! | `Tick` | (scheduler task) | once per instance tick, after players' packets |

use crate::commands::{CommandTree, NodeId, Parsed};
use crate::instance::Instance;
use crate::item::ItemStack;
use mc_data::blocks::BlockState;
use mc_proto::packets::inventory::ClickType;
use mc_types::BlockPos;
use std::collections::HashMap;
use uuid::Uuid;

/// Handler order (Bukkit `EventPriority`); `Monitor` runs last and must not change the event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Lowest,
    Low,
    Normal,
    High,
    Highest,
    Monitor,
}

pub type Hook<E> = fn(&mut Instance, &mut E);

#[derive(Clone)]
struct Entry<E> {
    priority: Priority,
    ignore_cancelled: bool,
    f: Hook<E>,
}

/// Handlers of one event type, kept sorted by priority (stable for equal priorities).
pub struct HookList<E> {
    entries: Vec<Entry<E>>,
}

impl<E> Default for HookList<E> {
    fn default() -> Self {
        Self { entries: Vec::new() }
    }
}

impl<E> HookList<E> {
    /// Adds a handler. `ignore_cancelled` skips it for events already cancelled.
    pub fn add(&mut self, priority: Priority, ignore_cancelled: bool, f: Hook<E>) {
        let at = self.entries.partition_point(|e| e.priority <= priority);
        self.entries.insert(
            at,
            Entry {
                priority,
                ignore_cancelled,
                f,
            },
        );
    }

    pub fn on(&mut self, f: Hook<E>) {
        self.add(Priority::Normal, false, f);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// An event type: where its handlers live and whether it is cancelled.
pub trait Event: Sized {
    fn list(h: &Hooks) -> &HookList<Self>;
    fn cancelled(&self) -> bool {
        false
    }
}

macro_rules! events {
    ($($field:ident: $ty:ident $(cancel $c:ident)?;)*) => {
        /// Every event's handlers.
        #[derive(Default)]
        pub struct Hooks {
            $(pub $field: HookList<$ty>,)*
        }
        $(impl Event for $ty {
            fn list(h: &Hooks) -> &HookList<Self> {
                &h.$field
            }
            $(fn cancelled(&self) -> bool {
                self.$c
            })?
        })*
    };
}

#[derive(Clone, Debug)]
pub struct PlayerJoin {
    pub player: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveReason {
    Disconnect,
    Transfer,
}

#[derive(Clone, Debug)]
pub struct PlayerLeave {
    pub player: Uuid,
    pub reason: LeaveReason,
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub player: Uuid,
    pub message: String,
    /// What everyone sees; `None` = the default `<name> message`.
    pub rendered: Option<mc_text::Component>,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct CommandPreprocess {
    pub player: Uuid,
    /// Without the leading `/`.
    pub line: String,
    pub cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractAction {
    LeftClickBlock,
    RightClickBlock,
    LeftClickAir,
    RightClickAir,
}

#[derive(Clone, Debug)]
pub struct Interact {
    pub player: Uuid,
    pub action: InteractAction,
    pub pos: Option<BlockPos>,
    pub face: u8,
    /// 0 main hand, 1 off hand.
    pub hand: i32,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct BlockDamage {
    pub player: Uuid,
    pub pos: BlockPos,
    pub state: BlockState,
    pub insta_break: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct BlockBreak {
    pub player: Uuid,
    pub pos: BlockPos,
    pub state: BlockState,
    pub drop_items: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct BlockPlace {
    pub player: Uuid,
    pub pos: BlockPos,
    pub state: BlockState,
    pub against: BlockPos,
    pub hand: i32,
    pub cancelled: bool,
}

/// `PlayerBucketEmptyEvent` (`fill == false`) and `PlayerBucketFillEvent` (`fill == true`).
#[derive(Clone, Debug)]
pub struct BucketUse {
    pub player: Uuid,
    /// The block that will hold the fluid, or the source picked up.
    pub pos: BlockPos,
    pub fill: bool,
    pub lava: bool,
    pub hand: i32,
    /// Emptying leaves the empty bucket in the hand (vanilla); games may take it instead.
    pub keep_bucket: bool,
    pub cancelled: bool,
}

/// `PlayerItemConsumeEvent`: eating or drinking finished. Cancelling skips the effects, the
/// consumption and the remainder, so a game can apply its own.
#[derive(Clone, Debug)]
pub struct ItemConsume {
    pub player: Uuid,
    pub item: ItemStack,
    pub hand: i32,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct SignChange {
    pub player: Uuid,
    pub pos: BlockPos,
    pub front: bool,
    pub lines: [String; 4],
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ItemDrop {
    pub player: Uuid,
    pub stack: ItemStack,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ItemPickup {
    pub player: Uuid,
    pub item_entity: i32,
    pub stack: ItemStack,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct InventoryClick {
    pub player: Uuid,
    pub container: i32,
    pub slot: i16,
    pub button: i8,
    pub click: ClickType,
    pub cancelled: bool,
}

/// Unmodified text from a read-only input. The owning game validates length and alphabet.
#[derive(Clone, Debug)]
pub struct AnvilRename {
    pub player: Uuid,
    pub container: i32,
    pub name: String,
}

/// A client-initiated close, before the ordinary close hook. Replacing a view never fires it.
#[derive(Clone, Debug)]
pub struct ClientMenuClose {
    pub player: Uuid,
    pub container: i32,
}

#[derive(Clone, Debug)]
pub struct InventoryClose {
    pub player: Uuid,
    pub container: i32,
}

#[derive(Clone, Debug)]
pub struct PlayerMove {
    pub player: Uuid,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct Sneak {
    pub player: Uuid,
    pub sneaking: bool,
    pub cancelled: bool,
}

/// `EntityDamageEvent` / `EntityDamageByEntityEvent` for a player victim.
#[derive(Clone, Debug)]
pub struct EntityDamage {
    pub victim: Uuid,
    pub attacker: Option<Uuid>,
    /// Damage type id, e.g. `minecraft:player_attack`, `minecraft:fall`.
    pub damage_type: String,
    /// Base damage; changing it recomputes armor, protection and absorption.
    pub damage: f32,
    /// What the victim would lose (read-only).
    pub final_damage: f32,
    pub cancelled: bool,
}

/// `PlayerDeathEvent`.
#[derive(Clone, Debug)]
pub struct PlayerDeath {
    pub player: Uuid,
    pub killer: Option<Uuid>,
    pub message: Option<mc_text::Component>,
    pub drops: Vec<ItemStack>,
    pub keep_inventory: bool,
    /// Experience dropped as orbs (`min(level * 7, 100)`; 0 with keep-inventory).
    pub dropped_exp: i32,
    /// Cancelled deaths leave the player alive at 1 health.
    pub cancelled: bool,
}

/// `PlayerRespawnEvent`: where the player comes back.
#[derive(Clone, Debug)]
pub struct PlayerRespawn {
    pub player: Uuid,
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}

/// `EntityResurrectEvent`. `hand` is 0 for main hand, 1 for offhand, or `None` when no
/// death-protection item was found (the Paper event starts cancelled in that case).
#[derive(Clone, Debug)]
pub struct PlayerResurrect {
    pub player: Uuid,
    pub hand: Option<i32>,
    pub cancelled: bool,
}

/// `PrePlayerAttackEntityEvent`: a player tries to hit another player.
#[derive(Clone, Debug)]
pub struct PlayerAttack {
    pub attacker: Uuid,
    pub victim: Uuid,
    pub cancelled: bool,
}

/// `EntityAttemptSmashAttackEvent`: Paper event when attacking with a Mace.
/// `result`: `None` = default (`can_smash`), `Some(true)` = allow, `Some(false)` = deny.
#[derive(Clone, Debug)]
pub struct AttemptSmashAttack {
    pub attacker: Uuid,
    pub victim: Uuid,
    pub weapon: ItemStack,
    pub can_smash: bool,
    pub result: Option<bool>,
}

/// `EntityLoadCrossbowEvent`. Weapon and hand are snapshots; consume_item and cancelled
/// control loading. A free load stores intangible ammunition and has no loading-end sound.
#[derive(Clone, Debug)]
pub struct CrossbowLoad {
    pub player: Uuid,
    pub hand: i32,
    pub weapon: ItemStack,
    pub consume_item: bool,
    pub cancelled: bool,
}

/// `EntityShootBowEvent` for bows/crossbows. Inventory ammunition has already been drawn.
/// Cancelling stops the rest of the volley, removes this projectile and skips durability.
#[derive(Clone, Debug)]
pub struct ShootBow {
    pub player: Uuid,
    pub projectile: i32,
    pub hand: i32,
    pub weapon: ItemStack,
    pub ammunition: ItemStack,
    pub force: f32,
    pub velocity: [f64; 3],
    pub cancelled: bool,
}

/// Paper's item launch event. Item, player, hand and projectile are snapshots;
/// velocity, consumption and cancellation control the launch.
#[derive(Clone, Debug)]
pub struct PlayerLaunchProjectile {
    pub player: Uuid,
    pub projectile: i32,
    pub hand: i32,
    pub item: ItemStack,
    pub velocity: [f64; 3],
    pub consume: bool,
    pub cancelled: bool,
}

/// `CraftEventFactory.doEntityAddEventCalling`. Id, owner and type are snapshots.
/// Cancellation removes the pending entity before any client sees it.
#[derive(Clone, Debug)]
pub struct ProjectileLaunch {
    pub projectile: i32,
    pub owner: Option<Uuid>,
    pub entity_type: &'static str,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ToggleGlide {
    pub player: Uuid,
    pub gliding: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ToggleFlight {
    pub player: Uuid,
    pub flying: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct ElytraBoost {
    pub player: Uuid,
    pub projectile: i32,
    pub hand: i32,
    pub item: ItemStack,
    pub consume: bool,
    pub cancelled: bool,
}

/// `PlayerRiptideEvent`: the trident is retained, but its durability is already spent.
#[derive(Clone, Debug)]
pub struct Riptide {
    pub player: Uuid,
    pub item: ItemStack,
    pub velocity: [f64; 3],
    pub cancelled: bool,
}

/// `EntityAttemptSpinAttackEvent`: a Riptide user touches a living target.
#[derive(Clone, Debug)]
pub struct SpinAttack {
    pub attacker: Uuid,
    pub victim: Uuid,
    pub cancelled: bool,
}

/// What set off an explosion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplosionCause {
    Tnt,
    Fireball,
    WindCharge,
    Crystal,
    /// A mob explosion, including normal and charged creepers.
    Mob,
    /// A block, e.g. a respawn anchor used outside the nether.
    Block,
    /// `Instance::explode` from game code.
    Custom,
}

/// `ExplosionPrimeEvent`: an entity is about to explode; radius and fire can change.
#[derive(Clone, Debug)]
pub struct ExplosionPrime {
    pub entity: i32,
    pub cause: ExplosionCause,
    pub radius: f32,
    pub fire: bool,
    pub cancelled: bool,
}

/// `EntityExplodeEvent` / `BlockExplodeEvent`: the blocks an explosion will break (non-air,
/// shuffled). Removing positions protects them; cancelling keeps every block and sends no
/// explosion packet (Paper).
#[derive(Clone, Debug)]
pub struct Explode {
    /// Source entity id (`None` for blocks).
    pub entity: Option<i32>,
    pub cause: ExplosionCause,
    /// The player behind it (TNT igniter, fireball shooter, crystal breaker).
    pub owner: Option<Uuid>,
    pub center: [f64; 3],
    pub radius: f32,
    pub blocks: Vec<BlockPos>,
    /// Drop chance of the broken blocks (1/radius with drop decay).
    pub yield_: f32,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct Tick {
    pub tick: u64,
}

/// Cancelling leaves the rocket alive, matching Paper's hit/lifetime checks.
#[derive(Clone, Debug)]
pub struct FireworkExplode {
    pub entity: i32,
    pub owner: Option<Uuid>,
    pub pos: [f64; 3],
    pub cancelled: bool,
}

/// Non-player entity attempts to destroy a block (e.g., Sudden Death EnderDragon).
#[derive(Clone, Debug)]
pub struct EntityBreakBlock {
    pub entity: i32,
    pub pos: BlockPos,
    pub cancelled: bool,
}

/// Left-click (`attack = true`) or right-click (`attack = false`) interaction with any entity id,
/// including virtual/lobby NPCs and leaderboard interaction hitboxes.
#[derive(Clone, Debug)]
pub struct EntityInteract {
    pub player: Uuid,
    pub entity_id: i32,
    /// `true` for left-click (`InteractAction::Attack`), `false` for right-click (`Interact`/`InteractAt`).
    pub attack: bool,
    pub hand: i32,
    pub cancelled: bool,
}

/// A player lays a cushion on a block (cushions are entities, `BlockPlace` does not cover
/// them). `pos` is the block space it fills.
#[derive(Clone, Debug)]
pub struct CushionPlace {
    pub player: Uuid,
    pub pos: BlockPos,
    pub cancelled: bool,
}

events! {
    join: PlayerJoin;
    leave: PlayerLeave;
    chat: Chat cancel cancelled;
    command: CommandPreprocess cancel cancelled;
    interact: Interact cancel cancelled;
    block_damage: BlockDamage cancel cancelled;
    block_break: BlockBreak cancel cancelled;
    block_place: BlockPlace cancel cancelled;
    bucket_use: BucketUse cancel cancelled;
    item_consume: ItemConsume cancel cancelled;
    sign_change: SignChange cancel cancelled;
    item_drop: ItemDrop cancel cancelled;
    item_pickup: ItemPickup cancel cancelled;
    inventory_click: InventoryClick cancel cancelled;
    anvil_rename: AnvilRename;
    client_menu_close: ClientMenuClose;
    inventory_close: InventoryClose;
    player_move: PlayerMove cancel cancelled;
    sneak: Sneak cancel cancelled;
    toggle_flight: ToggleFlight cancel cancelled;
    toggle_glide: ToggleGlide cancel cancelled;
    elytra_boost: ElytraBoost cancel cancelled;
    riptide: Riptide cancel cancelled;
    spin_attack: SpinAttack cancel cancelled;
    damage: EntityDamage cancel cancelled;
    death: PlayerDeath cancel cancelled;
    resurrect: PlayerResurrect cancel cancelled;
    respawn: PlayerRespawn;
    attack: PlayerAttack cancel cancelled;
    attempt_smash: AttemptSmashAttack;
    crossbow_load: CrossbowLoad cancel cancelled;
    shoot_bow: ShootBow cancel cancelled;
    player_launch_projectile: PlayerLaunchProjectile cancel cancelled;
    projectile_launch: ProjectileLaunch cancel cancelled;
    explosion_prime: ExplosionPrime cancel cancelled;
    explode: Explode cancel cancelled;
    firework_explode: FireworkExplode cancel cancelled;
    entity_break_block: EntityBreakBlock cancel cancelled;
    entity_interact: EntityInteract cancel cancelled;
    cushion_place: CushionPlace cancel cancelled;
    tick: Tick;
}

/// A command handler: (instance, sender, parsed arguments).
#[derive(Clone, Copy)]
pub struct CommandFn(pub fn(&mut Instance, Uuid, &Parsed<CommandFn>));

impl std::fmt::Debug for CommandFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommandFn")
    }
}

/// Server-side completions for an `ask_server` argument: (instance, player, text of the
/// argument up to the cursor) -> (offset into that text, candidates).
pub type SuggestFn = fn(&Instance, Uuid, &str) -> (usize, Vec<String>);

/// A live player in a game-defined match. Instances without a resolver use vanilla targeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatScope {
    pub session: u64,
    pub round: u32,
    pub team: u8,
}

impl CombatScope {
    pub fn same_round(self, other: Self) -> bool {
        self.session == other.session && self.round == other.round
    }
}

/// Per-player rules, set when applying a kit. Absent rules preserve the instance defaults.
#[derive(Clone, Copy, Debug)]
pub struct CombatRules {
    pub preserve_attack_charge: bool,
    pub shield_stun: bool,
    pub hunger_locked: bool,
    pub natural_regen: bool,
    pub fast_experience: bool,
    /// Knockback-only modes still use normal hit immunity.
    pub knockback_only: bool,
    pub combo: bool,
}

/// What a game installs into an instance.
#[derive(Default)]
pub struct Registry {
    pub hooks: Hooks,
    /// None in arenas that have no simultaneous matches.
    pub combat_scope: Option<fn(&Instance, Uuid) -> Option<CombatScope>>,
    pub commands: CommandTree<CommandFn>,
    pub suggest: HashMap<NodeId, SuggestFn>,
}

/// Runs the handlers of `E` in priority order.
pub(crate) fn dispatch<E: Event>(reg: &Registry, inst: &mut Instance, ev: &mut E) {
    for e in &E::list(&reg.hooks).entries {
        if e.ignore_cancelled && ev.cancelled() {
            continue;
        }
        (e.f)(inst, ev);
    }
}

/// How an instance is set up: its simulation profile, what the game installs (hooks,
/// commands) and its initial state (resources).
#[derive(Clone)]
pub struct Setup {
    pub profile: crate::profile::SimProfile,
    pub install: fn(&mut Registry),
    pub init: fn(&mut Instance),
    /// The anticheat for this instance.
    pub guard: fn() -> Box<dyn crate::guard::Guard>,
}

impl std::fmt::Debug for Setup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Setup")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

impl Setup {
    /// The development lobbies (P1-P3 scaffolding).
    pub fn dev() -> Self {
        Self {
            // Normal difficulty: explosion damage is unscaled in tests.
            profile: crate::profile::SimProfile {
                difficulty: 2,
                // Fluids flow and fire burns in the development lobbies (tests).
                scheduled_ticks: true,
                block_entity_ticks: true,
                ..crate::profile::SimProfile::lobby()
            },
            install: crate::dev::install,
            init: |_| {},
            guard: || Box::new(crate::guard::NoGuard),
        }
    }

    /// The two development lobby shards; the first one is where players join.
    pub fn dev_instances() -> Vec<(String, Setup)> {
        vec![("lobby-1".into(), Self::dev()), ("lobby-2".into(), Self::dev())]
    }
}
