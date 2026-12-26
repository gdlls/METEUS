//! Chunk random ticks used by the UHC profile: lava ignition, leaf decay, grass and ice.

use super::Instance;
use mc_data::blocks::{BlockState, BlockTable};
use mc_types::{BlockPos, ChunkPos};
use std::collections::HashSet;

impl Instance {
    fn brightness(&self, pos: BlockPos) -> u8 {
        self.globals.daylight.brightness(
            self.day_time(),
            self.world.sky_light(pos.x, pos.y, pos.z),
            self.world.block_light(pos.x, pos.y, pos.z),
        )
    }

    fn grass_can_live(&self, state: BlockState, pos: BlockPos) -> bool {
        let above = self.block_at(BlockPos::new(pos.x, pos.y + 1, pos.z));
        grass_survives_cover(
            &self.maps.blocks,
            above,
            self.maps.light_block_into(state, above, 1),
        )
    }

    fn random_tick_lava(&mut self, pos: BlockPos) {
        if !self.profile.rules.fire_spread {
            return;
        }
        let passes = self.rng.next_int(3);
        if passes > 0 {
            let mut at = pos;
            for _ in 0..passes {
                at = BlockPos::new(
                    at.x + self.rng.next_int(3) - 1,
                    at.y + 1,
                    at.z + self.rng.next_int(3) - 1,
                );
                if self.world.chunk(ChunkPos::new(at.x >> 4, at.z >> 4)).is_none() {
                    return;
                }
                let state = self.block_at(at);
                if self.maps.blocks.info(state).is_air {
                    let flammable = super::fluids::SIDES.iter().any(|d| {
                        self.maps
                            .blocks
                            .info(self.block_at(BlockPos::new(at.x + d[0], at.y + d[1], at.z + d[2])))
                            .ignited_by_lava
                    });
                    if flammable && let Some(fire) = self.fire_state_at(at, 0) {
                        self.set_block(at, fire);
                        return;
                    }
                } else if self.maps.blocks.info(state).blocks_motion {
                    return;
                }
            }
        } else {
            for _ in 0..3 {
                let at = BlockPos::new(
                    pos.x + self.rng.next_int(3) - 1,
                    pos.y,
                    pos.z + self.rng.next_int(3) - 1,
                );
                if self.world.chunk(ChunkPos::new(at.x >> 4, at.z >> 4)).is_none() {
                    return;
                }
                let above = BlockPos::new(at.x, at.y + 1, at.z);
                if self.maps.blocks.info(self.block_at(above)).is_air
                    && self.maps.blocks.info(self.block_at(at)).ignited_by_lava
                    && let Some(fire) = self.fire_state_at(above, 0)
                {
                    self.set_block(above, fire);
                }
            }
        }
    }

    fn random_tick_at(&mut self, pos: BlockPos) {
        let state = self.block_at(pos);
        let info = self.maps.blocks.info(state);
        if info.fluid.is_some_and(|fluid| fluid.lava) {
            // ASP/Paper 1.21.11 always fixes MC-224294: no duplicate fluid tick.
            self.random_tick_lava(pos);
            return;
        }
        if !info.random_ticks {
            return;
        }
        let name = self.maps.blocks.block_of(state).name.clone();
        if self.is_class(state, "LeavesBlock") {
            let st = self.st(state);
            if st.get("persistent") == Some("false") && st.get("distance") == Some("7") {
                // LeavesBlock drops resources then calls removeBlock, without the
                // player's break sound/particles; a waterlogged leaf leaves its water.
                for item in self.block_drops(pos, state, None, false, None) {
                    self.pop_resource(pos, item);
                }
                self.set_block(pos, self.legacy_block(self.fluid_of(state)));
            }
            return;
        }
        if name == "minecraft:grass_block" {
            if !self.grass_can_live(state, pos) {
                if let Some(dirt) = self.maps.blocks.state("minecraft:dirt", &[]) {
                    self.set_block(pos, dirt);
                }
                return;
            }
            if self.brightness(BlockPos::new(pos.x, pos.y + 1, pos.z)) < 9 {
                return;
            }
            for _ in 0..4 {
                let q = BlockPos::new(
                    pos.x + self.rng.next_int(3) - 1,
                    pos.y + self.rng.next_int(5) - 3,
                    pos.z + self.rng.next_int(3) - 1,
                );
                if self.maps.blocks.block_of(self.block_at(q)).name == "minecraft:dirt"
                    && self.grass_can_live(state, q)
                    && !self
                        .maps
                        .blocks
                        .info(self.block_at(BlockPos::new(q.x, q.y + 1, q.z)))
                        .fluid
                        .is_some_and(|fluid| !fluid.lava)
                {
                    let snowy =
                        self.in_tag(self.block_at(BlockPos::new(q.x, q.y + 1, q.z)), "minecraft:snow");
                    if let Some(grass) = self
                        .maps
                        .blocks
                        .state("minecraft:grass_block", &[("snowy".into(), snowy.to_string())])
                    {
                        self.set_block(q, grass);
                    }
                }
            }
            return;
        }
        if name == "minecraft:ice" {
            let threshold = 11u8.saturating_sub(info.light_block);
            if self.world.block_light(pos.x, pos.y, pos.z) > threshold {
                let next = self
                    .maps
                    .blocks
                    .state("minecraft:water", &[("level".into(), "0".into())])
                    .unwrap_or(BlockState::AIR);
                self.set_block(pos, next);
            }
        }
    }

