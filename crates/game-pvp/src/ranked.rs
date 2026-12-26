//! Ranked PvP: Glicko-2 rating calculator, 10-tier hierarchy (`UNRANKED` + `LT5..HT1`),
//! unified official kits (`SWORD`, `AXE`, `UHC`, `POT`), hysteresis (`TierPolicy`),
//! leaderboard seat allocation (`SeatTable`), daily 05:00 threshold calibration
//! (`TierCalibrator`), weighted `OverallRating`, `AntiAbuse`, and global `RankedQueue`.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use uuid::Uuid;

pub const DAY_MS: i64 = 86_400_000;
pub const DEFAULT_TOP_SHARE: [f64; 6] = [0.74, 0.35, 0.139, 0.043, 0.02, 0.015];
pub const DEFAULT_THRESHOLDS: [f64; 6] = [1420.0, 1540.0, 1630.0, 1720.0, 1790.0, 1830.0];

/// Glicko-2 (Glickman, 2013) pure math calculator.
pub struct Glicko2;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlickoRating {
    pub rating: f64,
    pub rd: f64,
    pub volatility: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlickoResult {
    pub opponent_rating: f64,
    pub opponent_rd: f64,
    pub score: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlickoParams {
    pub tau: f64,
    pub min_rd: f64,
    pub max_rd: f64,
    pub periods_per_day: f64,
}

impl Glicko2 {
    pub const SCALE: f64 = 173.7178;
    const CONVERGENCE: f64 = 1e-6;
    const MAX_ITERATIONS: usize = 100;

    pub fn current_rd(rd: f64, volatility: f64, elapsed_days: f64, p: &GlickoParams) -> f64 {
        let t = elapsed_days.max(0.0) * p.periods_per_day;
        let phi = rd / Self::SCALE;
        let grown = Self::SCALE * (phi * phi + volatility * volatility * t).sqrt();
        grown.max(rd).min(p.max_rd)
    }

    pub fn expected(rating: f64, opponent_rating: f64, opponent_rd: f64) -> f64 {
        let mu = (rating - 1500.0) / Self::SCALE;
        let mu_j = (opponent_rating - 1500.0) / Self::SCALE;
        Self::e(mu, mu_j, Self::g(opponent_rd / Self::SCALE))
    }

    pub fn update(
        self_r: GlickoRating,
        self_elapsed_days: f64,
        opponent_rating: f64,
        opponent_current_rd: f64,
        score: f64,
        multiplier: f64,
        p: &GlickoParams,
    ) -> GlickoRating {
        let periods = self_elapsed_days.max(0.0) * p.periods_per_day;
        Self::update_period(
            self_r,
            periods,
            &[GlickoResult {
                opponent_rating,
                opponent_rd: opponent_current_rd,
                score,
            }],
            multiplier,
            p,
        )
    }

    pub fn update_period(
        self_r: GlickoRating,
        periods: f64,
        results: &[GlickoResult],
        multiplier: f64,
        p: &GlickoParams,
    ) -> GlickoRating {
        let mu = (self_r.rating - 1500.0) / Self::SCALE;
        let phi = self_r.rd / Self::SCALE;
        let sigma = self_r.volatility;
        let max_phi = p.max_rd / Self::SCALE;
        let per = periods.max(0.0);

        if results.is_empty() {
            let grown = (phi * phi + sigma * sigma * per).sqrt().min(max_phi);
            return GlickoRating {
                rating: self_r.rating,
                rd: (grown * Self::SCALE).max(p.min_rd),
                volatility: sigma,
            };
        }

        let mut v_inv = 0.0;
        let mut delta_sum = 0.0;
        for r in results {
            let mu_j = (r.opponent_rating - 1500.0) / Self::SCALE;
            let g_j = Self::g(r.opponent_rd / Self::SCALE);
            let e_j = Self::e(mu, mu_j, g_j);
            v_inv += g_j * g_j * e_j * (1.0 - e_j);
            delta_sum += g_j * (r.score - e_j);
        }
        if v_inv <= 0.0 || !v_inv.is_finite() {
            let grown = (phi * phi + sigma * sigma * per).sqrt().min(max_phi);
            return GlickoRating {
                rating: self_r.rating,
                rd: (grown * Self::SCALE).max(p.min_rd).min(p.max_rd),
                volatility: sigma,
            };
        }
        let v = 1.0 / v_inv;
        let delta = v * delta_sum;

        let new_sigma = Self::new_volatility(phi, sigma, delta, v, p.tau);
        let phi_star = (phi * phi + per * new_sigma * new_sigma).sqrt().min(max_phi);
        let new_phi = 1.0 / (1.0 / (phi_star * phi_star) + 1.0 / v).sqrt();
        let new_mu = mu + multiplier * new_phi * new_phi * delta_sum;
        let new_rd = (new_phi * Self::SCALE).max(p.min_rd).min(p.max_rd);

        GlickoRating {
            rating: 1500.0 + new_mu * Self::SCALE,
            rd: new_rd,
            volatility: new_sigma,
        }
    }

    pub fn g(phi: f64) -> f64 {
        1.0 / (1.0 + 3.0 * phi * phi / (std::f64::consts::PI * std::f64::consts::PI)).sqrt()
    }

    pub fn e(mu: f64, mu_j: f64, g_j: f64) -> f64 {
        1.0 / (1.0 + (-g_j * (mu - mu_j)).exp())
    }

    fn new_volatility(phi: f64, sigma: f64, delta: f64, v: f64, tau: f64) -> f64 {
        if tau <= 0.0 || !sigma.is_finite() || sigma <= 0.0 || !v.is_finite() || !delta.is_finite() {
            return sigma;
        }
        let a = (sigma * sigma).ln();
        let phi2 = phi * phi;
        let d2 = delta * delta;
        let mut big_a = a;
        let mut big_b = if d2 > phi2 + v {
            (d2 - phi2 - v).ln()
        } else {
            let mut k = 1.0;
            while Self::f(a - k * tau, a, phi2, d2, v, tau) < 0.0 && (k as usize) < Self::MAX_ITERATIONS {
                k += 1.0;
            }
            a - k * tau
        };

        let mut fa = Self::f(big_a, a, phi2, d2, v, tau);
        let mut fb = Self::f(big_b, a, phi2, d2, v, tau);
        if !fa.is_finite() || !fb.is_finite() {
            return sigma;
        }
        let mut iters = 0;
        while (big_b - big_a).abs() > Self::CONVERGENCE && iters < Self::MAX_ITERATIONS {
            iters += 1;
            let denom = fb - fa;
            if denom == 0.0 || !denom.is_finite() {
                break;
            }
            let big_c = big_a + (big_a - big_b) * fa / denom;
            if !big_c.is_finite() {
                break;
            }
            let fc = Self::f(big_c, a, phi2, d2, v, tau);
            if !fc.is_finite() {
                break;
            }
            if fc * fb <= 0.0 {
                big_a = big_b;
                fa = fb;
            } else {
                fa /= 2.0;
            }
            big_b = big_c;
            fb = fc;
        }
        let res = (big_a / 2.0).exp();
        if res.is_finite() && res > 0.0 { res } else { sigma }
    }

    fn f(x: f64, a: f64, phi2: f64, d2: f64, v: f64, tau: f64) -> f64 {
        let ex = x.exp();
        let denom = phi2 + v + ex;
        ex * (d2 - phi2 - v - ex) / (2.0 * denom * denom) - (x - a) / (tau * tau)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Unranked,
    Lt5,
    Ht5,
    Lt4,
    Ht4,
    Lt3,
    Ht3,
    Lt2,
    Ht2,
    Lt1,
    Ht1,
}

impl Tier {
    pub const MAX_ABSOLUTE_INDEX: i32 = 6;
    pub const VERIFY_CAP_INDEX: i32 = 4;

    pub fn index(self) -> i32 {
        match self {
            Tier::Unranked => -1,
            Tier::Lt5 => 0,
            Tier::Ht5 => 1,
            Tier::Lt4 => 2,
            Tier::Ht4 => 3,
            Tier::Lt3 => 4,
            Tier::Ht3 => 5,
            Tier::Lt2 => 6,
            Tier::Ht2 => 7,
            Tier::Lt1 => 8,
            Tier::Ht1 => 9,
        }
    }

    pub fn is_seat(self) -> bool {
        self.index() > Self::MAX_ABSOLUTE_INDEX
    }

    pub fn is_ranked(self) -> bool {
        self.index() >= 0
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Tier::Unranked => "미배치",
            Tier::Lt5 => "LT5",
            Tier::Ht5 => "HT5",
            Tier::Lt4 => "LT4",
            Tier::Ht4 => "HT4",
            Tier::Lt3 => "LT3",
            Tier::Ht3 => "HT3",
            Tier::Lt2 => "LT2",
            Tier::Ht2 => "HT2",
            Tier::Lt1 => "LT1",
            Tier::Ht1 => "HT1",
        }
    }

    pub fn legacy_prefix(self) -> String {
        let (c, bold) = match self {
            Tier::Unranked => ("§7", false),
            Tier::Lt5 => ("§8", false),
            Tier::Ht5 => ("§7", false),
            Tier::Lt4 => ("§2", false),
            Tier::Ht4 => ("§a", false),
            Tier::Lt3 => ("§3", false),
            Tier::Ht3 => ("§b", false),
            Tier::Lt2 => ("§5", false),
            Tier::Ht2 => ("§d", true),
            Tier::Lt1 => ("§6", true),
            Tier::Ht1 => ("§c", true),
        };
        format!("{}{}[{}]", c, if bold { "§l" } else { "" }, self.short_name())
    }

    /// What the tier means (`Tier.tierTitle`).
    pub fn title(self) -> &'static str {
        match self {
            Tier::Unranked => "미배치",
            Tier::Lt5 => "입문",
            Tier::Ht5 => "PvP 할 줄 앎",
            Tier::Lt4 => "고인물 입문",
            Tier::Ht4 => "PvP ㅈㄴ 잘함",
            Tier::Lt3 => "고인물의 경지",
            Tier::Ht3 => "썩은물",
            Tier::Lt2 => "천외천",
            Tier::Ht2 => "천외천 중의 천외천",
            Tier::Lt1 => "정상급",
            Tier::Ht1 => "1위",
        }
    }

    /// Colour in menus and chat (`Tier.uiColor`); the darker [`Tier::legacy_prefix`] is for boards.
    pub fn ui_color(self) -> &'static str {
        match self {
            Tier::Unranked | Tier::Lt5 => "gray",
            Tier::Ht5 => "white",
            Tier::Lt4 | Tier::Ht4 => "green",
            Tier::Lt3 | Tier::Ht3 => "aqua",
            Tier::Lt2 | Tier::Ht2 => "light_purple",
            Tier::Lt1 => "gold",
            Tier::Ht1 => "red",
        }
    }

