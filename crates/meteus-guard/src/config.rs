//! GrimAC-aligned anticheat configuration (`deploy/templates/common/plugins/GrimAC/{config.yml,punishments.yml}`).

/// Enforcement mode for [`crate::MeteusGuard`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardMode {
    /// Emit alerts only; never set back movement or cancel melee hits.
    LogOnly,
    /// Emit alerts AND enforce setbacks / attack cancellations.
    Enforce,
}

/// Violation level alert schedule (Grim `punishments.yml` style).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertRule {
    /// Minimum VL before the first alert fires.
    pub threshold: f64,
    /// Additional VL interval between subsequent alerts (`<= 0.0` alerts once).
    pub interval: f64,
}

/// Complete configuration matching METEUS's GrimAC thresholds and ignored brands.
#[derive(Clone, Debug)]
pub struct GuardConfig {
    pub mode: GuardMode,

    // Simulation check
    pub simulation_setback_threshold: f64,
    pub simulation_immediate_setback: f64,
    pub simulation_decay: f64,
    pub simulation_max_advantage: f64,
    pub simulation_ceiling: f64,
    pub simulation_alert: AlertRule,

    // Knockback check
    pub knockback_threshold: f64,
    pub knockback_immediate_setback: f64,
    pub knockback_alert: AlertRule,

    // TimerA / NegativeTimer
    pub timer_drift_ns: i64,
    pub negative_timer_drift_ns: i64,
    pub timer_alert: AlertRule,

    // Reach + LOS
    pub reach_expand: f64,
    pub block_impossible_hits: bool,
    pub reach_alert: AlertRule,

    // Phase
    pub phase_setback_vl: f64,
    pub phase_decay: f64,
    pub phase_alert: AlertRule,

    // NoSlow
    pub noslow_threshold: f64,
    pub noslow_setback_vl: f64,
    pub noslow_decay: f64,
    pub noslow_alert: AlertRule,

    // GroundSpoof (claiming to stand in the air)
    pub ground_alert: AlertRule,

    // BadPackets
    pub badpackets_alert: AlertRule,
    pub max_packets_per_sec: usize,

    // VL expiry (default 300s)
    pub vl_decay_nanos: u64,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self::grim_defaults(GuardMode::LogOnly)
    }
}

impl GuardConfig {
    /// METEUS's tuned GrimAC configuration (`config.yml` + `punishments.yml`).
    pub fn grim_defaults(mode: GuardMode) -> Self {
        Self {
            mode,
            simulation_setback_threshold: 0.001,
            simulation_immediate_setback: 0.1,
            simulation_decay: 0.999,
            simulation_max_advantage: 1.0,
            simulation_ceiling: 4.0,
            simulation_alert: AlertRule {
                threshold: 100.0,
                interval: 40.0,
            },
            knockback_threshold: 0.001,
            knockback_immediate_setback: 0.1,
            knockback_alert: AlertRule {
                threshold: 5.0,
                interval: 5.0,
            },
            timer_drift_ns: 120_000_000,
            negative_timer_drift_ns: 1_200_000_000,
            timer_alert: AlertRule {
                threshold: 10.0,
                interval: 15.0,
            },
            reach_expand: 0.0005,
            block_impossible_hits: true,
            reach_alert: AlertRule {
                threshold: 1.0,
                interval: 1.0,
            },
            phase_setback_vl: 1.0,
            phase_decay: 0.005,
            phase_alert: AlertRule {
                threshold: 5.0,
                interval: 5.0,
            },
            noslow_threshold: 0.001,
            noslow_setback_vl: 5.0,
            noslow_decay: 0.05,
            noslow_alert: AlertRule {
                threshold: 5.0,
                interval: 5.0,
            },
            ground_alert: AlertRule {
                threshold: 3.0,
                interval: 5.0,
            },
            badpackets_alert: AlertRule {
                threshold: 20.0,
                interval: 20.0,
            },
            max_packets_per_sec: 100,
            vl_decay_nanos: 300_000_000_000,
        }
    }

    pub fn enforcing() -> Self {
        Self::grim_defaults(GuardMode::Enforce)
    }

    pub fn log_only() -> Self {
        Self::grim_defaults(GuardMode::LogOnly)
    }

    /// Mirrors `client-brand.ignored-clients` in GrimAC `config.yml`:
    /// `^vanilla$`, `^fabric$`, `^lunarclient:v\d+\.\d+\.\d+-[0-9a-f]{4}$`,
    /// `^Feather Fabric$`, `^labymod$`.
    pub fn is_ignored_brand(&self, brand: &str) -> bool {
        if matches!(brand, "vanilla" | "fabric" | "Feather Fabric" | "labymod") {
            return true;
        }
        is_lunar_brand(brand)
    }
}

fn is_lunar_brand(brand: &str) -> bool {
    let Some(rest) = brand.strip_prefix("lunarclient:v") else {
        return false;
    };
    let Some((ver, hash)) = rest.split_once('-') else {
        return false;
    };
    if hash.len() != 4 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return false;
    }
    let mut parts = ver.split('.');
    let (Some(a), Some(b), Some(c), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && !c.is_empty()
        && a.bytes().all(|x| x.is_ascii_digit())
        && b.bytes().all(|x| x.is_ascii_digit())
        && c.bytes().all(|x| x.is_ascii_digit())
}
