//! The Hub: a single actor thread owning where every player is.
//!
//! Location state machine (only the hub writes it):
//! `Attached { instance }` → (transfer) → `Moving { to, ticket }` → (source detached the
//! player with the same ticket) → `Attached { to }`. A message with a stale ticket does
//! nothing, so evacuations and transfers cannot race into a duplicated or lost player.

use crate::instance::Instance;
use crate::{InMsg, Inbox, PlayerCarry, Route};
use crossbeam_channel::Receiver;
use meteus_runtime::InstanceId;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

pub enum HubMsg {
    Join {
        carry: Box<PlayerCarry>,
        route: Arc<Route>,
        ctl: tokio::sync::mpsc::UnboundedSender<crate::Control>,
    },
    /// A player finished an evacuation's configuration phase.
    Reconfigured {
        player: Uuid,
        client_info: Option<meteus_net::ClientInformation>,
    },
    /// A player asked to go to another instance (by name).
    Transfer {
        player: Uuid,
        target: String,
    },
    /// An instance released a player for a pending move.
    Detached {
        carry: Box<PlayerCarry>,
        ticket: u64,
    },
    /// The connection ended.
    Disconnected {
        player: Uuid,
        /// The session that ended. A session replaced by a newer login of the same account must
        /// not end the new one. `None`: whatever session the player has now.
        route: Option<Arc<Route>>,
    },
    InstancePanicked(InstanceId),
    /// The watchdog abandoned an instance whose tick never returned.
    InstanceHung(InstanceId),
}

#[derive(Default)]
pub struct HubStats {
    pub online: AtomicUsize,
    pub moves: AtomicUsize,
}

enum Location {
    Attached {
        instance: String,
    },
    Moving {
        from: String,
        to: String,
        ticket: u64,
    },
    /// Going through the configuration phase after its instance failed.
    Evacuating,
}

struct PlayerEntry {
    route: Arc<Route>,
    location: Location,
    core: crate::CarryCore,
    ctl: tokio::sync::mpsc::UnboundedSender<crate::Control>,
}

struct Hub {
    rx: Receiver<HubMsg>,
    instances: HashMap<String, (Inbox, InstanceId)>,
    /// Where new players join.
    default: Option<String>,
    players: HashMap<Uuid, PlayerEntry>,
    next_ticket: u64,
    stats: Arc<HubStats>,
    services: Arc<crate::Services>,
}

pub fn spawn(
    rx: Receiver<HubMsg>,
    ctx: crate::SimContext,
    lobby: (String, [f64; 3], f32),
    stats: Arc<HubStats>,
    defs: Vec<(String, crate::hooks::Setup)>,
    services: Arc<crate::Services>,
) {
    let mut instances = HashMap::new();
    // Instance initializers may select a file-backed or generated template.
    let default = defs.first().map(|(n, _)| n.clone());
    match ctx.maps.template(&lobby.0) {
        Ok(t) => {
            for (name, setup) in &defs {
                let (inbox, id) = Instance::spawn_with_services(
                    &ctx,
                    name,
                    t.clone(),
                    (lobby.1, lobby.2),
                    setup,
                    services.clone(),
                );
                instances.insert(name.clone(), (inbox, id));
            }
        }
        Err(e) => tracing::error!("lobby map {}: {e}", lobby.0),
    }
    let hub = Hub {
        rx,
        instances,
        default,
        players: HashMap::new(),
        next_ticket: 1,
        stats,
        services,
    };
    std::thread::Builder::new()
        .name("hub".into())
        .spawn(move || hub.run())
        .expect("spawn hub");
}

