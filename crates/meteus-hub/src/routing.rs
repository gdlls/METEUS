//! Instance registry, fill-order capacity routing, forced hosts (`pvp.<address>`),
//! TTL seat reservations (for party follow), and 300s rejoin seats.

use std::collections::HashMap;
use uuid::Uuid;

pub const HEARTBEAT_STALE_MS: i64 = 5_000;
pub const HIGH_MSPT_THRESHOLD: f32 = 45.0;
pub const DEFAULT_REJOIN_TTL_MS: i64 = 300_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstanceRole {
    Lobby,
    Pvp,
    Bedwars,
    Skywars,
    Bridge,
    BuildBattle,
    TntRun,
    Build,
    Dev,
}

impl InstanceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            InstanceRole::Lobby => "lobby",
            InstanceRole::Pvp => "pvp",
            InstanceRole::Bedwars => "bedwars",
            InstanceRole::Skywars => "skywars",
            InstanceRole::Bridge => "bridge",
            InstanceRole::BuildBattle => "buildbattle",
            InstanceRole::TntRun => "tntrun",
            InstanceRole::Build => "build",
            InstanceRole::Dev => "dev",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "lobby" => Some(InstanceRole::Lobby),
            "pvp" => Some(InstanceRole::Pvp),
            "bedwars" => Some(InstanceRole::Bedwars),
            "skywars" => Some(InstanceRole::Skywars),
            "bridge" => Some(InstanceRole::Bridge),
            "buildbattle" => Some(InstanceRole::BuildBattle),
            "tntrun" => Some(InstanceRole::TntRun),
            "build" => Some(InstanceRole::Build),
            "dev" => Some(InstanceRole::Dev),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceState {
    Starting,
    Open,
    Draining,
    Stopping,
}

#[derive(Clone, Debug)]
pub struct InstanceMeta {
    pub id: String,
    pub role: InstanceRole,
    pub soft_cap: usize,
    pub hard_cap: usize,
    pub state: InstanceState,
    pub online: usize,
    pub mspt_ms: f32,
    pub last_heartbeat_ms: i64,
}

#[derive(Clone, Debug)]
pub struct SeatReservation {
    pub ticket: u64,
    pub instance_id: String,
    pub players: Vec<Uuid>,
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejoinSeat {
    pub player: Uuid,
    pub instance_id: String,
    pub game: String,
    pub expires_at_ms: i64,
}

/// Addresses the network had before the one in `content/lang/theme.toml`.
const OLD_ADDRESSES: [&str; 2] = ["meteus.xgs.kr", "meteus.kr"];

#[derive(Debug)]
pub struct Router {
    instances: HashMap<String, InstanceMeta>,
    forced_hosts: HashMap<String, InstanceRole>,
    reservations: HashMap<u64, SeatReservation>,
    next_ticket: u64,
    rejoins: HashMap<Uuid, RejoinSeat>,
}

impl Default for Router {
    fn default() -> Self {
        let forced_hosts = OLD_ADDRESSES.map(|old| (format!("pvp.{old}"), InstanceRole::Pvp));
        Self {
            instances: HashMap::new(),
            forced_hosts: forced_hosts.into(),
            reservations: HashMap::new(),
            next_ticket: 1,
            rejoins: HashMap::new(),
        }
    }
}

impl Router {
    /// `address` is where players connect to: `pvp.<address>` leads to PvP. The same names of the
    /// earlier addresses keep working.
    pub fn new(address: &str) -> Self {
        let mut router = Self::default();
        if !address.is_empty() {
            let host = format!("pvp.{}", address.to_ascii_lowercase());
            router.forced_hosts.insert(host, InstanceRole::Pvp);
        }
        router
    }

    pub fn register_instance(&mut self, meta: InstanceMeta) {
        self.instances.insert(meta.id.clone(), meta);
    }

    pub fn update_heartbeat(
        &mut self,
        id: &str,
        online: usize,
        mspt_ms: f32,
        state: InstanceState,
        now_ms: i64,
    ) {
        if let Some(m) = self.instances.get_mut(id) {
            m.online = online;
            m.mspt_ms = mspt_ms;
            m.state = state;
            m.last_heartbeat_ms = now_ms;
        }
    }

    pub fn get(&self, id: &str) -> Option<&InstanceMeta> {
        self.instances.get(id)
    }

    pub fn all_instances(&self) -> impl Iterator<Item = &InstanceMeta> {
        self.instances.values()
    }

