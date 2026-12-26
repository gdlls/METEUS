//! Anticheat check state and GrimAC threshold evaluators.

use crate::config::{AlertRule, GuardConfig, GuardMode};
use crate::predict::{self, PlayerPredictState};
use meteus_sim::guard::{AttackContext, GuardAlert, MoveContext, Verdict};
use meteus_sim::physics;
use std::collections::VecDeque;
use uuid::Uuid;

#[derive(Clone, Debug, Default)]
pub struct CheckTracker {
    pub vl: f64,
    pub last_flag_nanos: u64,
    pub next_alert_vl: Option<f64>,
}

impl CheckTracker {
    fn maybe_decay_expired(&mut self, now_nanos: u64, expiry_nanos: u64) {
        if self.vl > 0.0 && now_nanos.saturating_sub(self.last_flag_nanos) >= expiry_nanos {
            self.vl = 0.0;
            self.next_alert_vl = None;
        }
    }

    fn flag(&mut self, now_nanos: u64, expiry_nanos: u64, add_vl: f64, rule: AlertRule) -> Option<f64> {
        self.maybe_decay_expired(now_nanos, expiry_nanos);
        self.vl += add_vl;
        self.last_flag_nanos = now_nanos;
        let target = *self.next_alert_vl.get_or_insert(rule.threshold);
        if self.vl + 1.0E-9 >= target {
            self.next_alert_vl = if rule.interval > 0.0 {
                let steps = ((self.vl - target) / rule.interval).floor() + 1.0;
                Some(target + steps * rule.interval)
            } else {
                Some(f64::INFINITY)
            };
            Some(self.vl)
        } else {
            None
        }
    }

    fn decay(&mut self, amount: f64) {
        if self.vl > 0.0 {
            self.vl = (self.vl - amount).max(0.0);
        }
    }
}

#[derive(Debug, Default)]
pub struct PlayerCheckState {
    pub predict: PlayerPredictState,
    pub simulation_advantage: f64,
    pub simulation: CheckTracker,
    pub knockback: CheckTracker,
    pub phase: CheckTracker,
    pub noslow: CheckTracker,
    pub timer: CheckTracker,
    pub negative_timer: CheckTracker,
    pub reach: CheckTracker,
    pub bad_packets: CheckTracker,
    pub brand: CheckTracker,
    pub brand_reported: Option<String>,
    pub timer_balance_ns: i64,
    pub last_move_ns: Option<u64>,
    pub packet_timestamps: VecDeque<u64>,
    pub last_now_ns: u64,
}

fn push_alert(
    alerts: &mut Vec<GuardAlert>,
    player: Uuid,
    check: &str,
    vl: f64,
    verbose: String,
    setback: bool,
    cancelled: bool,
) {
    alerts.push(GuardAlert {
        player,
        check: check.to_owned(),
        vl,
        verbose,
        setback,
        cancelled,
    });
}

fn is_valid_coords(pos: [f64; 3], yaw: f32, pitch: f32) -> bool {
    pos.iter().all(|c| c.is_finite() && c.abs() < 3.0e7)
        && yaw.is_finite()
        && pitch.is_finite()
        && pitch.abs() <= 90.001
}

