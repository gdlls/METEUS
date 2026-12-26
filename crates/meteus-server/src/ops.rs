//! Production lifecycle control: graceful drain, hot content reload, and always-on metrics.

use crate::content_check::{ContentReport, validate_content};
use meteus_runtime::InstanceStatsSnapshot;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DrainPhase {
    Open = 0,
    Draining = 1,
    Stopped = 2,
}

#[derive(Debug, Default)]
pub struct ServerControl {
    phase: AtomicU8,
}

impl ServerControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn phase(&self) -> DrainPhase {
        match self.phase.load(Ordering::Acquire) {
            1 => DrainPhase::Draining,
            2 => DrainPhase::Stopped,
            _ => DrainPhase::Open,
        }
    }

    pub fn begin_drain(&self) {
        // Stages only move forward (`Open -> Draining -> Stopped`): draining a stopped
        // server must not move it back to `Draining`.
        let _ = self.phase.compare_exchange(
            DrainPhase::Open as u8,
            DrainPhase::Draining as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    pub fn mark_stopped(&self) {
        self.phase.store(DrainPhase::Stopped as u8, Ordering::Release);
    }

    pub fn is_draining(&self) -> bool {
        self.phase.load(Ordering::Acquire) != DrainPhase::Open as u8
    }
}

pub fn metrics_summary(online: usize, stats: &[InstanceStatsSnapshot]) -> String {
    let instances = stats.len();
    let total_ticks: u64 = stats.iter().map(|s| s.ticks).sum();
    let max_avg_us = stats.iter().map(|s| s.avg_us).max().unwrap_or(0);
    let max_worst_us = stats.iter().map(|s| s.worst_us).max().unwrap_or(0);
    format!(
        "online={online} instances={instances} ticks={total_ticks} max_avg_mspt={:.3} max_worst_mspt={:.3}",
        max_avg_us as f64 / 1000.0,
        max_worst_us as f64 / 1000.0,
    )
}

pub fn reload_content(content_dir: &Path) -> Result<ContentReport, String> {
    let report = validate_content(content_dir);
    if !report.errors.is_empty() {
        return Err(report.errors.join("; "));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_phase_only_moves_forward() {
        let control = ServerControl::new();
        assert_eq!(control.phase(), DrainPhase::Open);
        assert!(!control.is_draining());

        control.begin_drain();
        control.begin_drain();
        assert_eq!(control.phase(), DrainPhase::Draining);
        assert!(control.is_draining());

        control.mark_stopped();
        assert_eq!(control.phase(), DrainPhase::Stopped);

        // A second drain request must not reopen a stopped server.
        control.begin_drain();
        assert_eq!(control.phase(), DrainPhase::Stopped);
        assert!(control.is_draining());

        // Stopping directly from `Open` skips `Draining` and still ends `Stopped`.
        let direct = ServerControl::new();
        direct.mark_stopped();
        direct.begin_drain();
        assert_eq!(direct.phase(), DrainPhase::Stopped);
        assert!(direct.is_draining());
    }
}