    /// ASP's three-trial binomial sampling of active blocks in ticking sections.
    pub(super) fn run_random_ticks(&mut self) {
        if !self.profile.random_ticks || self.players.is_empty() {
            return;
        }
        let centers: Vec<(ChunkPos, i32)> = self
            .players
            .iter()
            .map(|player| (player.view.center, self.profile.simulation_distance.max(2)))
            .collect();
        let chunks: HashSet<ChunkPos> = self
            .world
            .chunks
            .keys()
            .copied()
            .filter(|chunk| {
                centers.iter().any(|(center, radius)| {
                    (chunk.x - center.x).abs() <= *radius && (chunk.z - center.z).abs() <= *radius
                })
            })
            .collect();
        for chunk in chunks {
            for section in 0..self.world.dim.sections as i32 {
                if self
                    .world
                    .chunk(chunk)
                    .is_none_or(|data| data.sections[section as usize].random_tick_count == 0)
                {
                    continue;
                }
                let base_y = (self.world.dim.min_section + section) * 16;
                let count = self.world.chunk(chunk).unwrap().sections[section as usize]
                    .random_tick_positions
                    .len();
                let hits = random_tick_hits(count, self.rng.next_u32());
                for _ in 0..hits {
                    let section_data = &self.world.chunk(chunk).unwrap().sections[section as usize];
                    let count = section_data.random_tick_positions.len();
                    let index = ((self.rng.next_u32() as u64 * count as u64) >> 32) as usize;
                    let Some(&location) = section_data.random_tick_positions.get(index) else {
                        continue;
                    };
                    let pos = BlockPos::new(
                        chunk.x * 16 + (location & 15) as i32,
                        base_y + (location >> 8 & 15) as i32,
                        chunk.z * 16 + (location >> 4 & 15) as i32,
                    );
                    self.random_tick_at(pos);
                }
            }
        }
    }
}

/// ASP `ServerLevel.optimiseRandomTick`, default randomTickSpeed=3.
fn random_tick_hits(count: usize, random: u32) -> u8 {
    let n = count as u64;
    let miss = 4096 - n;
    let t0 = (miss * miss * miss) >> 12;
    let t1 = t0 + ((3 * n * miss * miss) >> 12);
    let t2 = t1 + ((3 * n * n * miss) >> 12);
    let sample = (random & 0xFFFFFF) as u64;
    if sample < t0 {
        0
    } else if sample < t1 {
        1
    } else if sample < t2 {
        2
    } else {
        3
    }
}

/// `SpreadingSnowyDirtBlock.canBeGrass`, with the face-light calculation supplied by
/// the world's cached LightTable. Flowing fluids and a single snow layer are distinct.
fn grass_survives_cover(blocks: &BlockTable, above: BlockState, opacity: u8) -> bool {
    if blocks.state_name(above) == "minecraft:snow[layers=1]" {
        return true;
    }
    !blocks.info(above).fluid.is_some_and(|fluid| fluid.amount == 8) && opacity < 15
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_world::light::LightTable;

    #[test]
    fn random_tick_hits_follow_binomial_probabilities() {
        for random in [0, 1, 0xFFFFFF, u32::MAX] {
            assert_eq!(random_tick_hits(0, random), 0);
            assert_eq!(random_tick_hits(4096, random), 3);
        }
        // Three independent trials at p=1/2 have masses 1/8, 3/8, 3/8, 1/8.
        for (boundary, below, at) in [(1 << 21, 0, 1), (1 << 23, 1, 2), (7 << 21, 2, 3)] {
            assert_eq!(random_tick_hits(2048, boundary - 1), below);
            assert_eq!(random_tick_hits(2048, boundary), at);
        }
    }

    #[test]
    fn grass_survival_uses_fluid_amount_and_face_occlusion() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let light = LightTable::new(&blocks);
        let grass = blocks.state("minecraft:grass_block", &[]).unwrap();
        for (name, props, survives) in [
            ("minecraft:air", vec![], true),
            ("minecraft:glass", vec![], true),
            ("minecraft:stone", vec![], false),
            ("minecraft:snow", vec![("layers", "1")], true),
            ("minecraft:water", vec![("level", "0")], false),
            ("minecraft:water", vec![("level", "1")], true),
            ("minecraft:oak_slab", vec![("type", "bottom")], false),
            ("minecraft:oak_slab", vec![("type", "top")], true),
        ] {
            let props: Vec<_> = props
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            let above = blocks.state(name, &props).unwrap();
            assert_eq!(
                grass_survives_cover(&blocks, above, light.light_block_into(grass, above, 1)),
                survives,
                "{name} {props:?}"
            );
        }
    }
}
