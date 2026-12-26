//! What each client has already received. The instance pings every player at the end of each
//! tick; the matching pong proves the client applied everything sent before that ping. Until
//! then both the old and the new server state are possible on the client.

use crate::scene::Cell;
use mc_data::blocks::BlockState;
use std::collections::VecDeque;

/// Tick pings kept for matching pongs (one minute).
const MAX_PINGS: usize = 1200;
/// Block changes kept; explosions and arena resets can produce many at once.
const MAX_CHANGES: usize = 4096;
/// Changes older than this many ticks no longer excuse anyone.
const CHANGE_TICKS: u64 = 100;
/// Distinct older world states tried for one move.
const MAX_WORLDS: usize = 8;
/// Positions kept per player for attack checks.
const TRACK_LEN: usize = 40;

struct BlockChange {
    tick: u64,
    cell: Cell,
    old: BlockState,
}

/// Per-instance history shared by all players.
#[derive(Default)]
pub struct Lag {
    /// (transaction id, send time) of recent tick pings; ids count down.
    pings: VecDeque<(i32, u64)>,
    /// Tick pings sent so far; the newest entry of `pings` is number `sent`.
    pub sent: u64,
    /// Newest transaction id sent to anyone (tick pings and velocity pings).
    pub last_id: Option<i32>,
    changes: VecDeque<BlockChange>,
}

impl Lag {
    pub fn ping_sent(&mut self, id: i32, now: u64) {
        self.sent += 1;
        self.last_id = Some(id);
        self.pings.push_back((id, now));
        if self.pings.len() > MAX_PINGS {
            self.pings.pop_front();
        }
        while self
            .changes
            .front()
            .is_some_and(|c| c.tick + CHANGE_TICKS < self.sent)
        {
            self.changes.pop_front();
        }
    }

    /// Number and send time of the newest tick ping covered by a reply to `id`.
    pub fn reached(&self, id: i32) -> Option<(u64, u64)> {
        let n = self.pings.partition_point(|(p, _)| *p >= id);
        let (_, time) = *self.pings.get(n.checked_sub(1)?)?;
        Some((self.sent - (self.pings.len() - n) as u64, time))
    }

    /// Send time of tick ping number `tick`, while it is still kept.
    pub fn sent_at(&self, tick: u64) -> Option<u64> {
        let back = self.sent.checked_sub(tick)? as usize;
        let i = self.pings.len().checked_sub(back + 1)?;
        Some(self.pings[i].1)
    }

    pub fn block_changed(&mut self, cell: Cell, old: BlockState) {
        if self.changes.len() >= MAX_CHANGES {
            self.changes.pop_front();
        }
        // Block updates go out at the end of the running tick, before its ping.
        self.changes.push_back(BlockChange {
            tick: self.sent + 1,
            cell,
            old,
        });
    }

    /// The worlds a client that confirmed tick `confirmed` may still have around `center`,
    /// newest first, each as the block states that differ from the current world.
    pub fn old_worlds(&self, confirmed: u64, center: Cell) -> Vec<Vec<(Cell, BlockState)>> {
        let mut out: Vec<Vec<(Cell, BlockState)>> = Vec::new();
        let mut world: Vec<(Cell, BlockState)> = Vec::new();
        let mut tick = 0;
        for c in self.changes.iter().rev() {
            if c.tick <= confirmed {
                break;
            }
            if (0..3).any(|k| (c.cell[k] - center[k]).abs() > 5) {
                continue;
            }
            if tick != 0 && c.tick != tick {
                out.push(world.clone());
                if out.len() == MAX_WORLDS {
                    // Skip to the oldest state.
                    out.pop();
                }
            }
            tick = c.tick;
            match world.iter_mut().find(|(p, _)| *p == c.cell) {
                Some(e) => e.1 = c.old,
                None => world.push((c.cell, c.old)),
            }
        }
        if !world.is_empty() {
            out.push(world);
        }
        out
    }

    /// Whether a change near `center` may not have reached the client yet.
    pub fn changed_near(&self, confirmed: u64, center: Cell, radius: i32) -> bool {
        self.changes
            .iter()
            .rev()
            .take_while(|c| c.tick > confirmed)
            .any(|c| (0..3).all(|k| (c.cell[k] - center[k]).abs() <= radius))
    }
}

