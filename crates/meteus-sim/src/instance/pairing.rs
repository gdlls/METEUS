//! Which players track which (`ChunkMap.TrackedEntity.updatePlayer` for players).
//!
//! Every pair is decided every tick, but nearly all of them stay as they are. The decision is
//! made 64 targets at a time with bit sets, and only pairs that changed are looked at one by
//! one.

use super::changes::frame;
use super::*;
use meteus_net::{FrameRun, OutItem};
use std::ops::Range;

const PLAYER_RANGE: i32 = 128; // spigot entity-tracking-range.players

/// Target fields that do not depend on the viewer, reused between ticks.
#[derive(Default)]
pub(super) struct PairBuffers {
    x: Vec<f64>,
    z: Vec<f64>,
    /// Bit `t`: target `t` can be tracked at all (not hidden by death).
    trackable: Vec<u64>,
    /// Bit `t`: some viewers must not see target `t`.
    hidden: Vec<u64>,
    /// The chunks players stand in and, `words` each, who stands there.
    chunks: Vec<ChunkPos>,
    standing: Vec<u64>,
    /// Targets the current viewer should track.
    want: Vec<u64>,
    groups: Vec<Group>,
    /// Viewers with changes: slot, group, and where their part of `ranges` starts.
    viewers: Vec<(usize, usize, usize)>,
    ranges: Vec<Range<usize>>,
    items: Vec<OutItem>,
    scratch: Vec<u8>,
}

/// The packets that show and hide targets for one protocol and framing, encoded when the
/// first viewer needs them: a player who joins is shown to everyone at once, and a whole
/// arena to each of its players.
struct Group {
    version: ProtocolVersion,
    run: FrameRun,
    /// Per target slot (empty = not encoded yet).
    show: Vec<Range<usize>>,
    hide: Vec<Range<usize>>,
    used: bool,
}

impl PairBuffers {
    fn fill(&mut self, players: &[Player], words: usize) {
        self.x.clear();
        self.z.clear();
        self.chunks.clear();
        self.standing.clear();
        for set in [&mut self.trackable, &mut self.hidden, &mut self.want] {
            set.clear();
            set.resize(words, 0);
        }
        let mut last = usize::MAX;
        for (t, p) in players.iter().enumerate() {
            let (word, bit) = (t >> 6, 1u64 << (t & 63));
            self.x.push(p.pos[0]);
            self.z.push(p.pos[2]);
            if !(p.living.dead && p.living.death_ticks >= 20) {
                self.trackable[word] |= bit;
            }
            if !p.hidden_from.is_empty() {
                self.hidden[word] |= bit;
            }
            let chunk = ChunkPos::new((p.pos[0].floor() as i32) >> 4, (p.pos[2].floor() as i32) >> 4);
            if self.chunks.get(last) != Some(&chunk) {
                last = self.chunks.iter().position(|c| *c == chunk).unwrap_or_else(|| {
                    self.chunks.push(chunk);
                    self.standing.resize(self.standing.len() + words, 0);
                    self.chunks.len() - 1
                });
            }
            self.standing[last * words + word] |= bit;
        }
    }

    /// Fills `want` for the viewer in slot `vi`.
    fn decide(&mut self, vi: usize, viewer: &Player, players: &[Player], r2: f64) {
        let [vx, _, vz] = viewer.pos;
        let words = self.want.len();
        let mut any = false;
        for (w, (xs, zs)) in self.x.chunks(64).zip(self.z.chunks(64)).enumerate() {
            let mut near = 0u64;
            for (b, (x, z)) in xs.iter().zip(zs).enumerate() {
                let (dx, dz) = (vx - x, vz - z);
                near |= u64::from(dx * dx + dz * dz <= r2) << b;
            }
            if w == vi >> 6 {
                near &= !(1 << (vi & 63));
            }
            near &= self.trackable[w];
            let mut check = near & self.hidden[w];
            while check != 0 {
                let b = check.trailing_zeros();
                check &= check - 1;
                if players[w * 64 + b as usize].hidden_from.contains(&viewer.uuid()) {
                    near &= !(1 << b);
                }
            }
            any |= near != 0;
            self.want[w] = near;
        }
        if !any {
            return;
        }
        // Drop everyone in chunks this client has not been sent.
        for (c, chunk) in self.chunks.iter().enumerate() {
            let here = &self.standing[c * words..(c + 1) * words];
            if self.want.iter().zip(here).any(|(a, b)| a & b != 0) && !viewer.view.sent.contains(chunk) {
                for (a, b) in self.want.iter_mut().zip(here) {
                    *a &= !b;
                }
            }
        }
    }
}

