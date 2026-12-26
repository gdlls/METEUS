//! Instance runtime for METEUS (layer L4).
//!
//! * An [`instance::Instance`] is one world plus its game logic, run single-threaded by the
//!   `meteus-runtime` scheduler (no locks inside).
//! * The [`hub`] is one actor thread that owns global player state: where every player is
//!   (`Attached` / `Moving`), and it moves players between instances.
//! * A player's network session is owned outside instances. A forwarder task pushes the
//!   player's packets into the inbox of the instance the player is attached to ([`Route`]);
//!   while the player moves, packets wait in the route and are delivered on arrival.
//! * Moving between instances uses the vanilla respawn flow (no reconfiguration).

pub mod commands;
pub mod consume;
pub mod daylight;
pub mod dev;
pub mod display;
pub mod effects;
pub mod enchanting;
pub mod entity;
pub mod globals;
pub mod guard;
pub mod hooks;
pub mod hub;
pub mod instance;
pub mod item;
pub mod living;
pub mod maps;
pub mod menu;
pub mod mining;
pub mod physics;
pub mod profile;
pub mod recipes;
pub mod tracker;

use crossbeam_queue::SegQueue;
use globals::Globals;
use mc_proto::ProtocolVersion;
use mc_proto::packets::login::GameProfile;
use meteus_net::{ClientInformation, Session, SessionTx};
use meteus_runtime::{InstanceHandle, Scheduler};
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

/// Everything about a player that moves with them between instances.
pub struct PlayerCarry {
    pub profile: GameProfile,
    pub version: ProtocolVersion,
    pub client_info: ClientInformation,
    pub tx: SessionTx,
    pub entity_id: i32,
    /// False until the first instance sent the `login` packet.
    pub joined: bool,
    /// Alternates the dimension key on every respawn so the client builds a fresh world.
    pub world_generation: u32,
    /// Permission bits (see [`perms`]).
    pub perms: u64,
    /// HUD state the client holds (cleared when leaving an instance).
    pub mirror: display::ClientMirror,
    /// Ender chest contents (27 slots), with the player in every instance.
    pub ender: Vec<item::ItemStack>,
    pub xp: Experience,
    /// Client brand reported via `minecraft:brand`, if known.
    pub brand: Option<String>,
}

/// A player's experience (`experienceLevel`, `experienceProgress`, `totalExperience`) and
/// enchanting table seed.
#[derive(Clone, Debug, Default)]
pub struct Experience {
    pub level: i32,
    pub progress: f32,
    pub total: i32,
    /// `enchantmentSeed`.
    pub seed: i32,
    /// Tick of the last level-up sound.
    pub last_level_up: u64,
}

/// Permission bits. Ranks fill these in P5.
pub mod perms {
    /// Development commands (`/give`, `/devcrash`): never granted in online mode.
    pub const DEV: u64 = 1 << 63;
    /// Shows the network owner's commands; their handlers check the rank themselves.
    pub const OWNER: u64 = 1 << 62;
    /// Admins' commands (`/gamemode`).
    pub const ADMIN: u64 = 1 << 61;
    /// Moderators' commands (`/server`, `/ban`).
    pub const STAFF: u64 = 1 << 60;
    /// What everyone gets in offline mode, which is for development only.
    pub const OFFLINE: u64 = DEV | ADMIN | STAFF;
}

/// What the hub keeps of every player so it can rebuild them after their instance crashed
/// or hung (the instance owned the `PlayerCarry`).
#[derive(Clone)]
pub struct CarryCore {
    pub profile: GameProfile,
    pub version: ProtocolVersion,
    pub client_info: ClientInformation,
    pub tx: SessionTx,
    pub entity_id: i32,
    pub perms: u64,
}

impl PlayerCarry {
    pub fn core(&self) -> CarryCore {
        CarryCore {
            profile: self.profile.clone(),
            version: self.version,
            client_info: self.client_info.clone(),
            tx: self.tx.clone(),
            entity_id: self.entity_id,
            perms: self.perms,
        }
    }

    /// A player that has just been through the configuration phase (expects `login`).
    pub fn fresh(core: &CarryCore) -> PlayerCarry {
        PlayerCarry {
            profile: core.profile.clone(),
            version: core.version,
            client_info: core.client_info.clone(),
            tx: core.tx.clone(),
            entity_id: core.entity_id,
            joined: false,
            world_generation: 0,
            perms: core.perms,
            mirror: display::ClientMirror::default(),
            ender: vec![item::ItemStack::EMPTY; 27],
            xp: Experience {
                seed: rand_seed(),
                ..Experience::default()
            },
            brand: None,
        }
    }
}

