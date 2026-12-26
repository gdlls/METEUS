//! `meteus-guard`: server-authoritative anticheat (Grim replacement).
//!
//! Uses the owning instance's `World`, `BlockTable`, `set_velocity` transactions, and vanilla
//! physics prediction instead of maintaining a duplicate per-player world copy or manual
//! "exempt" flags.

mod checks;
pub mod config;
mod lag;
mod predict;
mod scene;

pub use config::{AlertRule, GuardConfig, GuardMode};

use checks::PlayerCheckState;
use lag::{Lag, Track};
use mc_data::blocks::BlockState;
use meteus_sim::guard::{AttackContext, Guard, GuardAlert, MoveContext, Verdict};
use std::collections::HashMap;
use uuid::Uuid;

pub struct MeteusGuard {
    cfg: GuardConfig,
    players: HashMap<Uuid, PlayerCheckState>,
    /// Recent positions of the players, for attacks and collisions between them.
    tracks: HashMap<Uuid, Track>,
    lag: Lag,
    scratch: predict::Scratch,
    alerts: Vec<GuardAlert>,
}

impl MeteusGuard {
    pub fn new(cfg: GuardConfig) -> Self {
        Self {
            cfg,
            players: HashMap::new(),
            tracks: HashMap::new(),
            lag: Lag::default(),
            scratch: predict::Scratch::default(),
            alerts: Vec::new(),
        }
    }

    pub fn enforcing() -> Self {
        Self::new(GuardConfig::enforcing())
    }

    pub fn log_only() -> Self {
        Self::new(GuardConfig::log_only())
    }

    pub fn config(&self) -> &GuardConfig {
        &self.cfg
    }

    /// The player's state; a new one starts at the newest ping, which it was not sent.
    fn state(&mut self, player: Uuid) -> &mut PlayerCheckState {
        let sent = self.lag.sent;
        self.players.entry(player).or_insert_with(|| {
            let mut st = PlayerCheckState::default();
            st.predict.confirmed_tick = sent;
            st
        })
    }

    fn sent_velocity_ping(&mut self, transaction: Option<i32>) {
        if let Some(id) = transaction {
            self.lag.last_id = Some(self.lag.last_id.map_or(id, |last| last.min(id)));
        }
    }
}

pub fn make_enforcing() -> Box<dyn Guard> {
    Box::new(MeteusGuard::enforcing())
}

pub fn make_log_only() -> Box<dyn Guard> {
    Box::new(MeteusGuard::log_only())
}

/// Factory suitable for `meteus_sim::hooks::Setup::guard`.
pub fn setup_guard(mode: GuardMode) -> fn() -> Box<dyn Guard> {
    match mode {
        GuardMode::LogOnly => make_log_only,
        GuardMode::Enforce => make_enforcing,
    }
}

impl Guard for MeteusGuard {
    fn movement(&mut self, _player: Uuid, _from: [f64; 3], _to: [f64; 3], _on_ground: bool) -> Verdict {
        Verdict::Accept
    }

    fn movement_ctx(&mut self, ctx: &MoveContext<'_>) -> Verdict {
        self.state(ctx.player);
        let st = self.players.get_mut(&ctx.player).expect("created above");
        let verdict = checks::check_movement(
            &self.cfg,
            st,
            &self.lag,
            &self.tracks,
            &mut self.scratch,
            ctx,
            &mut self.alerts,
        );
        if ctx.game_mode == 3 {
            // Spectators are neither pushed nor hit.
            self.tracks.remove(&ctx.player);
        } else if verdict == Verdict::Accept && ctx.to.iter().all(|c| c.is_finite()) {
            self.tracks
                .entry(ctx.player)
                .or_default()
                .record(self.lag.sent + 1, ctx.to, ctx.height);
        }
        verdict
    }

    fn player_input(&mut self, player: Uuid, flags: u8) {
        let st = self.state(player);
        predict::set_input(&mut st.predict, flags);
    }

    fn packet_time(&mut self, player: Uuid, now_nanos: u64) {
        let st = self.state(player);
        st.last_now_ns = now_nanos;
    }