impl Instance {
    /// Starts and stops tracking. Each viewer gets its packets in ascending target slot order.
    pub(super) fn pair_players(&mut self) {
        let words = self.players.len().div_ceil(64);
        let r = PLAYER_RANGE.min(self.view_distance * 16) as f64;
        let mut b = std::mem::take(&mut self.pairs);
        b.fill(&self.players, words);
        for vi in 0..self.players.len() {
            b.decide(vi, &self.players[vi], &self.players, r * r);
            let tracks = &self.players[vi].tracks;
            let tracked = |w: usize| tracks.words.get(w).copied().unwrap_or(0);
            if (0..words).any(|w| b.want[w] != tracked(w)) {
                self.pair_viewer(vi, &mut b);
            }
        }
        if !b.viewers.is_empty() {
            self.send_pairing(&mut b);
        }
        self.pairs = b;
    }

    /// Updates who `vi` tracks to `want` and notes the packets that say so.
    fn pair_viewer(&mut self, vi: usize, b: &mut PairBuffers) {
        let n = self.players.len();
        let carry = &self.players[vi].carry;
        let (version, format, uuid) = (carry.version, carry.tx.format(), carry.profile.id);
        let known = b
            .groups
            .iter()
            .position(|g| g.version == version && g.run.format() == format);
        let gi = known.unwrap_or_else(|| {
            b.groups.push(Group {
                version,
                run: FrameRun::new(format),
                show: Vec::new(),
                hide: Vec::new(),
                used: false,
            });
            b.groups.len() - 1
        });
        let g = &mut b.groups[gi];
        if !std::mem::replace(&mut g.used, true) {
            g.run.restart();
            for ranges in [&mut g.show, &mut g.hide] {
                ranges.clear();
                ranges.resize(n, 0..0);
            }
        }
        let first = b.ranges.len();
        b.viewers.push((vi, gi, first));
        for w in 0..b.want.len() {
            let tracked = self.players[vi].tracks.words.get(w).copied().unwrap_or(0);
            let mut changed = b.want[w] ^ tracked;
            while changed != 0 {
                let bit = changed.trailing_zeros();
                changed &= changed - 1;
                let t = w * 64 + bit as usize;
                let range = if tracked >> bit & 1 == 0 {
                    if g.show[t].is_empty() {
                        g.show[t] = self.encode_show(t, &mut g.run, version, &mut b.scratch);
                    }
                    self.players[t].seen_slots.insert(vi);
                    self.players[t].seen_by.insert(uuid);
                    self.players[vi].tracks.insert(t);
                    g.show[t].clone()
                } else {
                    if g.hide[t].is_empty() {
                        let from = g.run.position();
                        let gone = RemoveEntities(vec![self.players[t].carry.entity_id]);
                        frame(&mut g.run, &mut b.scratch, version, &gone);
                        g.hide[t] = from..g.run.position();
                    }
                    self.players[t].seen_slots.remove(vi);
                    self.players[t].seen_by.remove(&uuid);
                    self.players[vi].tracks.remove(t);
                    g.hide[t].clone()
                };
                match b.ranges[first..].last_mut() {
                    Some(last) if last.end == range.start => last.end = range.end,
                    _ => b.ranges.push(range),
                }
            }
        }
    }

    /// Spawn, metadata and equipment of player `t`.
    fn encode_show(
        &self,
        t: usize,
        run: &mut FrameRun,
        v: ProtocolVersion,
        scratch: &mut Vec<u8>,
    ) -> Range<usize> {
        let target = &self.players[t];
        let from = run.position();
        frame(run, scratch, v, &self.add_entity_for(target, v));
        if let Some(data) = Self::player_data(target, v) {
            frame(run, scratch, v, &data);
        }
        let equipment = SetEquipment {
            entity_id: target.carry.entity_id,
            slots: self.player_equipment_slots(target, v),
        };
        frame(run, scratch, v, &equipment);
        from..run.position()
    }

    fn send_pairing(&self, b: &mut PairBuffers) {
        let mut end = b.ranges.len();
        for (vi, gi, first) in b.viewers.drain(..).rev() {
            let bytes = b.groups[gi].run.bytes();
            let ranges = b.ranges[first..end].iter().cloned();
            b.items.extend(ranges.map(|r| OutItem::Frames(bytes.clone(), r)));
            self.players[vi].carry.tx.send_items(&mut b.items);
            end = first;
        }
        b.ranges.clear();
        for g in &mut b.groups {
            g.used = false;
        }
    }
}