/// Where a player stood at the end of recent ticks (what the others were told).
#[derive(Default)]
pub struct Track {
    points: VecDeque<(u64, [f64; 3], f64)>,
    /// How many of the newest points belong to the place after the last teleport.
    here: usize,
}

impl Track {
    pub fn record(&mut self, tick: u64, pos: [f64; 3], height: f64) {
        if let Some(last) = self.points.back_mut()
            && last.0 == tick
        {
            *last = (tick, pos, height);
            return;
        }
        if self.points.len() == TRACK_LEN {
            self.points.pop_front();
        }
        self.points.push_back((tick, pos, height));
        self.here = (self.here + 1).min(TRACK_LEN);
    }

    /// A teleport: attacks on the old place stop counting at once.
    pub fn restart(&mut self, tick: u64, pos: [f64; 3]) {
        let height = self.points.back().map_or(1.8, |p| p.2);
        self.record(tick, pos, height);
        self.here = 1;
    }

    pub fn last(&self) -> Option<([f64; 3], f64)> {
        self.points.back().map(|p| (p.1, p.2))
    }

    /// Positions another client that confirmed tick `confirmed` may be showing: it steps
    /// towards the last received position over 3 ticks, and as players are sent every 2 ticks
    /// it never quite arrives.
    pub fn seen_since(&self, confirmed: u64) -> impl Iterator<Item = ([f64; 3], f64)> + '_ {
        self.points
            .range(self.first_seen(confirmed, 12)..)
            .map(|p| (p.1, p.2))
    }

    /// [`Self::seen_since`] without the places a teleport ended.
    pub fn hittable_since(&self, confirmed: u64) -> impl Iterator<Item = ([f64; 3], f64)> + '_ {
        let first = self.first_seen(confirmed, 7).max(self.points.len() - self.here);
        self.points.range(first..).map(|p| (p.1, p.2))
    }

    fn first_seen(&self, confirmed: u64, ticks: u64) -> usize {
        let oldest = confirmed.saturating_sub(ticks);
        self.points.partition_point(|p| p.0 <= oldest).saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_cover_every_earlier_ping_and_old_worlds_follow_them() {
        let mut lag = Lag::default();
        for t in 0..5 {
            lag.ping_sent(-1 - 2 * t, 100 * t as u64);
        }
        assert_eq!(lag.reached(-1), Some((1, 0)));
        // A velocity ping between two tick pings covers the earlier tick only.
        assert_eq!(lag.reached(-4), Some((2, 100)));
        assert_eq!(lag.reached(-9), Some((5, 400)));
        assert_eq!(lag.reached(3), None);
        assert_eq!(lag.sent_at(4), Some(300));

        let (a, b) = (BlockState(1), BlockState(2));
        lag.block_changed([0, 64, 0], a);
        lag.ping_sent(-11, 500);
        lag.block_changed([0, 64, 0], b);
        lag.block_changed([100, 64, 0], a);
        // Unconfirmed: the last change undone, then both.
        assert_eq!(
            lag.old_worlds(5, [0, 64, 0]),
            vec![vec![([0, 64, 0], b)], vec![([0, 64, 0], a)]]
        );
        assert_eq!(lag.old_worlds(6, [0, 64, 0]), vec![vec![([0, 64, 0], b)]]);
        assert!(lag.old_worlds(7, [0, 64, 0]).is_empty());
        assert!(!lag.changed_near(5, [50, 64, 0], 4));
    }

    #[test]
    fn history_is_bounded() {
        let mut lag = Lag::default();
        for i in 0..20_000 {
            lag.block_changed([i, 0, 0], BlockState(1));
            if i % 4 == 0 {
                lag.ping_sent(-i - 1, i as u64);
            }
        }
        assert!(lag.changes.len() <= MAX_CHANGES && lag.pings.len() <= MAX_PINGS);
        for i in 0..200 {
            lag.ping_sent(-30_000 - i, 0);
        }
        assert!(lag.changes.is_empty(), "old changes expire");
        let mut track = Track::default();
        for t in 0..1000 {
            track.record(t, [t as f64, 0.0, 0.0], 1.8);
            track.record(t, [t as f64 + 0.5, 0.0, 0.0], 1.8);
        }
        assert_eq!(track.points.len(), TRACK_LEN);
        assert_eq!(track.seen_since(998).next().unwrap().0[0], 986.5);
        track.restart(1000, [0.0; 3]);
        assert_eq!(track.hittable_since(998).count(), 1);
        assert!(track.seen_since(998).count() > 1);
    }
}