    fn attack(&mut self, ctx: &AttackContext<'_>) -> bool {
        self.state(ctx.attacker);
        let st = self.players.get_mut(&ctx.attacker).expect("created above");
        checks::check_attack(&self.cfg, st, &self.lag, &self.tracks, ctx, &mut self.alerts)
    }

    fn block_action(&mut self, _player: Uuid, _pos: mc_types::BlockPos) -> bool {
        true
    }

    fn velocity(&mut self, player: Uuid, velocity: [f64; 3], transaction: Option<i32>) {
        self.sent_velocity_ping(transaction);
        let tick = self.lag.sent;
        predict::queue_velocity(&mut self.state(player).predict, velocity, transaction, tick);
    }

    fn impulse(&mut self, player: Uuid, delta: [f64; 3], _velocity: [f64; 3], transaction: Option<i32>) {
        self.sent_velocity_ping(transaction);
        let tick = self.lag.sent;
        predict::queue_impulse(&mut self.state(player).predict, delta, transaction, tick);
    }

    fn rocket_boost(&mut self, player: Uuid, _velocity: [f64; 3]) {
        let sent = self.lag.sent;
        predict::rocket_boost(&mut self.state(player).predict, sent);
    }

    fn attack_sent(&mut self, player: Uuid) {
        let st = self.state(player);
        st.predict.attacks = st.predict.attacks.saturating_add(1);
    }

    fn client_flight(&mut self, player: Uuid, flying: bool, accepted: bool) {
        let sent = self.lag.sent;
        predict::client_flight(&mut self.state(player).predict, flying, accepted, sent);
    }

    fn block_changed(&mut self, pos: mc_types::BlockPos, old: BlockState, _new: BlockState) {
        if !self.players.is_empty() {
            self.lag.block_changed([pos.x, pos.y, pos.z], old);
        }
    }

    fn on_teleport(&mut self, player: Uuid, pos: [f64; 3], teleport_id: i32) {
        let entering = !self.players.contains_key(&player);
        let tick = self.lag.sent + 1;
        let st = self.state(player);
        st.entering |= entering;
        predict::queue_teleport(&mut st.predict, teleport_id, pos);
        self.tracks.entry(player).or_default().restart(tick, pos);
    }

    fn teleport_confirmed(&mut self, player: Uuid, teleport_id: i32) {
        let st = self.state(player);
        st.entering = false;
        st.simulation_advantage = 0.0;
        // Velocities sent before the teleport belong to the old position; requiring one
        // would flag the first neutral move at the destination as a missed knockback and
        // trigger a false setback. Later ones still count.
        predict::confirm_teleport(&mut st.predict, teleport_id, st.last_now_ns);
    }

    fn client_brand(&mut self, player: Uuid, brand: &str) {
        self.state(player);
        let st = self.players.get_mut(&player).expect("created above");
        checks::check_brand(&self.cfg, st, player, brand, &mut self.alerts);
    }

    fn wants_transactions(&self) -> bool {
        true
    }

    fn transactions_sent(&mut self, id: i32, now_nanos: u64) {
        self.lag.ping_sent(id, now_nanos);
    }

    fn transaction(&mut self, player: Uuid, id: i32) {
        // Ids count down; one below the newest was never sent (or by another instance).
        if self.lag.last_id.is_some_and(|last| id < last) {
            return;
        }
        let reached = self.lag.reached(id);
        let st = self.state(player);
        if st.entering {
            return;
        }
        predict::confirm_transaction(&mut st.predict, id);
        if let Some((tick, sent_ns)) = reached {
            st.predict.confirmed_tick = st.predict.confirmed_tick.max(tick);
            st.reply(sent_ns);
        }
    }

    fn drain_alerts(&mut self) -> Vec<GuardAlert> {
        std::mem::take(&mut self.alerts)
    }

    fn player_left(&mut self, player: Uuid) {
        self.players.remove(&player);
        self.tracks.remove(&player);
    }
}