/// Evaluates all movement checks (`BadPackets`, `TimerA`, `NegativeTimer`, `Phase`,
/// `Knockback`, `NoSlow`, `Simulation`) for a single client move packet.
pub fn check_movement(
    cfg: &GuardConfig,
    st: &mut PlayerCheckState,
    ctx: &MoveContext<'_>,
    alerts: &mut Vec<GuardAlert>,
) -> Verdict {
    let enforce = cfg.mode == GuardMode::Enforce;
    st.last_now_ns = ctx.now_nanos;

    // 1. BadPackets (impossible values + >100 packets/sec flood)
    if !is_valid_coords(ctx.to, ctx.yaw, ctx.pitch) {
        let vl = st
            .bad_packets
            .flag(ctx.now_nanos, cfg.vl_decay_nanos, 1.0, cfg.badpackets_alert)
            .unwrap_or(st.bad_packets.vl);
        push_alert(
            alerts,
            ctx.player,
            "BadPackets",
            vl,
            format!(
                "invalid pos/rot pos={:?} yaw={} pitch={}",
                ctx.to, ctx.yaw, ctx.pitch
            ),
            enforce,
            false,
        );
        return if enforce {
            Verdict::Setback
        } else {
            Verdict::Accept
        };
    }

    // Track sliding 1s packet rate (only when timestamps are advancing cleanly)
    st.packet_timestamps.push_back(ctx.now_nanos);
    while let Some(&front) = st.packet_timestamps.front() {
        if ctx.now_nanos.saturating_sub(front) > 1_000_000_000 {
            st.packet_timestamps.pop_front();
        } else {
            break;
        }
    }
    if st.packet_timestamps.len() > cfg.max_packets_per_sec
        && let Some(vl) = st
            .bad_packets
            .flag(ctx.now_nanos, cfg.vl_decay_nanos, 1.0, cfg.badpackets_alert)
    {
        push_alert(
            alerts,
            ctx.player,
            "BadPackets",
            vl,
            format!("pps={} > {}", st.packet_timestamps.len(), cfg.max_packets_per_sec),
            false,
            false,
        );
    }

    // 2. TimerA / NegativeTimer (50ms expected cadence, +120ms / -1200ms drift bounds)
    let mut timer_setback = false;
    if let Some(prev_ns) = st.last_move_ns {
        let elapsed = ctx.now_nanos.saturating_sub(prev_ns).min(2_000_000_000) as i64;
        st.timer_balance_ns = (st.timer_balance_ns + 50_000_000 - elapsed).clamp(
            -cfg.negative_timer_drift_ns - 500_000_000,
            cfg.timer_drift_ns + 250_000_000,
        );
        if st.timer_balance_ns > cfg.timer_drift_ns {
            timer_setback = enforce;
            st.timer_balance_ns = cfg.timer_drift_ns;
            if let Some(vl) = st
                .timer
                .flag(ctx.now_nanos, cfg.vl_decay_nanos, 1.0, cfg.timer_alert)
            {
                push_alert(
                    alerts,
                    ctx.player,
                    "TimerA",
                    vl,
                    format!("balance_ms={:.1}", st.timer_balance_ns as f64 / 1.0e6),
                    timer_setback,
                    false,
                );
            }
        } else if st.timer_balance_ns < -cfg.negative_timer_drift_ns {
            st.timer_balance_ns = -cfg.negative_timer_drift_ns;
            if let Some(vl) = st
                .negative_timer
                .flag(ctx.now_nanos, cfg.vl_decay_nanos, 1.0, cfg.timer_alert)
            {
                push_alert(
                    alerts,
                    ctx.player,
                    "NegativeTimer",
                    vl,
                    format!("balance_ms={:.1}", st.timer_balance_ns as f64 / 1.0e6),
                    false,
                    false,
                );
            }
        }
    }
    st.last_move_ns = Some(ctx.now_nanos);

    // 3. Vanilla Physics Prediction
    let pred = predict::predict_step(&mut st.predict, ctx);

    // 4. Phase check (moving into a solid block from an unobstructed box)
    let mut phase_setback = false;
    if !ctx.flying && !ctx.gliding && ctx.game_mode != 3 {
        let from_bb = physics::inflate(
            physics::entity_box(ctx.from, 0.6, ctx.height),
            -0.01,
            -0.01,
            -0.01,
        );
        let to_bb = physics::inflate(physics::entity_box(ctx.to, 0.6, ctx.height), -0.01, -0.01, -0.01);
        let was_clear = !physics::colliding(ctx.world, ctx.blocks, from_bb);
        let now_inside = physics::colliding(ctx.world, ctx.blocks, to_bb);
        if was_clear && now_inside {
            st.phase.maybe_decay_expired(ctx.now_nanos, cfg.vl_decay_nanos);
            let crossed_alert = st
                .phase
                .flag(ctx.now_nanos, cfg.vl_decay_nanos, 1.0, cfg.phase_alert);
            phase_setback = enforce && st.phase.vl >= cfg.phase_setback_vl;
            if let Some(vl) = crossed_alert {
                push_alert(
                    alerts,
                    ctx.player,
                    "Phase",
                    vl,
                    format!("into solid block at {:?}", ctx.to),
                    phase_setback,
                    false,
                );
            } else if phase_setback {
                push_alert(
                    alerts,
                    ctx.player,
                    "Phase",
                    st.phase.vl,
                    format!("phase setback at {:?}", ctx.to),
                    true,
                    false,
                );
            }
        } else {
            st.phase.decay(cfg.phase_decay);
        }
    } else {
        st.phase.decay(cfg.phase_decay);
    }

    // 5. Knockback check (confirmed server velocity ignored by client)
    let mut kb_setback = false;
    if pred.missed_knockback && pred.knockback_offset > cfg.knockback_threshold {
        let immediate = pred.knockback_offset >= cfg.knockback_immediate_setback;
        kb_setback = enforce && immediate;
        let crossed = st.knockback.flag(
            ctx.now_nanos,
            cfg.vl_decay_nanos,
            pred.knockback_offset.max(1.0),
            cfg.knockback_alert,
        );
        if let Some(vl) = crossed {
            push_alert(
                alerts,
                ctx.player,
                "Knockback",
                vl,
                format!("missed_kb_offset={:.4}", pred.knockback_offset),
                kb_setback,
                false,
            );
        } else if kb_setback {
            push_alert(
                alerts,
                ctx.player,
                "Knockback",
                st.knockback.vl,
                format!("immediate kb setback offset={:.4}", pred.knockback_offset),
                true,
                false,
            );
        }
    }

    // 6. NoSlow check (moving horizontally faster than slowed speed while using an item)
    let mut noslow_setback = false;
    if ctx.using_item && !ctx.flying && ctx.game_mode != 3 && !pred.used_server_velocity {
        let horiz = ((ctx.to[0] - ctx.from[0]).powi(2) + (ctx.to[2] - ctx.from[2]).powi(2)).sqrt();
        if horiz > pred.max_slowed_horiz + cfg.noslow_threshold && pred.offset > cfg.noslow_threshold {
            let diff = horiz - pred.max_slowed_horiz;
            let crossed = st.noslow.flag(
                ctx.now_nanos,
                cfg.vl_decay_nanos,
                (diff * 10.0).max(1.0),
                cfg.noslow_alert,
            );
            noslow_setback = enforce && st.noslow.vl >= cfg.noslow_setback_vl;
            if let Some(vl) = crossed {
                push_alert(
                    alerts,
                    ctx.player,
                    "NoSlow",
                    vl,
                    format!("horiz={horiz:.4} max_slowed={:.4}", pred.max_slowed_horiz),
                    noslow_setback,
                    false,
                );
            }
        } else {
            st.noslow.decay(cfg.noslow_decay);
        }
    } else {
        st.noslow.decay(cfg.noslow_decay);
    }

    // 7. Simulation check (advantage accumulator + immediate setback >= 0.1)
    let mut sim_setback = false;
    if pred.offset > cfg.simulation_setback_threshold {
        st.simulation_advantage = (st.simulation_advantage + pred.offset).min(cfg.simulation_ceiling);
        let immediate = pred.offset >= cfg.simulation_immediate_setback;
        let advantage_setback = st.simulation_advantage >= cfg.simulation_max_advantage;
        sim_setback = enforce && (immediate || advantage_setback);
        let vl_add = pred.offset * 20.0;
        let crossed = st
            .simulation
            .flag(ctx.now_nanos, cfg.vl_decay_nanos, vl_add, cfg.simulation_alert);
        let advantage = st.simulation_advantage;
        if sim_setback {
            // Reset accumulated velocity/advantage after setback to mirror Grim.
            st.simulation_advantage = 0.0;
        }
        if let Some(vl) = crossed {
            push_alert(
                alerts,
                ctx.player,
                "Simulation",
                vl,
                format!("offset={:.4} adv={advantage:.3}", pred.offset),
                sim_setback,
                false,
            );
        } else if sim_setback {
            push_alert(
                alerts,
                ctx.player,
                "Simulation",
                st.simulation.vl,
                format!("setback offset={:.4}", pred.offset),
                true,
                false,
            );
        }
    } else {
        st.simulation_advantage *= cfg.simulation_decay;
    }

    if timer_setback || phase_setback || kb_setback || noslow_setback || sim_setback {
        Verdict::Setback
    } else {
        Verdict::Accept
    }
}

