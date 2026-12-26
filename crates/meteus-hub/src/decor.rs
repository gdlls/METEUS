//! What makes the lobbies homely (`content/lobby/decor.json`): cushions to sit on, by map, and
//! particles of the season in the air around each player.

use crate::runtime::{SharedHub, now_ms};
use meteus_sim::hooks::{Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::instance::cosmetic::ParticleBurst;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const SEASON_TICKS: u64 = 20;
/// The calendar is read again this often.
const MONTH_TICKS: u64 = 1200;

#[derive(Clone, Debug, Deserialize)]
pub struct Decor {
    pub seasons: Vec<Season>,
    /// Groups of cushions by map name.
    pub cushions: HashMap<String, Vec<CushionGroup>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Season {
    /// Months (1-12) in Korea.
    pub months: Vec<u32>,
    pub particle: String,
    /// Particles a second in front of each player's eyes and around.
    pub count: i32,
}

/// Cushions around the middle of the block column at `x`, `z`, lying on the ground at `y`.
#[derive(Clone, Debug, Deserialize)]
pub struct CushionGroup {
    pub x: i32,
    pub y: f64,
    pub z: i32,
    pub colors: Vec<String>,
}

impl CushionGroup {
    /// West, north, east and south of the middle.
    pub fn spots(&self) -> impl Iterator<Item = ([f64; 3], &str)> {
        [(-1, 0), (0, -1), (1, 0), (0, 1)]
            .into_iter()
            .zip(&self.colors)
            .map(|((dx, dz), color)| {
                let at = |n: i32| f64::from(n) + 0.5;
                ([at(self.x + dx), self.y, at(self.z + dz)], color.as_str())
            })
    }
}

impl Decor {
    fn season(&self, month: u32) -> Option<&Season> {
        self.seasons.iter().find(|s| s.months.contains(&month))
    }
}

pub fn decor() -> Option<&'static Decor> {
    static DECOR: OnceLock<Option<Decor>> = OnceLock::new();
    DECOR
        .get_or_init(|| {
            let path = crate::progress::find_content_dir().join("lobby/decor.json");
            std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
                .map_err(|e| tracing::warn!("no lobby decoration, {}: {e}", path.display()))
                .ok()
        })
        .as_ref()
}

/// This instance is a lobby on `world`.
struct Decorated {
    month: u32,
}

/// Month in Korea of a Unix time.
fn month(ms: i64) -> u32 {
    let date = platform_ui::display::seoul_date_string(ms);
    date.split('.').nth(1).and_then(|m| m.parse().ok()).unwrap_or(1)
}

/// Lays the map's cushions and lets the season in; called once when a lobby starts.
pub fn furnish(inst: &mut Instance, world: &str) {
    let Some(d) = decor() else { return };
    for group in d.cushions.get(world).into_iter().flatten() {
        for (pos, color) in group.spots() {
            if inst.place_cushion(pos, color, true).is_none() {
                tracing::warn!("{world}: no room for the {color} cushion at {pos:?}");
            }
        }
    }
    inst.insert_resource(Decorated {
        month: month(now_ms()),
    });
}

fn on_tick(inst: &mut Instance) {
    let tick = inst.ticks();
    if !tick.is_multiple_of(SEASON_TICKS) {
        return;
    }
    let Some(state) = inst.resource_mut::<Decorated>() else {
        return;
    };
    if tick.is_multiple_of(MONTH_TICKS) {
        state.month = month(now_ms());
    }
    let month = state.month;
    let Some(season) = decor().and_then(|d| d.season(month)) else {
        return;
    };
    let mut viewers = inst.players();
    if let Some(hub) = inst.service::<SharedHub>() {
        let hub = hub.lock();
        viewers.retain(|&u| hub.profile(u).is_none_or(|p| p.settings.particles));
    }
    for u in viewers {
        let Some(p) = inst.position(u) else { continue };
        inst.particles_for(
            u,
            &ParticleBurst {
                name: &season.particle,
                color: 0,
                pos: [p[0], p[1] + 4.0, p[2]],
                offset: [6.0, 2.0, 6.0],
                speed: 0.0,
                count: season.count,
            },
        );
    }
}

pub(crate) fn install(r: &mut Registry) {
    r.hooks
        .tick
        .add(Priority::Monitor, false, |inst, _| on_tick(inst));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_change_at_midnight_in_korea() {
        for (ms, want) in [
            (0, 1),
            // 2026-02-28 and 2026-03-01, 00:00 in Seoul minus and plus a second.
            (1_772_290_799_000, 2),
            (1_772_290_801_000, 3),
            // 2024-02-29 12:00 UTC, 2026-12-31 16:00 UTC (already January).
            (1_709_208_000_000, 2),
            (1_798_732_800_000, 1),
        ] {
            assert_eq!(month(ms), want, "{ms}");
        }
    }

    #[test]
    fn every_month_has_a_season_every_client_can_show() {
        let d = decor().unwrap();
        for m in 1..=12 {
            assert_eq!(
                d.seasons.iter().filter(|s| s.months.contains(&m)).count(),
                1,
                "{m}"
            );
        }
        for s in &d.seasons {
            assert!((1..=30).contains(&s.count));
        }
    }
}
