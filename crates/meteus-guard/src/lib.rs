//! `meteus-guard`: server-authoritative anticheat (Grim replacement).
//!
//! Uses the owning instance's `World`, `BlockTable`, `set_velocity` transactions, and vanilla
//! physics prediction instead of maintaining a duplicate per-player world copy or manual
//! "exempt" flags.

mod checks;
pub mod config;
mod predict;

pub use config::{AlertRule, GuardConfig, GuardMode};

use checks::PlayerCheckState;
use meteus_sim::guard::{AttackContext, Guard, GuardAlert, MoveContext, Verdict};
use std::collections::HashMap;
use uuid::Uuid;

pub struct MeteusGuard {
    cfg: GuardConfig,
    players: HashMap<Uuid, PlayerCheckState>,
    alerts: Vec<GuardAlert>,
}

impl MeteusGuard {
    pub fn new(cfg: GuardConfig) -> Self {
        Self {
            cfg,
            players: HashMap::new(),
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
        let st = self.players.entry(ctx.player).or_default();
        checks::check_movement(&self.cfg, st, ctx, &mut self.alerts)
    }

    fn player_input(&mut self, player: Uuid, flags: u8) {
        let st = self.players.entry(player).or_default();
        st.predict.last_input_flags = Some(flags);
    }

    fn packet_time(&mut self, player: Uuid, now_nanos: u64) {
        let st = self.players.entry(player).or_default();
        st.last_now_ns = now_nanos;
    }

    fn attack(&mut self, ctx: &AttackContext<'_>) -> bool {
        let st = self.players.entry(ctx.attacker).or_default();
        checks::check_attack(&self.cfg, st, ctx, &mut self.alerts)
    }

    fn block_action(&mut self, _player: Uuid, _pos: mc_types::BlockPos) -> bool {
        true
    }

    fn velocity(&mut self, player: Uuid, velocity: [f64; 3], transaction: Option<i32>) {
        let st = self.players.entry(player).or_default();
        predict::queue_velocity(&mut st.predict, velocity, transaction);
    }

    fn on_teleport(&mut self, player: Uuid, pos: [f64; 3], teleport_id: i32) {
        let st = self.players.entry(player).or_default();
        st.predict.pending_teleports.push_back((teleport_id, pos));
        if st.predict.pending_teleports.len() > 32 {
            st.predict.pending_teleports.pop_front();
        }
    }

    fn teleport_confirmed(&mut self, player: Uuid, _teleport_id: i32) {
        let st = self.players.entry(player).or_default();
        st.predict.vel = [0.0; 3];
        st.predict.initialized = false;
        // `LivingEntity.noJumpDelay` is client-side state that a teleport packet does not
        // reset; it keeps ticking down (or is cleared when jump is released) on its own.
        st.simulation_advantage = 0.0;
        // Velocities queued before the teleport belong to the old position; keeping a
        // confirmed one would flag the first neutral move at the destination as a missed
        // knockback and trigger a false setback.
        st.predict.pending_velocities.clear();
        st.predict.pending_teleports.clear();
    }

    fn client_brand(&mut self, player: Uuid, brand: &str) {
        let st = self.players.entry(player).or_default();
        checks::check_brand(&self.cfg, st, player, brand, &mut self.alerts);
    }

    fn wants_transactions(&self) -> bool {
        true
    }

    fn transaction(&mut self, player: Uuid, id: i32) {
        let st = self.players.entry(player).or_default();
        predict::confirm_transaction(&mut st.predict, id);
    }

    fn drain_alerts(&mut self) -> Vec<GuardAlert> {
        std::mem::take(&mut self.alerts)
    }

    fn player_left(&mut self, player: Uuid) {
        self.players.remove(&player);
    }
}
