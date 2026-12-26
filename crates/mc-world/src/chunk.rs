//! In-memory chunks and templates with section-level copy-on-write sharing.
//!
//! A [`Template`] is loaded once per map; instances clone it (`Arc` clones only) and edit
//! through [`World::set_block`], which copies just the touched chunk header and section.

use crate::palette::{Container, ceil_log2, pack_into};
use crate::raw::{BlockStateName, RawChunk, RawSection, WorldError};
use mc_data::blocks::{BlockState, BlockTable};
use mc_nbt::Compound;
use mc_types::ChunkPos;
use std::collections::HashMap;
use std::sync::Arc;

/// Hashes a [`ChunkPos`] with a few multiplications. Block lookups (collision, fluids, ray
/// casts) hash a chunk position each time, and positions a client can reach are bounded by the
/// world border, so SipHash's flooding resistance is not worth its cost here.
#[derive(Clone, Copy, Default)]
pub struct ChunkHasher(u64);

impl std::hash::Hasher for ChunkHasher {
    fn finish(&self) -> u64 {
        // The table index comes from the low bits, the best mixed ones are high.
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_i32(i32::from(*b));
        }
    }
    fn write_i32(&mut self, v: i32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(v as u32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// The chunks of a [`World`].
pub type ChunkMap = HashMap<ChunkPos, Arc<Chunk>, std::hash::BuildHasherDefault<ChunkHasher>>;
/// Vanilla `ChunkPos.MAX_COORDINATE_VALUE`.
const MAX_CHUNK: i32 = 1_875_066;

pub type LightArray = Arc<[u8; 2048]>;

#[derive(Clone, Debug)]
pub struct Section {
    pub blocks: Container,
    pub biomes: Container,
    /// Non-air blocks (vanilla `nonEmptyBlockCount`), sent to clients.
    pub non_air: u16,
    /// Randomly ticking blocks; maintained across COW edits (ASP fixes double fluid ticks).
    pub random_tick_count: u16,
    /// Packed x | z<<4 | y<<8 positions used by ASP's random tick sampling.
    pub random_tick_positions: Vec<u16>,
}

fn randomly_ticks(table: &BlockTable, state: BlockState) -> bool {
    table.info(state).random_ticks
}

impl Section {
    pub fn empty(biome: u16) -> Self {
        Self {
            blocks: Container::Single(0),
            biomes: Container::Single(biome),
            non_air: 0,
            random_tick_count: 0,
            random_tick_positions: Vec::new(),
        }
    }

    pub fn recount(&mut self, table: &BlockTable) {
        self.random_tick_positions.clear();
        if let Container::Single(value) = self.blocks {
            let state = BlockState(value);
            self.non_air = if table.info(state).is_air { 0 } else { 4096 };
            if randomly_ticks(table, state) {
                self.random_tick_positions.extend(0..4096);
            }
            self.random_tick_count = self.random_tick_positions.len() as u16;
            return;
        }
        self.non_air = 0;
        for index in 0..4096 {
            let state = BlockState(self.blocks.get(index));
            self.non_air += (!table.info(state).is_air) as u16;
            if randomly_ticks(table, state) {
                self.random_tick_positions.push(index as u16);
            }
        }
        self.random_tick_count = self.random_tick_positions.len() as u16;
    }
}

/// A block entity as stored (position local to the world, id and data).
#[derive(Clone, Debug)]
pub struct BlockEntity {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: String,
    pub data: Compound,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub pos: ChunkPos,
    pub sections: Vec<Arc<Section>>,
    /// Light per section from one below the bottom to one above the top (sections + 2);
    /// `None` = not stored.
    pub sky_light: Vec<Option<LightArray>>,
    pub block_light: Vec<Option<LightArray>>,
    pub block_entities: Vec<BlockEntity>,
    /// Entities stored with the map (armor stands, item frames, paintings, ...).
    pub entities: Vec<Compound>,
    /// Bumped on every change; keys the encoded-packet cache.
    pub version: u64,
}

/// Dimension layout of a world.
#[derive(Clone, Copy, Debug)]
pub struct Dimension {
    pub min_section: i32,
    pub sections: usize,
}

impl Dimension {
    pub const OVERWORLD: Dimension = Dimension {
        min_section: -4,
        sections: 24,
    };

    pub fn min_y(&self) -> i32 {
        self.min_section * 16
    }
    pub fn height(&self) -> i32 {
        self.sections as i32 * 16
    }
}

/// Immutable map data shared by every instance that uses the map.
#[derive(Clone)]
pub struct Template {
    pub name: String,
    pub dim: Dimension,
    pub chunks: Arc<HashMap<ChunkPos, Arc<Chunk>>>,
    /// Biome id used for chunks that are not stored (void).
    pub void_biome: u16,
    /// Statistics from conversion.
    pub unknown_blocks: usize,
}

/// Resolves biome names to ids of the server's registry.
pub trait BiomeIds {
    fn biome(&self, name: &str) -> Option<u16>;
}

impl<F: Fn(&str) -> Option<u16>> BiomeIds for F {
    fn biome(&self, name: &str) -> Option<u16> {
        self(name)
    }
}

impl Template {
    /// Converts raw chunks (names) into a template (ids). Unknown block names become air
    /// and are counted; unknown biomes become `void_biome`.
    pub fn from_raw(
        name: &str,
        raw: &[RawChunk],
        dim: Dimension,
        table: &BlockTable,
        biomes: &dyn BiomeIds,
        void_biome: u16,
    ) -> Result<Self, WorldError> {
        let mut chunks = HashMap::with_capacity(raw.len());
        let mut unknown = 0usize;
        let mut state_cache: HashMap<String, u16> = HashMap::new();
        for rc in raw {
            if !(-MAX_CHUNK..=MAX_CHUNK).contains(&rc.x) || !(-MAX_CHUNK..=MAX_CHUNK).contains(&rc.z) {
                return Err(WorldError::Format(format!(
                    "chunk {} {} is outside the world",
                    rc.x, rc.z
                )));
            }
            let mut sections: Vec<Arc<Section>> = Vec::with_capacity(dim.sections);
            let mut sky: Vec<Option<LightArray>> = vec![None; dim.sections + 2];
            let mut block: Vec<Option<LightArray>> = vec![None; dim.sections + 2];
            let to_arr = |b: &Option<Box<[u8]>>| -> Option<LightArray> {
                b.as_ref()
                    .and_then(|v| <[u8; 2048]>::try_from(&v[..]).ok())
                    .map(Arc::new)
            };
            if let Some(below) = rc.sections.iter().find(|s| s.y == Some(dim.min_section - 1)) {
                sky[0] = to_arr(&below.sky_light);
                block[0] = to_arr(&below.block_light);
            }
            if let Some(above) = rc
                .sections
                .iter()
                .find(|s| s.y == Some(dim.min_section + dim.sections as i32))
            {
                sky[dim.sections + 1] = to_arr(&above.sky_light);
                block[dim.sections + 1] = to_arr(&above.block_light);
            }
            for i in 0..dim.sections {
                let sy = dim.min_section + i as i32;
                // Slime sections are ordered from the bottom without Y; Anvil sections carry Y.
                let rs = match rc.sections.iter().find(|s| s.y == Some(sy)) {
                    Some(s) => Some(s),
                    None if rc.sections.first().is_some_and(|s| s.y.is_none()) => rc.sections.get(i),
                    None => None,
                };
                let Some(rs) = rs else {
                    sections.push(Arc::new(Section::empty(void_biome)));
                    continue;
                };
                let mut palette = Vec::with_capacity(rs.block_palette.len());
                for st in &rs.block_palette {
                    let key = st.to_string();
                    let id = match state_cache.get(&key) {
                        Some(&id) => id,
                        None => {
                            let id = match table.state(&st.name, &st.properties) {
                                Some(s) => s.0,
                                None => {
                                    unknown += 1;
                                    0
                                }
                            };
                            state_cache.insert(key, id);
                            id
                        }
                    };
                    palette.push(id);
                }
                let blocks = Container::from_disk(palette, &rs.block_data, 4096, 4)?;
                let bpal: Vec<u16> = rs
                    .biome_palette
                    .iter()
                    .map(|b| biomes.biome(b).unwrap_or(void_biome))
                    .collect();
                let biomes_c = if bpal.is_empty() {
                    Container::Single(void_biome)
                } else {
                    Container::from_disk(bpal, &rs.biome_data, 64, 1)?
                };
                let mut sec = Section {
                    blocks,
                    biomes: biomes_c,
                    non_air: 0,
                    random_tick_count: 0,
                    random_tick_positions: Vec::new(),
                };
                sec.recount(table);
                sections.push(Arc::new(sec));
                sky[i + 1] = to_arr(&rs.sky_light);
                block[i + 1] = to_arr(&rs.block_light);
            }
            let block_entities = rc
                .block_entities
                .iter()
                .filter_map(|be| {
                    Some(BlockEntity {
                        x: be.get_i32("x")?,
                        y: be.get_i32("y")?,
                        z: be.get_i32("z")?,
                        id: be.get_str("id").unwrap_or("").to_owned(),
                        data: be.clone(),
                    })
                })
                .collect();
            let pos = ChunkPos::new(rc.x, rc.z);
            chunks.insert(
                pos,
                Arc::new(Chunk {
                    pos,
                    sections,
                    sky_light: sky,
                    block_light: block,
                    block_entities,
                    entities: rc.entities.clone(),
                    version: 1,
                }),
            );
        }
        Ok(Self {
            name: name.into(),
            dim,
            chunks: Arc::new(chunks),
            void_biome,
            unknown_blocks: unknown,
        })
    }

    /// A world for one instance, sharing all data with the template until edited.
    pub fn instantiate(&self) -> World {
        World {
            dim: self.dim,
            chunks: self.chunks.iter().map(|(p, c)| (*p, c.clone())).collect(),
            void_biome: self.void_biome,
            version_counter: 1,
        }
    }
}

/// An instance's world: copy-on-write view of a template.
#[derive(Clone)]
pub struct World {
    pub dim: Dimension,
    pub chunks: ChunkMap,
    pub void_biome: u16,
    version_counter: u64,
}

impl World {
    /// An empty world (no template), e.g. for code-generated maps and tests.
    pub fn new(dim: Dimension, void_biome: u16) -> World {
        World {
            dim,
            chunks: ChunkMap::default(),
            void_biome,
            version_counter: 1,
        }
    }

    pub fn chunk(&self, pos: ChunkPos) -> Option<&Arc<Chunk>> {
        self.chunks.get(&pos)
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> BlockState {
        let Some(c) = self.chunks.get(&ChunkPos::new(x >> 4, z >> 4)) else {
            return BlockState::AIR;
        };
        let si = (y >> 4) - self.dim.min_section;
        if si < 0 || si as usize >= c.sections.len() {
            return BlockState::AIR;
        }
        let idx = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
        BlockState(c.sections[si as usize].blocks.get(idx))
    }

    fn light(&self, x: i32, y: i32, z: i32, sky: bool) -> u8 {
        let Some(c) = self.chunks.get(&ChunkPos::new(x >> 4, z >> 4)) else {
            return 0;
        };
        let si = (y >> 4) - self.dim.min_section;
        if si < 0 || si as usize >= self.dim.sections {
            return 0;
        }
        let layers = if sky { &c.sky_light } else { &c.block_light };
        let Some(Some(layer)) = layers.get(si as usize + 1) else {
            return 0;
        };
        let i = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
        let byte = layer[i >> 1];
        if i & 1 == 0 { byte & 15 } else { byte >> 4 }
    }

    pub fn block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        self.light(x, y, z, false)
    }

    pub fn sky_light(&self, x: i32, y: i32, z: i32) -> u8 {
        self.light(x, y, z, true)
    }

    pub fn block_entity(&self, x: i32, y: i32, z: i32) -> Option<&BlockEntity> {
        self.chunks
            .get(&ChunkPos::new(x >> 4, z >> 4))?
            .block_entities
            .iter()
            .find(|be| be.x == x && be.y == y && be.z == z)
    }

    /// Inserts or replaces a block entity and invalidates the encoded chunk cache key.
    pub fn set_block_entity(&mut self, entity: BlockEntity) {
        let pos = ChunkPos::new(entity.x >> 4, entity.z >> 4);
        let void_biome = self.void_biome;
        let dim = self.dim;
        let chunk = self.chunks.entry(pos).or_insert_with(|| {
            Arc::new(Chunk {
                pos,
                sections: (0..dim.sections)
                    .map(|_| Arc::new(Section::empty(void_biome)))
                    .collect(),
                sky_light: vec![None; dim.sections + 2],
                block_light: vec![None; dim.sections + 2],
                block_entities: Vec::new(),
                entities: Vec::new(),
                version: 0,
            })
        });
        self.version_counter += 1;
        let c = Arc::make_mut(chunk);
        c.version = c.version.wrapping_add(1) | (self.version_counter << 32);
        if let Some(old) = c
            .block_entities
            .iter_mut()
            .find(|be| be.x == entity.x && be.y == entity.y && be.z == entity.z)
        {
            *old = entity;
        } else {
            c.block_entities.push(entity);
        }
    }

    /// Removes the block entity at a position, if any.
    pub fn remove_block_entity(&mut self, x: i32, y: i32, z: i32) -> Option<BlockEntity> {
        let chunk = self.chunks.get_mut(&ChunkPos::new(x >> 4, z >> 4))?;
        let at = chunk
            .block_entities
            .iter()
            .position(|be| be.x == x && be.y == y && be.z == z)?;
        self.version_counter += 1;
        let c = Arc::make_mut(chunk);
        c.version = c.version.wrapping_add(1) | (self.version_counter << 32);
        Some(c.block_entities.remove(at))
    }

    /// Sets the biome of every 4x4x4 cell touching the box, in the chunks that exist. Returns the
    /// chunks that changed.
    pub fn fill_biome(&mut self, min: [i32; 3], max: [i32; 3], biome: u16) -> Vec<ChunkPos> {
        let mut changed = Vec::new();
        for (&pos, chunk) in &mut self.chunks {
            let (x0, z0) = (pos.x * 16, pos.z * 16);
            if x0 + 15 < min[0] || x0 > max[0] || z0 + 15 < min[2] || z0 > max[2] {
                continue;
            }
            let hit = |cell: i32, lo: i32, hi: i32| cell + 3 >= lo && cell <= hi;
            let mut touched = false;
            for si in 0..self.dim.sections {
                let y0 = (self.dim.min_section + si as i32) * 16;
                if y0 + 15 < min[1] || y0 > max[1] {
                    continue;
                }
                for i in 0..64i32 {
                    let (x, z, y) = (x0 + (i & 3) * 4, z0 + (i >> 2 & 3) * 4, y0 + (i >> 4) * 4);
                    if !(hit(x, min[0], max[0]) && hit(z, min[2], max[2]) && hit(y, min[1], max[1]))
                        || chunk.sections[si].biomes.get(i as usize) == biome
                    {
                        continue;
                    }
                    let section = &mut Arc::make_mut(chunk).sections[si];
                    Arc::make_mut(section).biomes.set(i as usize, biome, 64, 1);
                    touched = true;
                }
            }
            if touched {
                self.version_counter += 1;
                let c = Arc::make_mut(chunk);
                c.version = c.version.wrapping_add(1) | (self.version_counter << 32);
                changed.push(pos);
            }
        }
        changed
    }

    /// Sets a block (no physics, no light update — the light engine runs separately).
    /// Copies only the chunk header and the touched section if they are shared.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, s: BlockState, table: &BlockTable) -> bool {
        let si = (y >> 4) - self.dim.min_section;
        if si < 0 || si as usize >= self.dim.sections {
            return false;
        }
        let pos = ChunkPos::new(x >> 4, z >> 4);
        let idx = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
        // A missing chunk is implicitly all air (state 0): writing air is a no-op
        // and must not materialise an empty chunk in `chunks`/`edited_chunks`/slime.
        let old = self
            .chunks
            .get(&pos)
            .map_or(0, |chunk| chunk.sections[si as usize].blocks.get(idx));
        if old == s.0 {
            return false;
        }
        let void_biome = self.void_biome;
        let dim = self.dim;
        let chunk = self.chunks.entry(pos).or_insert_with(|| {
            Arc::new(Chunk {
                pos,
                sections: (0..dim.sections)
                    .map(|_| Arc::new(Section::empty(void_biome)))
                    .collect(),
                sky_light: vec![None; dim.sections + 2],
                block_light: vec![None; dim.sections + 2],
                block_entities: Vec::new(),
                entities: Vec::new(),
                version: 0,
            })
        });
        self.version_counter += 1;
        let c = Arc::make_mut(chunk);
        c.version = c.version.wrapping_add(1) | (self.version_counter << 32);
        let sec = Arc::make_mut(&mut c.sections[si as usize]);
        let old = BlockState(old);
        let was_air = table.info(old).is_air;
        match (randomly_ticks(table, old), randomly_ticks(table, s)) {
            (true, false) => {
                let at = sec
                    .random_tick_positions
                    .iter()
                    .position(|&position| position == idx as u16)
                    .unwrap();
                sec.random_tick_positions.swap_remove(at);
            }
            (false, true) => sec.random_tick_positions.push(idx as u16),
            _ => {}
        }
        sec.random_tick_count = sec.random_tick_positions.len() as u16;
        sec.blocks.set(idx, s.0, 4096, 4);
        let now_air = table.info(s).is_air;
        match (was_air, now_air) {
            (true, false) => sec.non_air += 1,
            (false, true) => sec.non_air -= 1,
            _ => {}
        }
        true
    }

    /// Chunks whose sections differ from the template's (not shared any more).
    pub fn edited_chunks(&self, template: &Template) -> usize {
        self.chunks
            .iter()
            .filter(|(p, c)| template.chunks.get(p).is_none_or(|t| !Arc::ptr_eq(t, c)))
            .count()
    }

    /// Exports all loaded chunks in `self` to a [`crate::slime::SlimeWorld`] (v13).
    pub fn to_slime(
        &self,
        blocks: &BlockTable,
        biome_names: &[String],
        data_version: i32,
    ) -> crate::slime::SlimeWorld {
        let mut cps: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        cps.sort_by_key(|p| (p.x, p.z));
        let mut raw_chunks = Vec::with_capacity(cps.len());
        let mut state_name_cache: HashMap<u16, BlockStateName> = HashMap::new();

        for cp in cps {
            let chunk = &self.chunks[&cp];
            let mut raw_sections = Vec::with_capacity(chunk.sections.len());
            for (si, sec) in chunk.sections.iter().enumerate() {
                let compact_blocks = Container::from_values(&sec.blocks.values(4096), 4);
                let (block_palette, block_data) = match compact_blocks {
                    Container::Single(v) => {
                        let bsn = state_name_cache
                            .entry(v)
                            .or_insert_with(|| {
                                BlockStateName::parse(blocks.state_name(BlockState(v)))
                                    .unwrap_or_else(|_| BlockStateName::air())
                            })
                            .clone();
                        (vec![bsn], Vec::new())
                    }
                    Container::Packed { palette, data, .. } => {
                        // Ensure bit width strictly matches RawSection::block_bits(palette.len()).
                        let bits = RawSection::block_bits(palette.len());
                        let unpacked = sec.blocks.values(4096);
                        let mut pmap: HashMap<u16, u16> = HashMap::with_capacity(palette.len());
                        for (idx, &st_id) in palette.iter().enumerate() {
                            pmap.insert(st_id, idx as u16);
                        }
                        let indices: Vec<u16> = unpacked.into_iter().map(|v| pmap[&v]).collect();
                        let packed = if bits == 0 {
                            Vec::new()
                        } else {
                            let _ = data;
                            pack_into(&indices, bits).into_iter().map(|w| w as i64).collect()
                        };
                        let names = palette
                            .into_iter()
                            .map(|v| {
                                state_name_cache
                                    .entry(v)
                                    .or_insert_with(|| {
                                        BlockStateName::parse(blocks.state_name(BlockState(v)))
                                            .unwrap_or_else(|_| BlockStateName::air())
                                    })
                                    .clone()
                            })
                            .collect();
                        (names, packed)
                    }
                };

                let compact_biomes = Container::from_values(&sec.biomes.values(64), 1);
                let biome_name = |id: u16| -> String {
                    biome_names
                        .get(id as usize)
                        .cloned()
                        .unwrap_or_else(|| "minecraft:plains".into())
                };
                let (biome_palette, biome_data) = match compact_biomes {
                    Container::Single(v) => (vec![biome_name(v)], Vec::new()),
                    Container::Packed { palette, .. } => {
                        let bits = ceil_log2(palette.len()).max(1);
                        let unpacked = sec.biomes.values(64);
                        let mut pmap: HashMap<u16, u16> = HashMap::with_capacity(palette.len());
                        for (idx, &b_id) in palette.iter().enumerate() {
                            pmap.insert(b_id, idx as u16);
                        }
                        let indices: Vec<u16> = unpacked.into_iter().map(|v| pmap[&v]).collect();
                        let packed = pack_into(&indices, bits).into_iter().map(|w| w as i64).collect();
                        let names = palette.into_iter().map(biome_name).collect();
                        (names, packed)
                    }
                };

                let block_light = chunk
                    .block_light
                    .get(si + 1)
                    .and_then(|l| l.as_ref())
                    .map(|a| a.to_vec().into_boxed_slice());
                let sky_light = chunk
                    .sky_light
                    .get(si + 1)
                    .and_then(|l| l.as_ref())
                    .map(|a| a.to_vec().into_boxed_slice());

                raw_sections.push(RawSection {
                    y: Some(self.dim.min_section + si as i32),
                    block_palette,
                    block_data,
                    biome_palette,
                    biome_data,
                    block_light,
                    sky_light,
                });
            }

            raw_chunks.push(RawChunk {
                x: cp.x,
                z: cp.z,
                sections: raw_sections,
                heightmaps: Compound::new(),
                block_entities: chunk.block_entities.iter().map(|b| b.data.clone()).collect(),
                entities: chunk.entities.clone(),
                status: None,
            });
        }

        crate::slime::SlimeWorld {
            data_version,
            flags: 0,
            chunks: raw_chunks,
            extra: Compound::new(),
        }
    }
}

impl Template {
    /// Builds a template by stamping a schematic with its minimum corner at `origin`
    /// (like the PvP plugin's `LobbyChunkGenerator`). Block entities from the schematic are
    /// kept (the Java generator dropped them, losing sign text, banners and heads).
    pub fn from_schematic(
        name: &str,
        s: &crate::schem::Schematic,
        origin: [i32; 3],
        dim: Dimension,
        table: &BlockTable,
        biome: u16,
    ) -> Self {
        let mut world = World {
            dim,
            chunks: ChunkMap::default(),
            void_biome: biome,
            version_counter: 1,
        };
        let ids: Vec<Option<BlockState>> = s
            .palette
            .iter()
            .map(|p| table.state(&p.name, &p.properties))
            .collect();
        let unknown = ids.iter().filter(|i| i.is_none()).count();
        let (w, l) = (s.width as usize, s.length as usize);
        for (i, &pi) in s.blocks.iter().enumerate() {
            let Some(st) = ids[pi as usize] else { continue };
            if st == BlockState::AIR {
                continue;
            }
            let (x, rest) = (i % w, i / w);
            let (z, y) = (rest % l, rest / l);
            world.set_block(
                origin[0].wrapping_add(x as i32),
                origin[1].wrapping_add(y as i32),
                origin[2].wrapping_add(z as i32),
                st,
                table,
            );
        }
        for be in &s.block_entities {
            let Some([x, y, z]) = be.get_int_array("Pos").and_then(|p| <[i32; 3]>::try_from(p).ok()) else {
                continue;
            };
            let id = be
                .get_str("Id")
                .or_else(|| be.get_str("id"))
                .unwrap_or("")
                .to_owned();
            let id = if id.contains(':') {
                id
            } else {
                format!("minecraft:{id}")
            };
            let mut data = match be.get_compound("Data") {
                Some(d) => d.clone(),
                None => {
                    let mut d = be.clone();
                    for k in ["Pos", "Id", "id"] {
                        d.remove(k);
                    }
                    d
                }
            };
            // Positions come from the file; a damaged one must not overflow.
            let (wx, wy, wz) = (
                origin[0].wrapping_add(x),
                origin[1].wrapping_add(y),
                origin[2].wrapping_add(z),
            );
            data.insert("id", id.as_str());
            data.insert("x", wx);
            data.insert("y", wy);
            data.insert("z", wz);
            let pos = ChunkPos::new(wx >> 4, wz >> 4);
            if let Some(c) = world.chunks.get_mut(&pos) {
                Arc::make_mut(c).block_entities.push(BlockEntity {
                    x: wx,
                    y: wy,
                    z: wz,
                    id,
                    data,
                });
            }
        }
        // Fresh chunks were created with version 0; give them a stable version.
        for c in world.chunks.values_mut() {
            Arc::make_mut(c).version = 1;
        }
        Self {
            name: name.into(),
            dim,
            chunks: Arc::new(world.chunks.into_iter().collect()),
            void_biome: biome,
            unknown_blocks: unknown,
        }
    }
}

#[cfg(test)]
mod random_tick_tests {
    use super::*;

    #[test]
    fn random_tick_counts_follow_edits_and_cow_without_stale_palette_entries() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let leaves = blocks.state("minecraft:oak_leaves", &[]).unwrap();
        let lava = blocks.state("minecraft:lava", &[]).unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let mut world = World::new(
            Dimension {
                min_section: 0,
                sections: 1,
            },
            0,
        );
        world.set_block(0, 0, 0, leaves, &blocks);
        world.set_block(1, 0, 0, lava, &blocks);
        let before = world.chunk(ChunkPos::new(0, 0)).unwrap().clone();
        assert_eq!(before.sections[0].random_tick_count, 2);
        assert_eq!(before.sections[0].random_tick_positions, [0, 1]);
        world.set_block(0, 0, 0, stone, &blocks);
        world.set_block(1, 0, 0, stone, &blocks);
        let section = &world.chunk(ChunkPos::new(0, 0)).unwrap().sections[0];
        assert_eq!(section.random_tick_count, 0);
        assert!(section.random_tick_positions.is_empty());
        assert!(
            section.blocks.palette_len() > 1,
            "the old tickable ids remain in the palette"
        );
        let mut recounted = section.as_ref().clone();
        recounted.recount(&blocks);
        assert_eq!(recounted.random_tick_count, 0);
        assert_eq!(
            before.sections[0].random_tick_count, 2,
            "COW must preserve the snapshot"
        );
        recounted.blocks = Container::Single(leaves.0);
        recounted.recount(&blocks);
        assert_eq!(recounted.random_tick_count, 4096);
    }

    #[test]
    fn setting_air_into_a_missing_chunk_does_not_create_it() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let mut world = World::new(Dimension::OVERWORLD, 0);
        assert!(!world.set_block(5, 64, 7, BlockState::AIR, &blocks));
        assert!(!world.set_block(-3, 64, -9, BlockState::AIR, &blocks));
        assert!(
            world.chunks.is_empty(),
            "writing air to a missing chunk must not insert an empty chunk"
        );
        let slime = world.to_slime(&blocks, &["minecraft:plains".to_owned()], 4671);
        assert!(slime.chunks.is_empty());
        assert!(world.set_block(5, 64, 7, stone, &blocks));
        assert!(world.set_block(5, 64, 7, BlockState::AIR, &blocks));
        assert_eq!(world.block(5, 64, 7), BlockState::AIR);
        assert!(!world.set_block(5, 64, 7, BlockState::AIR, &blocks));
    }

    #[test]
    fn slime_v13_round_trip_preserves_blocks_and_light() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let blocks = BlockTable::load(&data).unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let stairs = blocks
            .state("minecraft:oak_stairs", &[("facing".into(), "east".into())])
            .unwrap();
        let mut world = World::new(Dimension::OVERWORLD, 0);
        world.set_block(2, 64, 3, stone, &blocks);
        world.set_block(2, 65, 3, stairs, &blocks);

        let biomes = vec!["minecraft:plains".to_owned()];
        let sw = world.to_slime(&blocks, &biomes, 4671);
        let encoded = crate::slime::write(&sw).expect("write slime");
        let decoded = crate::slime::read(&encoded).expect("read slime");
        assert_eq!(decoded.chunks.len(), sw.chunks.len());

        let biome = |_: &str| Some(0);
        let tpl = Template::from_raw(
            "roundtrip",
            &decoded.chunks,
            Dimension::OVERWORLD,
            &blocks,
            &biome,
            0,
        )
        .unwrap();
        let reloaded = tpl.instantiate();
        assert_eq!(reloaded.block(2, 64, 3), stone);
        assert_eq!(reloaded.block(2, 65, 3), stairs);
    }
}