impl Hub {
    fn run(mut self) {
        while let Ok(msg) = self.rx.recv() {
            // A bug in one message must not take the hub down.
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle(msg))).is_err() {
                tracing::error!("hub message panicked");
            }
            self.stats.online.store(self.players.len(), Ordering::Relaxed);
        }
    }

    /// Where evacuated or redirected players go: the default instance, else any live one.
    fn fallback_instance(&self) -> Option<String> {
        self.default_instance().or_else(|| {
            let mut names: Vec<&String> = self.instances.keys().collect();
            names.sort();
            names.first().map(|n| n.to_string())
        })
    }

    /// Takes a failed instance out of service and sends its players through the
    /// configuration phase into a live instance (state they had there is gone).
    fn evacuate(&mut self, id: InstanceId, what: &str) {
        let Some(name) = self
            .instances
            .iter()
            .find(|(_, (_, i))| *i == id)
            .map(|(n, _)| n.clone())
        else {
            return;
        };
        tracing::error!("instance {name} {what}; evacuating its players");
        self.instances.remove(&name);
        if self.default.as_deref() == Some(name.as_str()) {
            self.default = None;
        }
        for entry in self.players.values_mut() {
            let affected = match &entry.location {
                Location::Attached { instance } => *instance == name,
                Location::Moving { from, .. } => *from == name,
                Location::Evacuating => false,
            };
            if !affected {
                continue;
            }
            entry.route.detach();
            // Everything the failed instance still holds for this player goes dead.
            entry.core.tx = entry.core.tx.renew();
            entry.location = Location::Evacuating;
            let _ = entry.ctl.send(crate::Control::Reconfigure(entry.core.tx.clone()));
        }
    }

    fn default_instance(&self) -> Option<String> {
        self.default.clone().filter(|d| self.instances.contains_key(d))
    }

    fn handle(&mut self, msg: HubMsg) {
        match msg {
            HubMsg::Join { carry, route, ctl } => {
                let uuid = carry.profile.id;
                let Some(target) = self.default_instance() else {
                    return;
                };
                // A second login with the same account replaces the first (vanilla kicks it).
                if let Some(old) = self.players.remove(&uuid) {
                    old.route.detach();
                    if let Location::Attached { instance } = old.location
                        && let Some((inbox, _)) = self.instances.get(&instance)
                    {
                        inbox.send(InMsg::Disconnected { player: uuid });
                    }
                }
                let (inbox, _) = &self.instances[&target];
                let core = carry.core();
                route.attach(uuid, inbox.clone());
                inbox.send(InMsg::Attach(carry));
                self.players.insert(
                    uuid,
                    PlayerEntry {
                        route,
                        location: Location::Attached { instance: target },
                        core,
                        ctl,
                    },
                );
            }
            HubMsg::Transfer { player, target } => {
                let Some(entry) = self.players.get_mut(&player) else {
                    return;
                };
                let Location::Attached { instance } = &entry.location else {
                    return;
                };
                if *instance == target || !self.instances.contains_key(&target) {
                    return;
                }
                let ticket = self.next_ticket;
                self.next_ticket += 1;
                let (from, _) = &self.instances[instance];
                entry.route.detach();
                from.send(InMsg::Detach { player, ticket });
                entry.location = Location::Moving {
                    from: instance.clone(),
                    to: target,
                    ticket,
                };
            }
            HubMsg::Detached { carry, ticket } => {
                let uuid = carry.profile.id;
                let Some(entry) = self.players.get_mut(&uuid) else {
                    return;
                };
                let Location::Moving { to, ticket: t, .. } = &entry.location else {
                    return;
                };
                if *t != ticket {
                    return;
                }
                // The target may have failed meanwhile: fall back to a live instance.
                let to = if self.instances.contains_key(to) {
                    to.clone()
                } else {
                    match self.fallback_instance() {
                        Some(f) => f,
                        None => return,
                    }
                };
                let Some(entry) = self.players.get_mut(&uuid) else {
                    return;
                };
                let (inbox, _) = &self.instances[&to];
                entry.route.attach(uuid, inbox.clone());
                inbox.send(InMsg::Attach(carry));
                entry.location = Location::Attached { instance: to };
                self.stats.moves.fetch_add(1, Ordering::Relaxed);
            }
            HubMsg::Disconnected { player, route } => {
                if let Some(route) = route
                    && self
                        .players
                        .get(&player)
                        .is_some_and(|entry| !Arc::ptr_eq(&entry.route, &route))
                {
                    return;
                }
                if let Some(entry) = self.players.remove(&player) {
                    entry.route.detach();
                    match entry.location {
                        Location::Attached { instance } => {
                            if let Some(i) = self.instances.get(&instance) {
                                i.0.send(InMsg::Disconnected { player });
                            } else {
                                self.services.fire_disconnect(player);
                            }
                        }
                        // The source may still hold the player if Detach hasn't detached them yet.
                        Location::Moving { from, .. } => {
                            if let Some(i) = self.instances.get(&from) {
                                i.0.send(InMsg::Disconnected { player });
                            }
                            self.services.fire_disconnect(player);
                        }
                        Location::Evacuating => {
                            self.services.fire_disconnect(player);
                        }
                    }
                }
            }
            HubMsg::InstancePanicked(id) => self.evacuate(id, "crashed"),
            HubMsg::InstanceHung(id) => self.evacuate(id, "hung"),
            HubMsg::Reconfigured { player, client_info } => {
                let Some(target) = self.fallback_instance() else {
                    if let Some(e) = self.players.remove(&player) {
                        e.core
                            .tx
                            .close_with(&mc_proto::packets::play::PlayDisconnect(mc_nbt::Tag::String(
                                "서버에 문제가 생겨 연결을 끊었습니다. 다시 접속해 주세요.".into(),
                            )));
                    }
                    return;
                };
                let Some(entry) = self.players.get_mut(&player) else {
                    return;
                };
                if !matches!(entry.location, Location::Evacuating) {
                    return;
                }
                if let Some(ci) = client_info {
                    entry.core.client_info = ci;
                }
                let carry = Box::new(PlayerCarry::fresh(&entry.core));
                let (inbox, _) = &self.instances[&target];
                entry.route.attach(player, inbox.clone());
                inbox.send(InMsg::Attach(carry));
                tracing::info!("{} evacuated to {target}", entry.core.profile.name);
                entry.location = Location::Attached { instance: target };
            }
        }
    }
}