fn dist2_to_box(pt: [f64; 3], b: &physics::Aabb) -> f64 {
    (0..3)
        .map(|k| (b[k] - pt[k]).max(0.0).max(pt[k] - b[k + 3]).powi(2))
        .sum()
}

/// Evaluates melee reach and solid-wall line of sight.
pub fn check_attack(
    cfg: &GuardConfig,
    st: &mut PlayerCheckState,
    ctx: &AttackContext<'_>,
    alerts: &mut Vec<GuardAlert>,
) -> bool {
    let enforce = cfg.mode == GuardMode::Enforce;
    let max_reach = if ctx.creative {
        5.0_f64.max(ctx.reach_attribute)
    } else {
        ctx.reach_attribute
    } + cfg.reach_expand;

    // 0.1 hitbox margin matches vanilla entity targeting border tolerance.
    let target = physics::inflate(ctx.target_box, 0.1, 0.1, 0.1);
    let distance = dist2_to_box(ctx.attacker_eye, &target).sqrt();

    if distance > max_reach {
        let cancel = enforce && cfg.block_impossible_hits;
        let vl = st
            .reach
            .flag(st.last_now_ns, cfg.vl_decay_nanos, 1.0, cfg.reach_alert)
            .unwrap_or(st.reach.vl);
        push_alert(
            alerts,
            ctx.attacker,
            "Reach",
            vl,
            format!("distance={distance:.4} max={max_reach:.4}"),
            false,
            cancel,
        );
        return !cancel;
    }

    // Wall LOS check across horizontal center + inset corners and 3 vertical heights so corner peeks are allowed.
    let [min_x, min_y, min_z, max_x, max_y, max_z] = ctx.target_box;
    let cx = (min_x + max_x) * 0.5;
    let cz = (min_z + max_z) * 0.5;
    let inset_x = ((max_x - min_x) * 0.4).min(0.25);
    let inset_z = ((max_z - min_z) * 0.4).min(0.25);
    let xs = [cx, cx - inset_x, cx + inset_x];
    let zs = [cz, cz - inset_z, cz + inset_z];
    let ys = [min_y + 0.2, (min_y + max_y) * 0.5, min_y + (max_y - min_y) * 0.85];
    let mut all_blocked = true;
    'los: for &y in &ys {
        for &x in &xs {
            for &z in &zs {
                if !physics::clips_anything(ctx.world, ctx.blocks, ctx.attacker_eye, [x, y, z]) {
                    all_blocked = false;
                    break 'los;
                }
            }
        }
    }

    if all_blocked {
        let cancel = enforce && cfg.block_impossible_hits;
        let vl = st
            .reach
            .flag(st.last_now_ns, cfg.vl_decay_nanos, 1.0, cfg.reach_alert)
            .unwrap_or(st.reach.vl);
        push_alert(
            alerts,
            ctx.attacker,
            "Reach",
            vl,
            format!("wall-blocked hit distance={distance:.4}"),
            false,
            cancel,
        );
        return !cancel;
    }

    true
}