    /// `[HT3]` in MiniMessage.
    pub fn ui_prefix(self) -> String {
        let bright = matches!(
            self,
            Tier::Ht5 | Tier::Ht4 | Tier::Ht3 | Tier::Ht2 | Tier::Lt1 | Tier::Ht1
        );
        let (on, off) = if bright { ("<bold>", "</bold>") } else { ("", "") };
        format!("<{0}>{on}[{1}]{off}</{0}>", self.ui_color(), self.short_name())
    }

    pub fn all() -> impl DoubleEndedIterator<Item = Tier> {
        (0..=9).map(Tier::from_index)
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            0 => Tier::Lt5,
            1 => Tier::Ht5,
            2 => Tier::Lt4,
            3 => Tier::Ht4,
            4 => Tier::Lt3,
            5 => Tier::Ht3,
            6 => Tier::Lt2,
            7 => Tier::Ht2,
            8 => Tier::Lt1,
            9..=i32::MAX => Tier::Ht1,
            _ => Tier::Unranked,
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_uppercase().as_str() {
            "LT5" => Tier::Lt5,
            "HT5" => Tier::Ht5,
            "LT4" => Tier::Lt4,
            "HT4" => Tier::Ht4,
            "LT3" => Tier::Lt3,
            "HT3" => Tier::Ht3,
            "LT2" => Tier::Lt2,
            "HT2" => Tier::Ht2,
            "LT1" => Tier::Lt1,
            "HT1" => Tier::Ht1,
            _ => Tier::Unranked,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RankedConfig {
    /// Unified official ranked kits: `["SWORD", "AXE", "UHC", "POT"]`.
    pub official_kits: Vec<String>,
    pub initial_rating: f64,
    pub initial_rd: f64,
    pub new_kit_rd: f64,
    pub new_kit_prior_weight: f64,
    pub initial_volatility: f64,
    pub glicko: GlickoParams,
    pub margin_two_zero: f64,
    pub margin_two_one: f64,
    pub placement_matches: i32,
    pub high_tier_min_matches: i32,
    pub high_tier_max_rd: f64,
    pub target_top_share: [f64; 6],
    pub default_thresholds: [f64; 6],
    pub demotion_buffer: f64,
    pub retired_after_days: i32,
    pub active_days: i32,
    pub seats: SeatsConfig,
    pub calibration: CalibrationConfig,
    pub overall_weight_games_cap: i32,
    pub overall_thresholds: [f64; 6],
    pub overall_demotion_buffer: f64,
    pub matchmaking_radius: Vec<(i64, f64)>,
    pub rd_radius_factor: f64,
    pub anti_abuse: AntiAbuseConfig,
}

#[derive(Clone, Copy, Debug)]
pub struct SeatsConfig {
    pub min_population: usize,
    pub lt1_share: f64,
    pub lt1_max: usize,
    pub ht2_share: f64,
    pub ht2_max: usize,
    pub min_matches: i32,
    pub max_rd: f64,
    pub active_days: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct CalibrationConfig {
    pub enabled: bool,
    pub hour_kst: u8,
    pub minute_kst: u8,
    pub min_sample: usize,
    pub sample_max_rd: f64,
    pub sample_active_days: i32,
    pub smoothing: f64,
    pub max_daily_step: f64,
    pub min_band_width: f64,
}

#[derive(Clone, Debug)]
pub struct AntiAbuseConfig {
    pub pair_window_hours: i64,
    pub pair_multipliers: Vec<f64>,
    pub min_seconds_per_round: f64,
    pub no_damage_max_seconds: f64,
    pub dodge_lockout_seconds: Vec<i64>,
    pub dodge_window_minutes: i64,
}

impl AntiAbuseConfig {
    pub fn pair_multiplier(&self, previous_matches: usize) -> f64 {
        let idx = previous_matches.min(self.pair_multipliers.len().saturating_sub(1));
        self.pair_multipliers.get(idx).copied().unwrap_or(1.0)
    }
}

impl Default for RankedConfig {
    fn default() -> Self {
        Self {
            official_kits: vec!["SWORD".into(), "AXE".into(), "UHC".into(), "POT".into()],
            initial_rating: 1500.0,
            initial_rd: 350.0,
            new_kit_rd: 300.0,
            new_kit_prior_weight: 0.5,
            initial_volatility: 0.06,
            glicko: GlickoParams {
                tau: 0.5,
                min_rd: 65.0,
                max_rd: 350.0,
                periods_per_day: 1.0,
            },
            margin_two_zero: 1.10,
            margin_two_one: 0.90,
            placement_matches: 5,
            high_tier_min_matches: 15,
            high_tier_max_rd: 100.0,
            target_top_share: DEFAULT_TOP_SHARE,
            default_thresholds: DEFAULT_THRESHOLDS,
            demotion_buffer: 30.0,
            retired_after_days: 60,
            active_days: 30,
            seats: SeatsConfig {
                min_population: 20,
                lt1_share: 0.001,
                lt1_max: 3,
                ht2_share: 0.002,
                ht2_max: 10,
                min_matches: 15,
                max_rd: 100.0,
                active_days: 14,
            },
            calibration: CalibrationConfig {
                enabled: true,
                hour_kst: 5,
                minute_kst: 0,
                min_sample: 30,
                sample_max_rd: 110.0,
                sample_active_days: 30,
                smoothing: 0.25,
                max_daily_step: 15.0,
                min_band_width: 40.0,
            },
            overall_weight_games_cap: 50,
            overall_thresholds: DEFAULT_THRESHOLDS,
            overall_demotion_buffer: 30.0,
            matchmaking_radius: vec![(0, 100.0), (10, 175.0), (20, 275.0), (35, 400.0), (60, 600.0)],
            rd_radius_factor: 0.5,
            anti_abuse: AntiAbuseConfig {
                pair_window_hours: 24,
                pair_multipliers: vec![1.0, 1.0, 1.0, 0.5, 0.25, 0.0],
                min_seconds_per_round: 8.0,
                no_damage_max_seconds: 45.0,
                dodge_lockout_seconds: vec![60, 300, 900],
                dodge_window_minutes: 60,
            },
        }
    }
}

impl RankedConfig {
    pub fn is_official(&self, kit: &str) -> bool {
        let norm = normalize_kit(kit);
        self.official_kits.iter().any(|k| k == &norm)
    }

    pub fn matchmaking_radius_for(&self, wait_seconds: i64) -> f64 {
        let mut r = self.matchmaking_radius.first().map(|x| x.1).unwrap_or(100.0);
        for &(sec, rad) in &self.matchmaking_radius {
            if wait_seconds >= sec {
                r = rad;
            }
        }
        r
    }
}

/// Normalizes ranked kit keys: `DPOT`/`POTION` -> `POT`, `CRYSTAL` -> `VANILLA`, `NPOT` preserved.
pub fn normalize_kit(kit_id: &str) -> String {
    let trimmed = kit_id.trim();
    if trimmed.is_empty() {
        return "SWORD".to_owned();
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper == "DPOT" || upper == "POTION" {
        "POT".to_owned()
    } else if upper == "CRYSTAL" {
        "VANILLA".to_owned()
    } else {
        upper
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitRating {
    pub rating: f64,
    pub rd: f64,
    pub volatility: f64,
    pub wins: i32,
    pub losses: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub last_played_ms: i64,
    pub tier_state: i32,
    pub peak_tier: Tier,
    pub peak_rating: f64,
}

impl KitRating {
    pub fn initial(cfg: &RankedConfig) -> Self {
        Self {
            rating: cfg.initial_rating,
            rd: cfg.initial_rd,
            volatility: cfg.initial_volatility,
            wins: 0,
            losses: 0,
            streak: 0,
            best_streak: 0,
            last_played_ms: 0,
            tier_state: -1,
            peak_tier: Tier::Unranked,
            peak_rating: 0.0,
        }
    }

    pub fn games(&self) -> i32 {
        self.wins + self.losses
    }

    /// Days since the last match of this kit; 0 for a kit never played.
    pub fn elapsed_days(&self, now_ms: i64) -> f64 {
        if self.games() == 0 || self.last_played_ms <= 0 {
            return 0.0;
        }
        (now_ms - self.last_played_ms).max(0) as f64 / DAY_MS as f64
    }

    pub fn glicko(&self) -> GlickoRating {
        GlickoRating {
            rating: self.rating,
            rd: self.rd,
            volatility: self.volatility,
        }
    }

    pub fn after_match(&self, next: GlickoRating, won: bool, now_ms: i64) -> Self {
        let streak = if won {
            self.streak.max(0) + 1
        } else {
            self.streak.min(0) - 1
        };
        Self {
            rating: next.rating,
            rd: next.rd,
            volatility: next.volatility,
            wins: self.wins + i32::from(won),
            losses: self.losses + i32::from(!won),
            streak,
            best_streak: self.best_streak.max(streak),
            last_played_ms: now_ms,
            ..self.clone()
        }
    }

    fn raise_peak(&mut self, tier: Tier) {
        if tier.index() > self.peak_tier.index() {
            self.peak_tier = tier;
        }
        self.peak_rating = self.peak_rating.max(self.rating);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierStatus {
    Unplaced,
    Placed,
    Verifying,
    Seat,
    Retired,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TierInput {
    pub rating: f64,
    pub state: i32,
    pub placed: bool,
    pub placement_played: i32,
    pub placement_total: i32,
    pub verified: bool,
    pub verify_played: i32,
    pub verify_total: i32,
    pub last_active_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TierView {
    pub tier: Tier,
    pub status: TierStatus,
    pub rating: f64,
    pub state: i32,
    pub placement_played: i32,
    pub placement_total: i32,
    pub verify_played: i32,
    pub verify_total: i32,
    pub seat_rank: usize,
    pub next_threshold: f64,
    pub demotion_line: f64,
}

impl TierView {
    pub fn placed(&self) -> bool {
        self.status != TierStatus::Unplaced
    }

    pub fn retired(&self) -> bool {
        self.status == TierStatus::Retired
    }

    /// The label in MiniMessage.
    pub fn ui_label(&self) -> String {
        match self.status {
            TierStatus::Unplaced => {
                format!(
                    "<gray>[배치 {}/{}]</gray>",
                    self.placement_played, self.placement_total
                )
            }
            TierStatus::Retired => format!("<gray>[R{}]</gray>", self.tier.short_name()),
            _ => self.tier.ui_prefix(),
        }
    }

    pub fn ui_label_with_rating(&self) -> String {
        if self.placed() {
            format!("{} <white>{:.0}</white>", self.ui_label(), self.rating.round())
        } else {
            self.ui_label()
        }
    }

    /// The rating as players see it.
    pub fn display_rating(&self) -> i64 {
        self.rating.round() as i64
    }

    pub fn points_to_next(&self) -> Option<i64> {
        (!self.next_threshold.is_nan()).then(|| ((self.next_threshold - self.rating).ceil() as i64).max(0))
    }

    pub fn margin_to_demotion(&self) -> Option<i64> {
        (!self.demotion_line.is_nan()).then(|| ((self.rating - self.demotion_line).floor() as i64).max(0))
    }

    /// Progress to the next tier, `0..=1`.
    pub fn progress(&self) -> f64 {
        if !self.placed() {
            return f64::from(self.placement_played) / f64::from(self.placement_total.max(1));
        }
        let span = self.next_threshold - self.demotion_line;
        if span.is_nan() || span <= 0.0 {
            return 1.0;
        }
        ((self.rating - self.demotion_line) / span).clamp(0.0, 1.0)
    }

    /// `RankedNotifier.progressLine`.
    pub fn progress_line(&self) -> String {
        if !self.placed() {
            return format!("배치 {}/{}", self.placement_played, self.placement_total);
        }
        let mut parts = Vec::new();
        if self.status == TierStatus::Verifying {
            parts.push(format!(
                "고티어 검증 {}/{}판",
                self.verify_played, self.verify_total
            ));
        } else if self.status == TierStatus::Seat {
            parts.push(format!("좌석 #{}", self.seat_rank));
        } else if let Some(points) = self.points_to_next() {
            parts.push(format!("다음 티어까지 +{points}"));
        } else if self.tier == Tier::Lt2 {
            parts.push("상위 좌석(HT2+) 도전 가능".to_owned());
        }
        if let Some(margin) = self.margin_to_demotion() {
            parts.push(format!("강등선까지 {margin}"));
        }
        if self.retired() {
            parts.push("휴면: 다음 경기에서 해제".to_owned());
        }
        parts.join(" · ")
    }

    pub fn label(&self) -> String {
        match self.status {
            TierStatus::Unplaced => {
                format!("§7[배치 {}/{}]", self.placement_played, self.placement_total)
            }
            TierStatus::Retired => format!("§8[R{}]", self.tier.short_name()),
            _ => self.tier.legacy_prefix(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatCandidate {
    pub uuid: Uuid,
    pub rating: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatEntry {
    pub uuid: Uuid,
    pub rating: f64,
    pub tier: Tier,
    pub rank: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SeatTable {
    ordered: Vec<SeatEntry>,
    by_uuid: HashMap<Uuid, SeatEntry>,
    population: usize,
}

impl SeatTable {
    pub fn compute(
        eligible: &[SeatCandidate],
        population: usize,
        cfg: &SeatsConfig,
        previous: Option<&SeatTable>,
    ) -> Self {
        if eligible.is_empty() || population < cfg.min_population {
            return Self {
                ordered: Vec::new(),
                by_uuid: HashMap::new(),
                population,
            };
        }
        let mut sorted = eligible.to_vec();
        sorted.sort_by(|a, b| {
            b.rating
                .total_cmp(&a.rating)
                .then_with(|| {
                    let ra = previous
                        .and_then(|p| p.by_uuid.get(&a.uuid))
                        .map(|e| e.rank)
                        .unwrap_or(usize::MAX);
                    let rb = previous
                        .and_then(|p| p.by_uuid.get(&b.uuid))
                        .map(|e| e.rank)
                        .unwrap_or(usize::MAX);
                    ra.cmp(&rb)
                })
                .then_with(|| a.uuid.cmp(&b.uuid))
        });

        let lt1 = Self::seat_count(cfg.lt1_share, population, cfg.lt1_max);
        let ht2 = Self::seat_count(cfg.ht2_share, population, cfg.ht2_max);
        let mut ordered = Vec::with_capacity(sorted.len());
        let mut by_uuid = HashMap::with_capacity(sorted.len());
        for (i, c) in sorted.iter().enumerate() {
            let tier = if i == 0 {
                Tier::Ht1
            } else if i <= lt1 {
                Tier::Lt1
            } else if i <= lt1 + ht2 {
                Tier::Ht2
            } else {
                Tier::Lt2
            };
            let entry = SeatEntry {
                uuid: c.uuid,
                rating: c.rating,
                tier,
                rank: i + 1,
            };
            by_uuid.insert(c.uuid, entry);
            ordered.push(entry);
        }
        Self {
            ordered,
            by_uuid,
            population,
        }
    }

    pub fn seat_count(share: f64, population: usize, max: usize) -> usize {
        ((share * population as f64).round() as usize).clamp(1, max.max(1))
    }

    pub fn seat_of(&self, uuid: Uuid) -> Option<SeatEntry> {
        self.by_uuid.get(&uuid).copied().filter(|e| e.tier.is_seat())
    }

    pub fn holder_of(&self, tier: Tier) -> Option<Uuid> {
        self.ordered.iter().find(|e| e.tier == tier).map(|e| e.uuid)
    }

    pub fn ordered(&self) -> &[SeatEntry] {
        &self.ordered
    }

    pub fn population(&self) -> usize {
        self.population
    }
}

pub struct TierPolicy;

impl TierPolicy {
    pub fn resolve_state(prev_state: i32, rating: f64, thresholds: &[f64; 6], buffer: f64) -> i32 {
        if prev_state < 0 {
            let mut idx = 0;
            for &t in thresholds {
                if rating >= t {
                    idx += 1;
                }
            }
            return idx.min(Tier::MAX_ABSOLUTE_INDEX);
        }
        let mut state = prev_state.min(Tier::MAX_ABSOLUTE_INDEX);
        while state < Tier::MAX_ABSOLUTE_INDEX && rating >= thresholds[state as usize] {
            state += 1;
        }
        while state > 0 && rating < thresholds[(state - 1) as usize] - buffer {
            state -= 1;
        }
        state
    }

    pub fn view(
        input: &TierInput,
        thresholds: &[f64; 6],
        buffer: f64,
        retired_after_days: i32,
        seat: Option<SeatEntry>,
        now_ms: i64,
    ) -> TierView {
        if !input.placed {
            return TierView {
                tier: Tier::Unranked,
                status: TierStatus::Unplaced,
                rating: input.rating,
                state: -1,
                placement_played: input.placement_played,
                placement_total: input.placement_total,
                verify_played: input.verify_played,
                verify_total: input.verify_total,
                seat_rank: 0,
                next_threshold: f64::NAN,
                demotion_line: f64::NAN,
            };
        }

        let state = Self::resolve_state(input.state, input.rating, thresholds, buffer);
        let capped = !input.verified && state > Tier::VERIFY_CAP_INDEX;
        let shown = if capped { Tier::VERIFY_CAP_INDEX } else { state };
        let mut tier = Tier::from_index(shown);
        let mut status = if capped {
            TierStatus::Verifying
        } else {
            TierStatus::Placed
        };
        let retired = now_ms - input.last_active_ms > retired_after_days as i64 * DAY_MS;
        let mut seat_rank = 0;

        if retired {
            status = TierStatus::Retired;
        } else if let Some(se) = seat
            && se.tier.is_seat()
            && !capped
            && state == Tier::MAX_ABSOLUTE_INDEX
        {
            tier = se.tier;
            seat_rank = se.rank;
            status = TierStatus::Seat;
        }

        let next_threshold = if status != TierStatus::Seat && !capped && shown < Tier::MAX_ABSOLUTE_INDEX {
            thresholds[shown as usize]
        } else {
            f64::NAN
        };
        let demotion_line = if shown > 0 {
            thresholds[(shown - 1) as usize] - buffer
        } else {
            f64::NAN
        };

        TierView {
            tier,
            status,
            rating: input.rating,
            state,
            placement_played: input.placement_played,
            placement_total: input.placement_total,
            verify_played: input.verify_played,
            verify_total: input.verify_total,
            seat_rank,
            next_threshold,
            demotion_line,
        }
    }

    pub fn kit_input(kr: &KitRating, cfg: &RankedConfig) -> TierInput {
        let games = kr.games();
        let verified = games >= cfg.high_tier_min_matches && kr.rd <= cfg.high_tier_max_rd;
        TierInput {
            rating: kr.rating,
            state: kr.tier_state,
            placed: games >= cfg.placement_matches,
            placement_played: games.min(cfg.placement_matches),
            placement_total: cfg.placement_matches,
            verified,
            verify_played: games.min(cfg.high_tier_min_matches),
            verify_total: cfg.high_tier_min_matches,
            last_active_ms: kr.last_played_ms,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalibrationSource {
    Kit,
    Pooled,
    Kept,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalibrationResult {
    pub thresholds: [f64; 6],
    pub source: CalibrationSource,
    pub sample_size: usize,
}

pub struct TierCalibrator;

impl TierCalibrator {
    pub fn quantile(sorted: &[f64], q: f64) -> f64 {
        let pos = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
        let lo = pos.floor() as usize;
        let hi = (lo + 1).min(sorted.len() - 1);
        let frac = pos - lo as f64;
        sorted[lo] * (1.0 - frac) + sorted[hi] * frac
    }

    pub fn targets(sample: &[f64], top_share: &[f64; 6]) -> [f64; 6] {
        let mut sorted = sample.to_vec();
        sorted.sort_by(f64::total_cmp);
        let mut out = [0.0; 6];
        for i in 0..6 {
            out[i] = Self::quantile(&sorted, 1.0 - top_share[i]);
        }
        out
    }

    pub fn step(
        current: &[f64; 6],
        target: &[f64; 6],
        smoothing: f64,
        max_step: f64,
        min_band: f64,
    ) -> [f64; 6] {
        let mut next = [0.0; 6];
        for i in 0..6 {
            let delta = (smoothing * (target[i] - current[i])).clamp(-max_step, max_step);
            next[i] = current[i] + delta;
        }
        Self::enforce_bands(&next, min_band)
    }

    pub fn enforce_bands(values: &[f64; 6], min_band: f64) -> [f64; 6] {
        let mut out = *values;
        for i in 1..6 {
            if out[i] < out[i - 1] + min_band {
                out[i] = out[i - 1] + min_band;
            }
        }
        out
    }

    pub fn calibrate(
        current: &[f64; 6],
        own_sample: &[f64],
        pooled_sample: &[f64],
        cal: &CalibrationConfig,
        top_share: &[f64; 6],
    ) -> CalibrationResult {
        let base = Self::enforce_bands(current, cal.min_band_width);
        if own_sample.len() >= cal.min_sample {
            let target = Self::targets(own_sample, top_share);
            return CalibrationResult {
                thresholds: Self::step(
                    &base,
                    &target,
                    cal.smoothing,
                    cal.max_daily_step,
                    cal.min_band_width,
                ),
                source: CalibrationSource::Kit,
                sample_size: own_sample.len(),
            };
        }
        if pooled_sample.len() >= cal.min_sample {
            let target = Self::targets(pooled_sample, top_share);
            return CalibrationResult {
                thresholds: Self::step(
                    &base,
                    &target,
                    cal.smoothing,
                    cal.max_daily_step,
                    cal.min_band_width,
                ),
                source: CalibrationSource::Pooled,
                sample_size: pooled_sample.len(),
            };
        }
        CalibrationResult {
            thresholds: *current,
            source: CalibrationSource::Kept,
            sample_size: own_sample.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverallResult {
    pub rating: f64,
    pub placed: bool,
    pub verified: bool,
    pub official_games: i32,
    pub placement_played: i32,
    pub verify_played: i32,
    pub last_active_ms: i64,
    pub kits_counted: usize,
}

pub struct OverallRating;

impl OverallRating {
    pub fn compute(kits: &HashMap<String, KitRating>, cfg: &RankedConfig, now_ms: i64) -> OverallResult {
        let retired_ms = cfg.retired_after_days as i64 * DAY_MS;
        let cap = cfg.overall_weight_games_cap as f64;
        let mut active_sum = 0.0;
        let mut active_weight = 0.0;
        let mut all_sum = 0.0;
        let mut all_weight = 0.0;
        let mut placed = false;
        let mut verified = false;
        let mut official_games = 0;
        let mut max_games = 0;
        let mut max_active_games = 0;
        let mut counted = 0;
        let mut last_active_ms = 0i64;

        for (kit_id, kr) in kits {
            if !cfg.is_official(kit_id) {
                continue;
            }
            let games = kr.games();
            official_games += games;
            max_games = max_games.max(games);
            if games < cfg.placement_matches {
                continue;
            }
            placed = true;
            last_active_ms = last_active_ms.max(kr.last_played_ms);
            let w = (games as f64).min(cap);
            all_sum += w * kr.rating;
            all_weight += w;
            if now_ms - kr.last_played_ms > retired_ms {
                continue;
            }
            active_sum += w * kr.rating;
            active_weight += w;
            counted += 1;
            max_active_games = max_active_games.max(games);
            if games >= cfg.high_tier_min_matches && kr.rd <= cfg.high_tier_max_rd {
                verified = true;
            }
        }

        let rating = if active_weight > 0.0 {
            active_sum / active_weight
        } else if all_weight > 0.0 {
            all_sum / all_weight
        } else {
            cfg.initial_rating
        };
        let verify_basis = if counted > 0 { max_active_games } else { max_games };
        OverallResult {
            rating,
            placed,
            verified,
            official_games,
            placement_played: max_games.min(cfg.placement_matches),
            verify_played: verify_basis.min(cfg.high_tier_min_matches),
            last_active_ms,
            kits_counted: counted,
        }
    }

    pub fn input(r: &OverallResult, state: i32, cfg: &RankedConfig) -> TierInput {
        TierInput {
            rating: r.rating,
            state,
            placed: r.placed,
            placement_played: r.placement_played,
            placement_total: cfg.placement_matches,
            verified: r.verified,
            verify_played: r.verify_played,
            verify_total: cfg.high_tier_min_matches,
            last_active_ms: r.last_active_ms,
        }
    }
}

/// Overall tier state and peak of one player, kept across restarts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverallState {
    pub state: i32,
    pub peak_tier: Tier,
    pub peak_rating: f64,
}

impl Default for OverallState {
    fn default() -> Self {
        Self {
            state: -1,
            peak_tier: Tier::Unranked,
            peak_rating: 0.0,
        }
    }
}

/// Pair repeat dampening, abnormal short/no-damage filter, and dodge lockout tracker.
#[derive(Default)]
pub struct AntiAbuseTracker {
    last_opponent: HashMap<Uuid, Uuid>,
    pair_history: HashMap<(Uuid, Uuid), VecDeque<i64>>,
    dodge_history: HashMap<Uuid, VecDeque<i64>>,
}

impl AntiAbuseTracker {
    pub fn record_and_multiplier(&mut self, a: Uuid, b: Uuid, now_ms: i64, cfg: &AntiAbuseConfig) -> f64 {
        let key = if a <= b { (a, b) } else { (b, a) };
        let window_ms = cfg.pair_window_hours * 3_600_000;
        let q = self.pair_history.entry(key).or_default();
        while q.front().is_some_and(|&t| now_ms - t > window_ms) {
            q.pop_front();
        }
        let prior = q.len();
        q.push_back(now_ms);
        self.last_opponent.insert(a, b);
        self.last_opponent.insert(b, a);
        cfg.pair_multiplier(prior)
    }

    /// Puts back a match of the current pair window after a restart.
    pub fn restore_pair(&mut self, a: Uuid, b: Uuid, at_ms: i64) {
        let key = if a <= b { (a, b) } else { (b, a) };
        self.pair_history.entry(key).or_default().push_back(at_ms);
    }

    /// A match nobody fought: no hits at all inside the no-damage window, or over sooner than
    /// the rounds can take without a hit for each. Kits decided by a fall (`ultra_short`) are only
    /// suspicious without any hit. `total_hits: None` means the session is unavailable.
    pub fn is_abnormal_match(
        ultra_short: bool,
        duration_secs: f64,
        rounds: i32,
        total_hits: Option<i32>,
        cfg: &AntiAbuseConfig,
    ) -> bool {
        let rounds = rounds.max(1);
        if ultra_short {
            return total_hits == Some(0) && duration_secs < cfg.min_seconds_per_round;
        }
        let no_combat = total_hits == Some(0) && duration_secs < cfg.no_damage_max_seconds;
        let too_fast = duration_secs < cfg.min_seconds_per_round * f64::from(rounds)
            && total_hits.is_none_or(|hits| hits < rounds);
        no_combat || too_fast
    }

    pub fn last_opponent(&self, player: Uuid) -> Option<Uuid> {
        self.last_opponent.get(&player).copied()
    }

    pub fn record_dodge(&mut self, player: Uuid, now_ms: i64, cfg: &AntiAbuseConfig) -> i64 {
        let window_ms = cfg.dodge_window_minutes * 60_000;
        let q = self.dodge_history.entry(player).or_default();
        while q.front().is_some_and(|&t| now_ms - t > window_ms) {
            q.pop_front();
        }
        q.push_back(now_ms);
        let idx = (q.len().saturating_sub(1)).min(cfg.dodge_lockout_seconds.len().saturating_sub(1));
        cfg.dodge_lockout_seconds.get(idx).copied().unwrap_or(60)
    }
}

#[derive(Clone, Debug)]
pub struct QueueTicket {
    pub player: Uuid,
    pub kit: String,
    pub rating: f64,
    pub rd: f64,
    pub joined_at_ms: i64,
}

impl QueueTicket {
    pub fn waited_seconds(&self, now_ms: i64) -> i64 {
        ((now_ms - self.joined_at_ms) / 1000).max(0)
    }

    /// The rating difference this player accepts by now.
    pub fn search_radius(&self, now_ms: i64, cfg: &RankedConfig) -> f64 {
        cfg.matchmaking_radius_for(self.waited_seconds(now_ms)) + self.rd * cfg.rd_radius_factor
    }
}

/// A fresh opponent is waited for this long when others are in the queue.
const REMATCH_WAIT_SECONDS: i64 = 15;

#[derive(Default)]
pub struct RankedQueue {
    entries: Vec<QueueTicket>,
}

impl RankedQueue {
    pub fn enqueue(&mut self, ticket: QueueTicket) -> bool {
        let kit = normalize_kit(&ticket.kit);
        if self.entries.iter().any(|e| e.player == ticket.player) {
            return false;
        }
        self.entries.push(QueueTicket { kit, ..ticket });
        true
    }

    pub fn remove(&mut self, player: Uuid) -> bool {
        let len = self.entries.len();
        self.entries.retain(|e| e.player != player);
        self.entries.len() != len
    }

    pub fn retain(&mut self, keep: impl Fn(Uuid) -> bool) {
        self.entries.retain(|e| keep(e.player));
    }

    pub fn contains(&self, p: Uuid) -> bool {
        self.entries.iter().any(|t| t.player == p)
    }
    pub fn tickets(&self) -> &[QueueTicket] {
        &self.entries
    }

    pub fn ticket(&self, p: Uuid) -> Option<&QueueTicket> {
        self.entries.iter().find(|t| t.player == p)
    }

    pub fn waiting(&self, kit: &str) -> usize {
        let kit = normalize_kit(kit);
        self.entries.iter().filter(|t| t.kit == kit).count()
    }

    pub fn pop_match(&mut self, now_ms: i64, cfg: &RankedConfig) -> Option<(QueueTicket, QueueTicket)> {
        self.pop_allowed(now_ms, cfg, |_, _| true, |_, _| false)
    }

    /// The closest pair of one kit inside the wider of both search radii. `rematch` pairs, who
    /// have just played each other, wait a little when somebody else is in the queue.
    pub fn pop_allowed(
        &mut self,
        now_ms: i64,
        cfg: &RankedConfig,
        allows: impl Fn(Uuid, Uuid) -> bool,
        rematch: impl Fn(Uuid, Uuid) -> bool,
    ) -> Option<(QueueTicket, QueueTicket)> {
        let mut best: Option<(f64, usize, usize)> = None;
        for (i, a) in self.entries.iter().enumerate() {
            for (j, b) in self.entries.iter().enumerate().skip(i + 1) {
                if a.kit != b.kit || !allows(a.player, b.player) {
                    continue;
                }
                let diff = (a.rating - b.rating).abs();
                if diff > a.search_radius(now_ms, cfg).max(b.search_radius(now_ms, cfg))
                    || best.is_some_and(|(least, ..)| diff >= least)
                {
                    continue;
                }
                let waited = a.waited_seconds(now_ms).min(b.waited_seconds(now_ms));
                if self.entries.len() > 2 && waited < REMATCH_WAIT_SECONDS && rematch(a.player, b.player) {
                    continue;
                }
                best = Some((diff, i, j));
            }
        }
        let (_, i, j) = best?;
        let b = self.entries.remove(j);
        let a = self.entries.remove(i);
        Some((a, b))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Threshold scopes beside the kits: all official kits together, and the overall rating.
pub const SCOPE_POOLED: &str = "POOLED";
pub const SCOPE_OVERALL: &str = "OVERALL";
/// The same scope announces a new first place at most this often.
const SEAT_BROADCAST_COOLDOWN_MS: i64 = 5 * 60_000;

/// Why a match did not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frozen {
    /// The same two players met too often.
    PairLimit,
    /// Nobody fought.
    Abnormal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchSide {
    pub before: KitRating,
    pub after: KitRating,
    pub view_before: TierView,
    pub view: TierView,
}

impl MatchSide {
    pub fn ranked_up(&self) -> bool {
        self.view_before.placed() && self.view.tier.index() > self.view_before.tier.index()
    }

    pub fn ranked_down(&self) -> bool {
        self.view_before.placed() && self.view.tier.index() < self.view_before.tier.index()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchOutcome {
    pub winner: MatchSide,
    pub loser: MatchSide,
    pub frozen: Option<Frozen>,
}

/// One row of a rating board.
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderRow {
    pub uuid: Uuid,
    pub view: TierView,
    pub wins: i32,
    pub losses: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Distribution {
    pub thresholds: [f64; 6],
    pub counts: HashMap<Tier, usize>,
    pub total: usize,
}

/// Complete ranked state for the network/instance.
pub struct RankedService {
    pub config: RankedConfig,
    pub profiles: HashMap<Uuid, HashMap<String, KitRating>>,
    /// Per kit, [`SCOPE_POOLED`] and [`SCOPE_OVERALL`].
    pub thresholds: HashMap<String, [f64; 6]>,
    pub seats: HashMap<String, SeatTable>,
    pub overall: HashMap<Uuid, OverallState>,
    pub overall_seats: SeatTable,
    pub anti_abuse: AntiAbuseTracker,
    pub queue: RankedQueue,
    seat_broadcast_at: HashMap<String, i64>,
}

impl Default for RankedService {
    fn default() -> Self {
        Self::new(RankedConfig::default())
    }
}

impl RankedService {
    pub fn new(config: RankedConfig) -> Self {
        Self {
            config,
            profiles: HashMap::new(),
            thresholds: HashMap::new(),
            seats: HashMap::new(),
            overall: HashMap::new(),
            overall_seats: SeatTable::default(),
            anti_abuse: AntiAbuseTracker::default(),
            queue: RankedQueue::default(),
            seat_broadcast_at: HashMap::new(),
        }
    }

    /// The player's rating in a kit; a kit never played starts from the other kits.
    pub fn kit_rating(&self, player: Uuid, kit_id: &str) -> KitRating {
        let kit = normalize_kit(kit_id);
        let kits = self.profiles.get(&player);
        kits.and_then(|m| m.get(&kit))
            .cloned()
            .unwrap_or_else(|| self.prior(kits))
    }

    fn prior(&self, kits: Option<&HashMap<String, KitRating>>) -> KitRating {
        let cfg = &self.config;
        let (mut sum, mut weight) = (0.0, 0.0);
        for k in kits.into_iter().flat_map(HashMap::values) {
            if k.games() >= cfg.placement_matches {
                let w = f64::from(k.games().min(cfg.overall_weight_games_cap));
                sum += w * k.rating;
                weight += w;
            }
        }
        let mut fresh = KitRating::initial(cfg);
        if weight > 0.0 {
            fresh.rating += cfg.new_kit_prior_weight * (sum / weight - cfg.initial_rating);
            fresh.rd = cfg.new_kit_rd;
        }
        fresh.peak_rating = fresh.rating;
        fresh
    }

    /// Wins and losses over all kits.
    pub fn record(&self, player: Uuid) -> (i32, i32) {
        let kits = self.profiles.get(&player).into_iter().flat_map(HashMap::values);
        kits.fold((0, 0), |(w, l), k| (w + k.wins, l + k.losses))
    }

    /// Rating and present uncertainty for the matchmaker.
    pub fn matchmaking_rating(&self, player: Uuid, kit: &str, now_ms: i64) -> (f64, f64) {
        let k = self.kit_rating(player, kit);
        (k.rating, self.rd_now(&k, now_ms))
    }

    fn rd_now(&self, k: &KitRating, now_ms: i64) -> f64 {
        Glicko2::current_rd(k.rd, k.volatility, k.elapsed_days(now_ms), &self.config.glicko)
    }

    pub fn thresholds_for(&self, kit_id: &str) -> [f64; 6] {
        self.thresholds
            .get(&normalize_kit(kit_id))
            .or_else(|| self.thresholds.get(SCOPE_POOLED))
            .copied()
            .unwrap_or(self.config.default_thresholds)
    }

    pub fn overall_thresholds(&self) -> [f64; 6] {
        self.thresholds
            .get(SCOPE_OVERALL)
            .copied()
            .unwrap_or(self.config.overall_thresholds)
    }

    pub fn view_of(&self, player: Uuid, kit: &str, rating: &KitRating, now_ms: i64) -> TierView {
        let kit = normalize_kit(kit);
        TierPolicy::view(
            &TierPolicy::kit_input(rating, &self.config),
            &self.thresholds_for(&kit),
            self.config.demotion_buffer,
            self.config.retired_after_days,
            self.seats.get(&kit).and_then(|s| s.seat_of(player)),
            now_ms,
        )
    }

    pub fn kit_view(&self, player: Uuid, kit: &str, now_ms: i64) -> TierView {
        self.view_of(player, kit, &self.kit_rating(player, kit), now_ms)
    }

    pub fn overall_rating(&self, player: Uuid, now_ms: i64) -> OverallResult {
        match self.profiles.get(&player) {
            Some(kits) => OverallRating::compute(kits, &self.config, now_ms),
            None => OverallRating::compute(&HashMap::new(), &self.config, now_ms),
        }
    }

    pub fn overall_view(&self, player: Uuid, now_ms: i64) -> TierView {
        let state = self.overall.get(&player).map_or(-1, |s| s.state);
        TierPolicy::view(
            &OverallRating::input(&self.overall_rating(player, now_ms), state, &self.config),
            &self.overall_thresholds(),
            self.config.overall_demotion_buffer,
            self.config.retired_after_days,
            self.overall_seats.seat_of(player),
            now_ms,
        )
    }

    /// Follows a changed kit rating; returns whether the overall state or peak changed.
    pub fn update_overall(&mut self, player: Uuid, now_ms: i64) -> bool {
        let rating = self.overall_rating(player, now_ms);
        let old = self.overall.get(&player).copied().unwrap_or_default();
        let mut next = old;
        if rating.placed {
            next.state = TierPolicy::resolve_state(
                old.state,
                rating.rating,
                &self.overall_thresholds(),
                self.config.overall_demotion_buffer,
            );
            self.overall.insert(player, next);
            let view = self.overall_view(player, now_ms);
            if view.placed() && !view.retired() {
                if view.tier.index() > next.peak_tier.index() {
                    next.peak_tier = view.tier;
                }
                next.peak_rating = next.peak_rating.max(rating.rating);
            }
        } else {
            next.state = -1;
        }
        self.overall.insert(player, next);
        next != old
    }

    pub fn record_match(
        &mut self,
        winner: Uuid,
        loser: Uuid,
        kit_id: &str,
        winner_rounds: i32,
        loser_rounds: i32,
        now_ms: i64,
    ) -> (KitRating, KitRating) {
        let out = self.record_match_with(
            winner,
            loser,
            kit_id,
            [winner_rounds, loser_rounds],
            now_ms,
            false,
        );
        (out.winner.after, out.loser.after)
    }

    /// Rates a finished match. A frozen one, of an abnormal course or between a pair that met too
    /// often, changes neither side's rating nor record, though it counts for the pair limit.
    pub fn record_match_with(
        &mut self,
        winner: Uuid,
        loser: Uuid,
        kit_id: &str,
        [winner_rounds, loser_rounds]: [i32; 2],
        now_ms: i64,
        abnormal: bool,
    ) -> MatchOutcome {
        let kit = normalize_kit(kit_id);
        let pair = self
            .anti_abuse
            .record_and_multiplier(winner, loser, now_ms, &self.config.anti_abuse);
        let margin = match (winner_rounds, loser_rounds) {
            (2.., 0) => self.config.margin_two_zero,
            (2.., _) => self.config.margin_two_one,
            _ => 1.0,
        };
        let frozen = if pair <= 0.0 {
            Some(Frozen::PairLimit)
        } else {
            abnormal.then_some(Frozen::Abnormal)
        };
        let before = [winner, loser].map(|p| self.kit_rating(p, &kit));
        let rd = [0, 1].map(|i| self.rd_now(&before[i], now_ms));
        let sides = [(winner, 0usize), (loser, 1)].map(|(player, i)| {
            let (me, other) = (&before[i], &before[1 - i]);
            let view_before = self.view_of(player, &kit, me, now_ms);
            if frozen.is_some() {
                return MatchSide {
                    before: me.clone(),
                    after: me.clone(),
                    view: view_before.clone(),
                    view_before,
                };
            }
            let won = i == 0;
            let next = Glicko2::update(
                me.glicko(),
                me.elapsed_days(now_ms),
                other.rating,
                rd[1 - i],
                if won { 1.0 } else { 0.0 },
                margin * pair,
                &self.config.glicko,
            );
            let mut after = me.after_match(next, won, now_ms);
            self.finalize(&kit, &mut after);
            let view = self.view_of(player, &kit, &after, now_ms);
            if view.placed() {
                after.raise_peak(view.tier);
            }
            MatchSide {
                before: me.clone(),
                after,
                view_before,
                view,
            }
        });
        if frozen.is_none() {
            for (player, side) in [winner, loser].into_iter().zip(&sides) {
                self.profiles
                    .entry(player)
                    .or_default()
                    .insert(kit.clone(), side.after.clone());
                self.update_overall(player, now_ms);
            }
            self.recompute_seats(&kit, now_ms);
            self.recompute_overall_seats(now_ms);
        }
        let [winner, loser] = sides;
        MatchOutcome {
            winner,
            loser,
            frozen,
        }
    }

    /// The tier state of a rating that has just changed; none before the placement is over.
    fn finalize(&self, kit: &str, k: &mut KitRating) {
        k.tier_state = if k.games() < self.config.placement_matches {
            -1
        } else {
            TierPolicy::resolve_state(
                k.tier_state,
                k.rating,
                &self.thresholds_for(kit),
                self.config.demotion_buffer,
            )
        };
    }

    pub fn recompute_seats(&mut self, kit_id: &str, now_ms: i64) {
        let kit = normalize_kit(kit_id);
        let active_ms = self.config.active_days as i64 * DAY_MS;
        let seat_active_ms = self.config.seats.active_days as i64 * DAY_MS;
        let thresholds = self.thresholds_for(&kit);
        let mut population = 0usize;
        let mut eligible = Vec::new();
        for (&uuid, map) in &self.profiles {
            let Some(kr) = map.get(&kit) else {
                continue;
            };
            let input = TierPolicy::kit_input(kr, &self.config);
            if !input.placed {
                continue;
            }
            let idle_ms = now_ms - kr.last_played_ms;
            if idle_ms <= active_ms {
                population += 1;
            }
            if !input.verified
                || idle_ms > seat_active_ms
                || kr.games() < self.config.seats.min_matches
                || kr.rd > self.config.seats.max_rd
            {
                continue;
            }
            let state =
                TierPolicy::resolve_state(kr.tier_state, kr.rating, &thresholds, self.config.demotion_buffer);
            if state == Tier::MAX_ABSOLUTE_INDEX {
                eligible.push(SeatCandidate {
                    uuid,
                    rating: kr.rating,
                });
            }
        }
        let prev = self.seats.get(&kit);
        let table = SeatTable::compute(&eligible, population, &self.config.seats, prev);
        self.seats.insert(kit, table);
    }

    pub fn recompute_overall_seats(&mut self, now_ms: i64) {
        let cfg = &self.config;
        let thresholds = self.overall_thresholds();
        let active_ms = i64::from(cfg.active_days) * DAY_MS;
        let seat_ms = i64::from(cfg.seats.active_days) * DAY_MS;
        let mut population = 0;
        let mut eligible = Vec::new();
        for (&uuid, kits) in &self.profiles {
            let r = OverallRating::compute(kits, cfg, now_ms);
            if !r.placed {
                continue;
            }
            let idle = now_ms - r.last_active_ms;
            population += usize::from(idle <= active_ms);
            if !r.verified || idle > seat_ms || r.official_games < cfg.seats.min_matches {
                continue;
            }
            let state = self.overall.get(&uuid).map_or(-1, |s| s.state);
            let state = TierPolicy::resolve_state(state, r.rating, &thresholds, cfg.overall_demotion_buffer);
            if state == Tier::MAX_ABSOLUTE_INDEX {
                eligible.push(SeatCandidate {
                    uuid,
                    rating: r.rating,
                });
            }
        }
        self.overall_seats = SeatTable::compute(&eligible, population, &cfg.seats, Some(&self.overall_seats));
    }

    /// Everyone's place follows the passing of time too: idle players lose their seats.
    pub fn refresh_seats(&mut self, now_ms: i64) {
        for kit in self.known_kits() {
            self.recompute_seats(&kit, now_ms);
        }
        self.recompute_overall_seats(now_ms);
    }

    /// First places by scope, to tell a change with [`Self::new_holders`].
    pub fn holders(&self) -> HashMap<String, Uuid> {
        let overall = std::iter::once((SCOPE_OVERALL.to_owned(), &self.overall_seats));
        self.seats
            .iter()
            .map(|(kit, table)| (kit.clone(), table))
            .chain(overall)
            .filter_map(|(scope, table)| Some((scope, table.holder_of(Tier::Ht1)?)))
            .collect()
    }

    /// Scopes with another first place than `before`, at most one per scope and five minutes.
    pub fn new_holders(&mut self, before: &HashMap<String, Uuid>, now_ms: i64) -> Vec<(String, Uuid)> {
        let mut out: Vec<_> = self
            .holders()
            .into_iter()
            .filter(|(scope, holder)| before.get(scope) != Some(holder))
            .collect();
        out.sort();
        out.retain(|(scope, _)| {
            let quiet = self
                .seat_broadcast_at
                .get(scope)
                .is_none_or(|at| now_ms - at >= SEAT_BROADCAST_COOLDOWN_MS);
            if quiet {
                self.seat_broadcast_at.insert(scope.clone(), now_ms);
            }
            quiet
        });
        out
    }

    /// Official kits, then every other kit somebody has a rating in.
    fn known_kits(&self) -> Vec<String> {
        let mut kits = self.config.official_kits.clone();
        let mut others: Vec<_> = self
            .profiles
            .values()
            .flat_map(HashMap::keys)
            .filter(|k| !kits.contains(k))
            .cloned()
            .collect();
        others.sort();
        others.dedup();
        kits.append(&mut others);
        kits
    }

    /// The best active players of a kit: rating, then wins.
    pub fn top_kit(&self, kit: &str, limit: usize, now_ms: i64) -> Vec<LeaderRow> {
        let kit = normalize_kit(kit);
        let rows = self.profiles.iter().filter_map(|(&uuid, kits)| {
            let k = kits.get(&kit)?;
            Some(LeaderRow {
                uuid,
                view: self.view_of(uuid, &kit, k, now_ms),
                wins: k.wins,
                losses: k.losses,
            })
        });
        Self::top(rows, limit)
    }

    /// The best active players over the official kits.
    pub fn top_overall(&self, limit: usize, now_ms: i64) -> Vec<LeaderRow> {
        let rows = self.profiles.iter().map(|(&uuid, kits)| {
            let official = || {
                kits.iter()
                    .filter(|(kit, _)| self.config.is_official(kit))
                    .map(|(_, k)| k)
            };
            LeaderRow {
                uuid,
                view: self.overall_view(uuid, now_ms),
                wins: official().map(|k| k.wins).sum(),
                losses: official().map(|k| k.losses).sum(),
            }
        });
        Self::top(rows, limit)
    }

    fn top(rows: impl Iterator<Item = LeaderRow>, limit: usize) -> Vec<LeaderRow> {
        let mut rows: Vec<_> = rows.filter(|r| r.view.placed() && !r.view.retired()).collect();
        rows.sort_by(|a, b| {
            (b.view.rating.total_cmp(&a.view.rating))
                .then(b.wins.cmp(&a.wins))
                .then(a.uuid.cmp(&b.uuid))
        });
        rows.truncate(limit);
        rows
    }

    /// Players per tier among the active ones; `None` is the overall rating.
    pub fn distribution(&self, kit: Option<&str>, now_ms: i64) -> Distribution {
        let since = now_ms - i64::from(self.config.active_days) * DAY_MS;
        let mut counts = HashMap::new();
        let mut total = 0;
        for (&uuid, kits) in &self.profiles {
            let (view, last) = match kit.map(normalize_kit) {
                Some(kit) => match kits.get(&kit) {
                    Some(k) => (self.view_of(uuid, &kit, k, now_ms), k.last_played_ms),
                    None => continue,
                },
                None => (
                    self.overall_view(uuid, now_ms),
                    self.overall_rating(uuid, now_ms).last_active_ms,
                ),
            };
            if view.placed() && !view.retired() && last >= since {
                *counts.entry(view.tier).or_default() += 1;
                total += 1;
            }
        }
        Distribution {
            thresholds: kit.map_or_else(|| self.overall_thresholds(), |kit| self.thresholds_for(kit)),
            counts,
            total,
        }
    }

    /// `/랭크 setrating`: the tier starts over from the new rating.
    pub fn admin_set(
        &mut self,
        player: Uuid,
        kit: &str,
        rating: f64,
        rd: Option<f64>,
        now_ms: i64,
    ) -> KitRating {
        let kit = normalize_kit(kit);
        let mut k = self.kit_rating(player, &kit);
        k.rating = if rating.is_finite() {
            rating.clamp(0.0, 4000.0)
        } else {
            self.config.initial_rating
        };
        if let Some(rd) = rd.filter(|rd| rd.is_finite()) {
            k.rd = rd.clamp(self.config.glicko.min_rd, self.config.glicko.max_rd);
        }
        k.tier_state = -1;
        self.finalize(&kit, &mut k);
        let view = self.view_of(player, &kit, &k, now_ms);
        if view.placed() {
            k.raise_peak(view.tier);
        }
        self.profiles
            .entry(player)
            .or_default()
            .insert(kit.clone(), k.clone());
        self.update_overall(player, now_ms);
        self.recompute_seats(&kit, now_ms);
        self.recompute_overall_seats(now_ms);
        k
    }

    /// `/랭크 reset`: forgets one kit, or everything.
    pub fn admin_reset(&mut self, player: Uuid, kit: Option<&str>, now_ms: i64) {
        match kit.map(normalize_kit) {
            Some(kit) => {
                if let Some(kits) = self.profiles.get_mut(&player) {
                    kits.remove(&kit);
                }
                self.update_overall(player, now_ms);
            }
            None => {
                self.profiles.remove(&player);
                self.overall.remove(&player);
            }
        }
        self.refresh_seats(now_ms);
    }

    /// Whether the daily threshold calibration is enabled. Callers must not consume the daily
    /// slot while it is disabled, otherwise enabling it later would skip that day entirely.
    pub fn calibration_enabled(&self) -> bool {
        self.config.calibration.enabled
    }

    pub fn run_daily_calibration(&mut self, now_ms: i64) -> HashMap<String, CalibrationResult> {
        if !self.config.calibration.enabled {
            return HashMap::new();
        }
        let cal = self.config.calibration;
        let shares = self.config.target_top_share;
        let active_ms = i64::from(cal.sample_active_days) * DAY_MS;
        let placement = self.config.placement_matches;
        let sampled = |k: &KitRating| {
            k.games() >= placement && k.rd <= cal.sample_max_rd && now_ms - k.last_played_ms <= active_ms
        };
        let mut pooled = Vec::new();
        let mut own: HashMap<String, Vec<f64>> = HashMap::new();
        let mut overall = Vec::new();
        for kits in self.profiles.values() {
            let mut established = false;
            for (kit, k) in kits.iter().filter(|(_, k)| sampled(k)) {
                own.entry(kit.clone()).or_default().push(k.rating);
                if self.config.is_official(kit) {
                    pooled.push(k.rating);
                    established = true;
                }
            }
            if established {
                overall.push(OverallRating::compute(kits, &self.config, now_ms).rating);
            }
        }

        let mut results = HashMap::new();
        let old = self.thresholds.clone();
        let old_pooled = old
            .get(SCOPE_POOLED)
            .copied()
            .unwrap_or(self.config.default_thresholds);
        let old_overall = old
            .get(SCOPE_OVERALL)
            .copied()
            .unwrap_or(self.config.overall_thresholds);
        for (scope, current, sample) in [
            (SCOPE_POOLED, &old_pooled, &pooled),
            (SCOPE_OVERALL, &old_overall, &overall),
        ] {
            let result = TierCalibrator::calibrate(current, sample, &[], &cal, &shares);
            self.thresholds.insert(scope.to_owned(), result.thresholds);
            results.insert(scope.to_owned(), result);
        }
        for kit in self.known_kits() {
            let sample = own.get(&kit).map_or(&[][..], Vec::as_slice);
            // A kit has a line of its own once its own sample was large enough.
            let current = old.get(&kit);
            let pool = if current.is_some() { &pooled[..] } else { &[] };
            let result =
                TierCalibrator::calibrate(current.unwrap_or(&old_pooled), sample, pool, &cal, &shares);
            if current.is_some() || result.source == CalibrationSource::Kit {
                self.thresholds.insert(kit.clone(), result.thresholds);
            }
            results.insert(kit, result);
        }

        let mut profiles = std::mem::take(&mut self.profiles);
        for (kit, k) in profiles.values_mut().flatten() {
            if k.games() >= placement {
                self.finalize(kit, k);
            }
        }
        let players: Vec<Uuid> = profiles.keys().copied().collect();
        self.profiles = profiles;
        for player in players {
            self.update_overall(player, now_ms);
        }
        self.refresh_seats(now_ms);
        results
    }
}