/// A fresh enchanting seed (`random.nextInt()`).
fn rand_seed() -> i32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0),
    );
    h.finish() as i32
}

/// Shared handles every instance needs.
#[derive(Clone)]
pub struct SimContext {
    pub sched: meteus_runtime::Scheduler,
    pub globals: Arc<Globals>,
    pub maps: Arc<maps::MapStore>,
    pub hub: crossbeam_channel::Sender<hub::HubMsg>,
}

/// Requests from the hub to a player's connection task.
pub enum Control {
    /// Run the configuration phase again with this (renewed) sender.
    Reconfigure(SessionTx),
}

/// Messages into an instance.
pub enum InMsg {
    Packet {
        player: Uuid,
        body: Vec<u8>,
    },
    Attach(Box<PlayerCarry>),
    Detach {
        player: Uuid,
        ticket: u64,
    },
    Disconnected {
        player: Uuid,
    },
    /// Dropped once everything queued before it has been handled.
    Barrier(tokio::sync::mpsc::UnboundedSender<SessionTx>),
}

/// An instance's inbox plus its scheduler handle (to wake it).
#[derive(Clone)]
pub struct Inbox {
    pub queue: Arc<SegQueue<InMsg>>,
    pub handle: InstanceHandle,
}

impl Inbox {
    pub fn send(&self, m: InMsg) {
        self.queue.push(m);
        self.handle.notify();
    }
}

/// Where a player's packets go.
#[derive(Default)]
pub struct Route {
    state: Mutex<RouteState>,
}

#[derive(Default)]
struct RouteState {
    target: Option<Inbox>,
    /// Packets received while the player is between instances.
    pending: Vec<Vec<u8>>,
}

impl Route {
    fn deliver(&self, player: Uuid, body: Vec<u8>) {
        let mut s = self.state.lock();
        match &s.target {
            Some(inbox) => inbox.send(InMsg::Packet { player, body }),
            None => {
                // Bounded: a client that floods while moving is dropped by the cap below.
                if s.pending.len() < 4096 {
                    s.pending.push(body);
                }
            }
        }
    }

    /// Points the route at `inbox` and flushes buffered packets into it.
    pub(crate) fn attach(&self, player: Uuid, inbox: Inbox) {
        let mut s = self.state.lock();
        for body in s.pending.drain(..) {
            inbox.queue.push(InMsg::Packet { player, body });
        }
        inbox.handle.notify();
        s.target = Some(inbox);
    }

    pub(crate) fn detach(&self) {
        self.state.lock().target = None;
    }
}

/// Main lobby map and spawn from `content/lobby/lobby.json`.
fn lobby_spawn(content_dir: &Path) -> (String, [f64; 3], f32) {
    let text = std::fs::read_to_string(content_dir.join("lobby/lobby.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let s = &v["spawn"];
    let f = |k: &str, d: f64| s[k].as_f64().unwrap_or(d);
    (
        v["world"].as_str().unwrap_or("lobby2").to_owned(),
        [f("x", 0.5), f("y", 64.0), f("z", 0.5)],
        f("yaw", 0.0) as f32,
    )
}

/// Server-local services supplied by the composition root. Instances running in different
/// servers (including parallel embedded tests) never share these handles.
#[derive(Default)]
pub struct Services {
    values: std::collections::HashMap<std::any::TypeId, Arc<dyn std::any::Any + Send + Sync>>,
    installers: Vec<fn(&mut hooks::Registry)>,
    disconnect_hooks: Vec<Arc<dyn Fn(Uuid) + Send + Sync>>,
}

impl Services {
    pub fn insert<T: Send + Sync + 'static>(&mut self, service: Arc<T>) {
        self.values.insert(std::any::TypeId::of::<T>(), service);
    }

    pub fn get<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.values
            .get(&std::any::TypeId::of::<T>())?
            .clone()
            .downcast()
            .ok()
    }

    pub fn install(&mut self, installer: fn(&mut hooks::Registry)) {
        self.installers.push(installer);
    }

    pub fn on_disconnect(&mut self, hook: impl Fn(Uuid) + Send + Sync + 'static) {
        self.disconnect_hooks.push(Arc::new(hook));
    }

    pub(crate) fn fire_disconnect(&self, player: Uuid) {
        for hook in &self.disconnect_hooks {
            hook(player);
        }
    }
}

/// The running simulation: scheduler, hub and shared data.
#[derive(Clone)]
pub struct Sim {
    hub: crossbeam_channel::Sender<hub::HubMsg>,
    pub globals: Arc<Globals>,
    pub scheduler: Scheduler,
    stats: Arc<hub::HubStats>,
    pub services: Arc<Services>,
}