pub fn check_brand(
    cfg: &GuardConfig,
    st: &mut PlayerCheckState,
    player: Uuid,
    brand: &str,
    alerts: &mut Vec<GuardAlert>,
) {
    if brand.is_empty() || st.brand_reported.as_deref() == Some(brand) {
        return;
    }
    st.brand_reported = Some(brand.to_owned());
    if !cfg.is_ignored_brand(brand) {
        let vl = st
            .brand
            .flag(
                st.last_now_ns,
                cfg.vl_decay_nanos,
                1.0,
                AlertRule {
                    threshold: 1.0,
                    interval: 0.0,
                },
            )
            .unwrap_or(st.brand.vl);
        push_alert(
            alerts,
            player,
            "ClientBrand",
            vl,
            format!("brand={brand}"),
            false,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_data::blocks::BlockTable;
    use mc_proto::ProtocolVersion;
    use mc_world::chunk::{Dimension, World};
    use std::path::PathBuf;
    use std::sync::OnceLock;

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
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_block(x, 63, z, stone, b);
            }
        }
        w
    }

    fn move_ctx<'a>(
        world: &'a World,
        player: Uuid,
        from: [f64; 3],
        to: [f64; 3],
        now_nanos: u64,
    ) -> MoveContext<'a> {
        MoveContext {
            player,
            version: ProtocolVersion::LATEST,
            from,
            to,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            was_on_ground: true,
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
            now_nanos,
        }
    }

    #[test]
    fn noslow_and_phase_vl_decay_outside_their_trigger_branches() {
        let w = flat_world();
        let cfg = GuardConfig::enforcing();
        let mut st = PlayerCheckState::default();
        st.noslow.vl = 2.0;
        st.phase.vl = 2.0;
        let player = Uuid::from_u128(7);
        let mut alerts = Vec::new();
        let ctx = move_ctx(&w, player, [0.5, 64.0, 0.5], [0.5, 64.0, 0.5], 1_000_000_000);
        assert_eq!(check_movement(&cfg, &mut st, &ctx, &mut alerts), Verdict::Accept);
        assert!(
            (st.noslow.vl - (2.0 - cfg.noslow_decay)).abs() < 1.0e-12,
            "noslow vl {}",
            st.noslow.vl
        );
        assert!(
            (st.phase.vl - (2.0 - cfg.phase_decay)).abs() < 1.0e-12,
            "phase vl {}",
            st.phase.vl
        );

        // Flight skips the phase branch entirely; its VL must still decay.
        st.phase.vl = 2.0;
        st.noslow.vl = 2.0;
        let mut flying = move_ctx(&w, player, [0.5, 65.0, 0.5], [0.5, 65.0, 0.5], 1_050_000_000);
        flying.flying = true;
        assert_eq!(
            check_movement(&cfg, &mut st, &flying, &mut alerts),
            Verdict::Accept
        );
        assert!(
            (st.phase.vl - (2.0 - cfg.phase_decay)).abs() < 1.0e-12,
            "phase vl while flying {}",
            st.phase.vl
        );
        assert!(
            (st.noslow.vl - (2.0 - cfg.noslow_decay)).abs() < 1.0e-12,
            "noslow vl while flying {}",
            st.noslow.vl
        );
    }

    #[test]
    fn simulation_advantage_resets_when_setback_also_crosses_alert() {
        let w = flat_world();
        let cfg = GuardConfig::enforcing();
        let mut st = PlayerCheckState {
            simulation_advantage: cfg.simulation_max_advantage,
            simulation: CheckTracker {
                vl: cfg.simulation_alert.threshold,
                last_flag_nanos: 1_000_000_000,
                next_alert_vl: None,
            },
            ..Default::default()
        };
        let player = Uuid::from_u128(9);
        let mut alerts = Vec::new();
        let ctx = move_ctx(&w, player, [0.5, 64.0, 0.5], [1.5, 64.0, 0.5], 1_000_000_000);
        assert_eq!(check_movement(&cfg, &mut st, &ctx, &mut alerts), Verdict::Setback);
        assert_eq!(st.simulation_advantage, 0.0);
        assert!(alerts.iter().any(|a| a.check == "Simulation" && a.setback));
    }

    #[test]
    fn packet_time_drives_reach_and_brand_decay_off_movement_updates() {
        use meteus_sim::guard::Guard;

        let world = flat_world();
        let mut guard = crate::MeteusGuard::enforcing();
        let attacker = Uuid::from_u128(11);
        let target = Uuid::from_u128(12);
        let ctx = AttackContext {
            attacker,
            target,
            attacker_eye: [0.5, 64.0, 0.5],
            target_box: [5.0, 64.0, 0.5, 5.6, 65.8, 1.1],
            creative: false,
            reach_attribute: 3.0,
            world: &world,
            blocks: table(),
        };
        let start = 1_000_000_000_u64;
        guard.packet_time(attacker, start);
        assert!(!guard.attack(&ctx), "out-of-reach hit is cancelled");
        assert_eq!(guard.drain_alerts()[0].vl, 1.0);

        // A second out-of-reach hit before the expiry window accumulates VL.
        guard.packet_time(attacker, start + 1_000);
        assert!(!guard.attack(&ctx));
        assert_eq!(guard.drain_alerts()[0].vl, 2.0);

        // Once the packet clock passes vl_decay_nanos (no movement packet needed) the
        // tracker expires and the next flag starts from 1.0 again.
        guard.packet_time(attacker, start + guard.config().vl_decay_nanos + 1_000);
        assert!(!guard.attack(&ctx));
        assert_eq!(guard.drain_alerts()[0].vl, 1.0);

        guard.packet_time(attacker, start + guard.config().vl_decay_nanos + 2_000);
        guard.client_brand(attacker, "cheat-client");
        assert_eq!(guard.drain_alerts()[0].vl, 1.0);
        guard.packet_time(attacker, start + 2 * guard.config().vl_decay_nanos + 3_000);
        guard.client_brand(attacker, "other-client");
        assert_eq!(guard.drain_alerts()[0].vl, 1.0);
    }
}
