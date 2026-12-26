//! Snapshot and exact restore of a block region (isolated arena cells).
use super::*;

/// The chunks around an arena as they were built. Holding it costs only the shared `Arc`s.
#[derive(Clone)]
pub struct RegionSnapshot {
    chunks: Vec<(ChunkPos, Option<Arc<mc_world::chunk::Chunk>>)>,
}

impl std::fmt::Debug for RegionSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RegionSnapshot({} chunks)", self.chunks.len())
    }
}

impl Instance {
    /// Captures every chunk column touching the block rectangle `min..=max` (`[x, z]`).
    pub fn snapshot_region(&self, min: [i32; 2], max: [i32; 2]) -> RegionSnapshot {
        let mut chunks = Vec::new();
        for x in min[0] >> 4..=max[0] >> 4 {
            for z in min[1] >> 4..=max[1] >> 4 {
                let cp = ChunkPos::new(x, z);
                chunks.push((cp, self.world.chunks.get(&cp).cloned()));
            }
        }
        RegionSnapshot { chunks }
    }

    /// Puts a region back exactly as captured, whatever changed it (fluids, fire, explosions,
    /// players), and drops its pending block and fluid ticks. Clients only get the blocks that
    /// differ. Returns how many did.
    pub fn restore_region(&mut self, snapshot: &RegionSnapshot) -> usize {
        let (min_y, air) = (self.world.dim.min_y(), BlockState::AIR);
        let mut changed = Vec::new();
        for (cp, base) in &snapshot.chunks {
            let Some(now) = self.world.chunks.get(cp) else {
                continue;
            };
            if base.as_ref().is_some_and(|b| Arc::ptr_eq(b, now)) {
                continue;
            }
            for (si, sec) in now.sections.iter().enumerate() {
                let old = base.as_ref().map(|b| &b.sections[si]);
                if old.is_some_and(|o| Arc::ptr_eq(o, sec)) {
                    continue;
                }
                for i in 0..4096usize {
                    let is = BlockState(sec.blocks.get(i));
                    let was = old.map_or(air, |o| BlockState(o.blocks.get(i)));
                    if is != was {
                        let pos = BlockPos::new(
                            (cp.x << 4) + (i & 15) as i32,
                            min_y + (si as i32) * 16 + (i >> 8) as i32,
                            (cp.z << 4) + (i >> 4 & 15) as i32,
                        );
                        changed.push((pos, is, was));
                    }
                }
            }
        }
        for &(pos, is, was) in &changed {
            // Closes open containers; anything it spills is an entity the arena clears.
            self.block_entity_removed(pos, is, was);
            self.world_block_entity_removed(pos, is, was);
            self.set_block_quiet(pos, was);
        }
        for (cp, base) in &snapshot.chunks {
            match base {
                Some(b) => self.world.chunks.insert(*cp, Arc::clone(b)),
                None => self.world.chunks.remove(cp),
            };
        }
        self.world_ticks
            .forget_chunks(&snapshot.chunks.iter().map(|(cp, _)| *cp).collect());
        changed.len()
    }
}
