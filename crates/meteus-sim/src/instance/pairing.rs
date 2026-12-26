//! Which players track which (`ChunkMap.TrackedEntity.updatePlayer` for players).
//!
//! Every pair is decided every tick, but nearly all of them stay as they are. The decision is
//! made 64 targets at a time with bit sets, and only pairs that changed are looked at one by
//! one.

use super::*;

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
    /// The packets that show a target (spawn, metadata, equipment), encoded once per
    /// protocol while a tick pairs: a player who joins is shown to everyone at once.
    shown: FastMap<usize, [VersionBodies; 3]>,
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
            for w in 0..words {
                let tracked = self.players[vi].tracks.words.get(w).copied().unwrap_or(0);
                let mut changed = b.want[w] ^ tracked;
                while changed != 0 {
                    let bit = changed.trailing_zeros();
                    changed &= changed - 1;
                    let t = w * 64 + bit as usize;
                    if tracked >> bit & 1 == 0 {
                        self.start_tracking(vi, t, b.shown.entry(t).or_default());
                    } else {
                        self.stop_tracking(vi, t);
                    }
                }
            }
        }
        if !b.shown.is_empty() {
            b.shown = FastMap::default();
        }
        self.pairs = b;
    }

    fn start_tracking(&mut self, vi: usize, t: usize, shown: &mut [VersionBodies; 3]) {
        let (viewer, target) = (&self.players[vi], &self.players[t]);
        let v = viewer.carry.version;
        let [add, data, equipment] = shown;
        let bodies = [
            add.get_with(v, || self.add_entity_for(target, v)),
            Self::player_data(target, v).and_then(|d| data.get_with(v, || d)),
            equipment.get_with(v, || SetEquipment {
                entity_id: target.carry.entity_id,
                slots: self.player_equipment_slots(target, v),
            }),
        ];
        for body in bodies.into_iter().flatten() {
            viewer.carry.tx.send_body_shared(body);
        }
        let uuid = viewer.uuid();
        self.players[t].seen_slots.insert(vi);
        self.players[t].seen_by.insert(uuid);
        self.players[vi].tracks.insert(t);
    }

    fn stop_tracking(&mut self, vi: usize, t: usize) {
        let viewer = &self.players[vi];
        viewer.send(&RemoveEntities(vec![self.players[t].carry.entity_id]));
        let uuid = viewer.uuid();
        self.players[t].seen_slots.remove(vi);
        self.players[t].seen_by.remove(&uuid);
        self.players[vi].tracks.remove(t);
    }
}