impl Sim {
    /// Starts the scheduler (`threads` sim workers) and the hub with the P1 instances.
    pub fn start(
        data_dir: &Path,
        content_dir: &Path,
        threads: usize,
        instances: Vec<(String, hooks::Setup)>,
        hang_after: std::time::Duration,
    ) -> Result<Self, String> {
        Self::start_with_services(
            data_dir,
            content_dir,
            threads,
            instances,
            hang_after,
            Services::default(),
        )
    }

    pub fn start_with_services(
        data_dir: &Path,
        content_dir: &Path,
        threads: usize,
        instances: Vec<(String, hooks::Setup)>,
        hang_after: std::time::Duration,
        services: Services,
    ) -> Result<Self, String> {
        let services = Arc::new(services);
        meteus_runtime::enable_high_resolution_timers();
        let globals = Globals::shared(data_dir)?;
        let maps = maps::MapStore::shared(data_dir, content_dir)?;
        let lobby = lobby_spawn(content_dir);
        let (hub_tx, hub_rx) = crossbeam_channel::unbounded();
        let panic_tx = hub_tx.clone();
        let scheduler = Scheduler::start(threads, move |id| {
            let _ = panic_tx.send(hub::HubMsg::InstancePanicked(id));
        });
        let hang_tx = hub_tx.clone();
        scheduler.start_watchdog(hang_after, move |id| {
            let _ = hang_tx.send(hub::HubMsg::InstanceHung(id));
        });
        let stats = Arc::new(hub::HubStats::default());
        let ctx = SimContext {
            sched: scheduler.clone(),
            globals: globals.clone(),
            maps,
            hub: hub_tx.clone(),
        };
        hub::spawn(hub_rx, ctx, lobby, stats.clone(), instances, services.clone());
        Ok(Self {
            hub: hub_tx,
            globals,
            scheduler,
            stats,
            services,
        })
    }

    /// A player finished configuration: register them and start forwarding their packets.
    pub fn join(&self, mut session: Session, perms: u64) {
        let route = Arc::new(Route::default());
        let uuid = session.profile.id;
        let entity_id = self.globals.allocate_entity_ids(1);
        let carry = PlayerCarry {
            profile: session.profile.clone(),
            version: session.version,
            client_info: session.client_info.clone(),
            tx: session.tx.clone(),
            entity_id,
            joined: false,
            world_generation: 0,
            perms,
            mirror: display::ClientMirror::default(),
            ender: vec![item::ItemStack::EMPTY; 27],
            xp: Experience {
                seed: rand_seed(),
                ..Experience::default()
            },
            brand: session.brand.clone(),
        };
        let (ctl_tx, mut ctl_rx) = tokio::sync::mpsc::unbounded_channel::<Control>();
        let _ = self.hub.send(hub::HubMsg::Join {
            carry: Box::new(carry),
            route: route.clone(),
            ctl: ctl_tx,
        });
        let hub = self.hub.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    body = session.inbound.recv() => match body {
                        Some(body) => route.deliver(uuid, body),
                        None => break,
                    },
                    Some(Control::Reconfigure(tx)) = ctl_rx.recv() => {
                        match meteus_net::reconfigure(&tx, &mut session.inbound, &session.bundle, session.full_registry_data).await {
                            Ok(client_info) => {
                                let _ = hub.send(hub::HubMsg::Reconfigured { player: uuid, client_info });
                            }
                            Err(e) => {
                                tracing::warn!("{uuid}: reconfiguration failed: {e}");
                                break;
                            }
                        }
                    }
                }
            }
            let _ = hub.send(hub::HubMsg::Disconnected {
                player: uuid,
                entity_id,
            });
        });
    }

    /// Players currently known to the hub.
    pub fn online(&self) -> usize {
        self.stats.online.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Kicks every player with `reason` and runs their leave handling. Returns when all
    /// instances have handled it and the kick messages are sent, or after `within` (an instance
    /// that hangs, a peer that does not read): true if nothing was left.
    pub async fn disconnect_all(&self, reason: mc_nbt::Tag, within: std::time::Duration) -> bool {
        let (done, mut kicked) = tokio::sync::mpsc::unbounded_channel();
        let _ = self.hub.send(hub::HubMsg::DisconnectAll { reason, done });
        tokio::time::timeout(within, async {
            let mut open = Vec::new();
            // Ends when the hub and every instance have dropped their senders.
            while let Some(tx) = kicked.recv().await {
                open.push(tx);
            }
            while open.iter().any(|tx| !tx.is_closed()) {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .is_ok()
    }

    pub fn hub_stats(&self) -> &hub::HubStats {
        &self.stats
    }

    pub fn scheduler(&self) -> &Scheduler {
        &self.scheduler
    }

    pub fn shutdown(&self) {
        self.scheduler.shutdown();
    }
}
