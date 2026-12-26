//! Scheduled block and fluid ticks (`LevelTicks`: per position and type at most one
//! pending tick, run in trigger-tick then scheduling order, 65536 per tick at most), and the
//! neighbour updates a block change causes (`Level.setBlock` with `UPDATE_ALL`), run from a
//! queue like `CollectingNeighborUpdater` so long chains do not recurse.

use super::Instance;
use super::fluids::FluidKind;
use mc_data::blocks::BlockState;
use mc_types::{BlockPos, ChunkPos};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// Paper/vanilla limit of scheduled ticks run per tick and type.
const MAX_TICKS: usize = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Scheduled {
    Fluid(FluidKind),
    /// `FireBlock.tick` (fire and soul fire).
    Fire,
    /// `ButtonBlock.tick`: unpower button after press.
    UnpowerButton,
    /// Brittle ice someone stepped on.
    Crack,
    /// `PointedDripstoneBlock.tick`: an icicle whose ceiling is gone falls.
    DropSpike,
}

impl Scheduled {
    fn is_fluid(self) -> bool {
        matches!(self, Scheduled::Fluid(_))
    }
}

#[derive(Default)]
pub(super) struct WorldTicks {
    blocks: BTreeMap<(u64, u64), (BlockPos, Scheduled)>,
    fluids: BTreeMap<(u64, u64), (BlockPos, Scheduled)>,
    pending: HashSet<(BlockPos, Scheduled)>,
    seq: u64,
    /// Block changes whose neighbours still have to react.
    updates: VecDeque<(BlockPos, BlockState, BlockState)>,
    updating: bool,
}

impl WorldTicks {
    /// Drops everything scheduled inside `chunks` (an arena was put back to its built state).
    pub(super) fn forget_chunks(&mut self, chunks: &HashSet<ChunkPos>) {
        let inside = |p: &BlockPos| chunks.contains(&ChunkPos::new(p.x >> 4, p.z >> 4));
        self.blocks.retain(|_, (p, _)| !inside(p));
        self.fluids.retain(|_, (p, _)| !inside(p));
        self.pending.retain(|(p, _)| !inside(p));
    }
}

#[cfg(test)]
impl WorldTicks {
    pub(super) fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.fluids.is_empty() && self.pending.is_empty() && self.updates.is_empty()
    }
}

impl Instance {
    /// `Level.scheduleTick` (ignored when this instance has no scheduled ticks or the
    /// same tick is already pending).
    pub(super) fn schedule(&mut self, p: BlockPos, what: Scheduled, delay: u64) {
        if !self.profile.scheduled_ticks || !self.physics_enabled {
            return;
        }
        let t = &mut self.world_ticks;
        if !t.pending.insert((p, what)) {
            return;
        }
        let key = (self.ticks + delay.max(1), t.seq);
        t.seq += 1;
        if what.is_fluid() {
            t.fluids.insert(key, (p, what));
        } else {
            t.blocks.insert(key, (p, what));
        }
    }

    fn due(&mut self, fluids: bool) -> Vec<(BlockPos, Scheduled)> {
        let now = self.ticks;
        let t = &mut self.world_ticks;
        let q = if fluids { &mut t.fluids } else { &mut t.blocks };
        let mut out = Vec::new();
        while out.len() < MAX_TICKS {
            let Some(entry) = q.first_entry() else { break };
            if entry.key().0 > now {
                break;
            }
            let (p, what) = entry.remove();
            t.pending.remove(&(p, what));
            out.push((p, what));
        }
        out
    }

    /// `ServerLevel.tick`: block ticks, then fluid ticks.
    pub(super) fn run_scheduled_ticks(&mut self) {
        if !self.profile.scheduled_ticks || !self.physics_enabled {
            return;
        }
        for (p, what) in self.due(false) {
            match what {
                Scheduled::Fire => self.tick_fire_block(p),
                Scheduled::Crack => self.crack_brittle_ice(p),
                Scheduled::DropSpike => self.drop_spike(p),
                Scheduled::UnpowerButton => {
                    let s = self.block_at(p);
                    if self.is_class(s, "ButtonBlock") {
                        let mut st = self.st(s);
                        if st.get("powered") == Some("true") {
                            st.set("powered", false);
                            if let Some(next) = self.resolve(&st) {
                                self.set_block(p, next);
                                let center = [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5];
                                self.play_sound(
                                    center,
                                    "minecraft:block.stone_button.click_off",
                                    4,
                                    0.3,
                                    0.5,
                                );
                            }
                        }
                    }
                }
                Scheduled::Fluid(_) => {}
            }
        }
        for (p, what) in self.due(true) {
            if let Scheduled::Fluid(k) = what {
                self.tick_fluid(p, k);
            }
        }
    }

    /// Queues the neighbour reactions to a block change and runs the queue unless it is
    /// already running further up the stack.
    pub(super) fn block_changed(&mut self, p: BlockPos, old: BlockState, new: BlockState) {
        self.world_ticks.updates.push_back((p, old, new));
        if self.world_ticks.updating {
            return;
        }
        self.world_ticks.updating = true;
        let mut budget = 1_000_000;
        while let Some((p, old, new)) = self.world_ticks.updates.pop_front() {
            budget -= 1;
            if budget == 0 {
                tracing::warn!("{}: neighbour update budget spent at {p:?}", self.name);
                self.world_ticks.updates.clear();
                break;
            }
            self.block_entity_removed(p, old, new);
            self.world_block_entity_removed(p, old, new);
            self.cushion_support_changed(p, new);
            if self.physics_enabled {
                self.fluid_neighbours(p, old, new);
                self.fire_neighbours(p);
                self.shape_neighbours(p);
            }
        }
        self.world_ticks.updating = false;
    }
}