    /// Resolves initial role from handshake hostname (`pvp.<address>:25565.` works too).
    pub fn initial_role_for_host(&self, host: &str) -> InstanceRole {
        let clean = host
            .trim()
            .split(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_ascii_lowercase();
        self.forced_hosts
            .get(&clean)
            .copied()
            .unwrap_or(InstanceRole::Lobby)
    }

    pub fn expire_reservations(&mut self, now_ms: i64) {
        self.reservations.retain(|_, r| r.expires_at_ms > now_ms);
    }

    pub fn reserved_for(&self, instance_id: &str, now_ms: i64) -> usize {
        self.reservations
            .values()
            .filter(|r| r.instance_id == instance_id && r.expires_at_ms > now_ms)
            .map(|r| r.players.len())
            .sum()
    }

    /// Fill-order instance selection matching D53:
    /// - Excludes non-`Open`, stale heartbeat (>5s), or high-MSPT (>45ms) instances.
    /// - Prefers the fullest open instance that still fits within `soft_cap`, otherwise picks the
    ///   least-loaded instance under `hard_cap`.
    pub fn choose_instance(
        &mut self,
        role: InstanceRole,
        seats_needed: usize,
        now_ms: i64,
    ) -> Option<String> {
        self.expire_reservations(now_ms);
        let candidates: Vec<(String, usize, usize, usize)> = self
            .instances
            .values()
            .filter(|m| {
                m.role == role
                    && m.state == InstanceState::Open
                    && now_ms - m.last_heartbeat_ms <= HEARTBEAT_STALE_MS
                    && m.mspt_ms <= HIGH_MSPT_THRESHOLD
            })
            .filter_map(|m| {
                let occ = m.online + self.reserved_for(&m.id, now_ms);
                (occ + seats_needed <= m.hard_cap).then(|| (m.id.clone(), occ, m.soft_cap, m.hard_cap))
            })
            .collect();

        // Fill-to-cap: fullest instance fitting within soft_cap.
        let under_soft = candidates
            .iter()
            .filter(|(_, occ, soft, _)| occ + seats_needed <= *soft)
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
        if let Some((id, _, _, _)) = under_soft {
            return Some(id.clone());
        }
        // Fallback when soft caps are reached: least-full instance still under hard_cap.
        candidates
            .iter()
            .min_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
            .map(|(id, _, _, _)| id.clone())
    }

    pub fn reserve_seats(
        &mut self,
        instance_id: &str,
        players: Vec<Uuid>,
        ttl_ms: i64,
        now_ms: i64,
    ) -> Option<u64> {
        self.expire_reservations(now_ms);
        let m = self.instances.get(instance_id)?;
        if m.state != InstanceState::Open {
            return None;
        }
        let occ = m.online + self.reserved_for(instance_id, now_ms);
        if occ + players.len() > m.hard_cap {
            return None;
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.reservations.insert(
            ticket,
            SeatReservation {
                ticket,
                instance_id: instance_id.to_owned(),
                players,
                expires_at_ms: now_ms + ttl_ms,
            },
        );
        Some(ticket)
    }

    /// A player arrived somewhere: their reserved seat now counts as an online player.
    pub fn seat_taken(&mut self, player: Uuid) {
        self.reservations.retain(|_, r| {
            r.players.retain(|&p| p != player);
            !r.players.is_empty()
        });
    }

    pub fn release_reservation(&mut self, ticket: u64) -> bool {
        self.reservations.remove(&ticket).is_some()
    }

    pub fn set_rejoin(
        &mut self,
        player: Uuid,
        instance_id: impl Into<String>,
        game: impl Into<String>,
        ttl_ms: i64,
        now_ms: i64,
    ) {
        self.prune_expired_rejoins(now_ms);
        self.rejoins.insert(
            player,
            RejoinSeat {
                player,
                instance_id: instance_id.into(),
                game: game.into(),
                expires_at_ms: now_ms + ttl_ms,
            },
        );
    }

    pub fn rejoin_target(&self, player: Uuid) -> Option<&str> {
        self.rejoins.get(&player).map(|s| s.instance_id.as_str())
    }

    pub fn take_rejoin(&mut self, player: Uuid, now_ms: i64) -> Option<RejoinSeat> {
        self.prune_expired_rejoins(now_ms);
        let seat = self.rejoins.remove(&player)?;
        if seat.expires_at_ms > now_ms
            && self.instances.get(&seat.instance_id).is_some_and(|m| {
                m.state == InstanceState::Open && now_ms - m.last_heartbeat_ms <= HEARTBEAT_STALE_MS
            })
        {
            Some(seat)
        } else {
            None
        }
    }

    pub fn clear_rejoins_for_instance(&mut self, instance_id: &str) {
        self.rejoins.retain(|_, s| s.instance_id != instance_id);
    }

    pub fn prune_expired_rejoins(&mut self, now_ms: i64) {
        self.rejoins.retain(|_, s| s.expires_at_ms > now_ms);
    }
}
