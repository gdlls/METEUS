//! Map templates (loaded once, lit, shared by instances) and per-protocol encoding tables.

use mc_data::VersionData;
use mc_data::blocks::{BlockState, BlockTable};
use mc_proto::ProtocolVersion;
use mc_proto::packets::encode_to_vec;
use mc_proto::packets::play::{LevelChunkWithLight, LightData};
use mc_types::ChunkPos;
use mc_world::chunk::{Chunk, Dimension, Template};
use mc_world::encode::{ProtocolTables, encode_sections, heightmaps, light};
use mc_world::light::{LightTable, light_template};
use mc_world::palette::ceil_log2;
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};

/// An encoded packet body shared between players.
pub type Body = Arc<meteus_net::CachedBody>;

/// The `Weak` keeps the chunk's address from being reused after an old template is dropped.
type CachedBody = (Weak<Chunk>, Body);

type VoidKey = (i32, i32, i32, i32, ProtocolVersion);

/// Number of encoded void chunk bodies kept before evicting the oldest.
const VOID_CACHE_LIMIT: usize = 512;

/// Bounded cache of encoded empty chunk bodies: an empty chunk body is ~50 KiB of light
/// data, so unbounded caching would grow with every chunk a player crosses.
struct VoidCache {
    entries: HashMap<VoidKey, Body>,
    order: VecDeque<VoidKey>,
}

impl VoidCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// Inserts a body, evicting the oldest entries past the cache limit.
    fn insert(&mut self, key: VoidKey, body: Body) {
        while self.entries.len() >= VOID_CACHE_LIMIT {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&old);
        }
        self.entries.insert(key, body);
        self.order.push_back(key);
    }
}

/// Per-protocol tables for chunk packets.
pub struct VersionTables {
    pub chunk: ProtocolTables,
    /// Block entity type name -> id in that protocol.
    pub block_entity_types: HashMap<String, i32>,
}

/// Per-state facts the block rules ask often, computed once from the state names.
pub mod flags {
    /// Has a `waterlogged` property (`SimpleWaterloggedBlock`, a `LiquidBlockContainer`).
    pub const WATERLOGGABLE: u8 = 1;
    pub const WATERLOGGED: u8 = 2;
    /// Kelp and seagrass: liquid containers that take no fluid.
    pub const CLOSED_CONTAINER: u8 = 4;
    /// Never holds a fluid although it does not block motion (doors, signs, ladders, ...).
    pub const NO_FLUID: u8 = 8;
}

pub struct MapStore {
    pub blocks: Arc<BlockTable>,
    /// [`flags`] by state id.
    pub state_flags: Vec<u8>,
    /// Block index -> Java class chain (`StairBlock`, ...; `+Interface` entries last).
    pub block_classes: Vec<Vec<String>>,
    /// Block tag -> block indices.
    pub block_tags: HashMap<String, HashSet<u16>>,
    /// Per-state repair marker for imported maps (`1` = unconnected fence/pane/bar, `2` = unconnected wall).
    connect_repair: Vec<u8>,
    /// Tool rules and destroy speeds (shared block data).
    pub mining: crate::mining::MiningData,
    light: LightTable,
    content_maps: PathBuf,
    biome_ids: HashMap<String, u16>,
    void_biome: u16,
    leaves: HashSet<u16>,
    /// First and last state id of each bed.
    beds: Vec<(u16, u16)>,
    pub tables: HashMap<ProtocolVersion, VersionTables>,
    templates: Mutex<HashMap<String, Arc<Template>>>,
    /// Encoded chunk bodies of template chunks: (chunk address, protocol) -> body.
    chunk_cache: Mutex<HashMap<(usize, ProtocolVersion), CachedBody>>,
    /// Encoded empty (void) chunk bodies: (x, z, dim layout, protocol) -> body (bounded).
    void_cache: Mutex<VoidCache>,
}

/// What clients without a biome show instead: one with a similar sky and grass.
fn older_biome(name: &str) -> &'static str {
    match name {
        "minecraft:ice_caves" => "minecraft:ice_spikes",
        "minecraft:dappled_forest" => "minecraft:birch_forest",
        "minecraft:sulfur_caves" => "minecraft:dripstone_caves",
        "minecraft:pale_garden" => "minecraft:dark_forest",
        _ => "minecraft:plains",
    }
}

impl MapStore {
    pub(crate) fn light_block_into(&self, from: BlockState, to: BlockState, dir: usize) -> u8 {
        self.light.light_block_into(from, to, dir)
    }

    /// Returns a cached process-wide `Arc<MapStore>` for `(data_dir, content_dir)`.
    pub fn shared(data_dir: &Path, content_dir: &Path) -> Result<Arc<Self>, String> {
        type Cache = OnceLock<Mutex<HashMap<(PathBuf, PathBuf), Arc<MapStore>>>>;
        static CACHE: Cache = OnceLock::new();
        let d_key = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        let c_key = std::fs::canonicalize(content_dir).unwrap_or_else(|_| content_dir.to_path_buf());
        let key = (d_key, c_key);
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = cache.lock();
        if let Some(existing) = guard.get(&key) {
            return Ok(Arc::clone(existing));
        }
        let loaded = Arc::new(Self::load(data_dir, content_dir)?);
        guard.insert(key, Arc::clone(&loaded));
        Ok(loaded)
    }

    /// Recomputes missing horizontal/post connections on fences, glass panes, iron bars,
    /// and walls (maps converted from pre-1.13 formats store all sides disconnected).
    fn repair_connected_blocks(&self, t: &mut Template) -> usize {
        use mc_types::BlockPos;
        use mc_world::palette::Container;

        let section_needs_repair = |blocks: &Container| -> bool {
            match blocks {
                Container::Single(v) => self.connect_repair.get(*v as usize).copied().unwrap_or(0) != 0,
                Container::Packed { palette, .. } => palette
                    .iter()
                    .any(|&v| self.connect_repair.get(v as usize).copied().unwrap_or(0) != 0),
            }
        };

        let mut candidates: Vec<(i32, i32, i32, u8)> = Vec::new();
        for (&cp, ch) in t.chunks.iter() {
            for (si, sec) in ch.sections.iter().enumerate() {
                if !section_needs_repair(&sec.blocks) {
                    continue;
                }
                let sy = t.dim.min_section + si as i32;
                let vals = sec.blocks.values(4096);
                for (idx, &v) in vals.iter().enumerate() {
                    let kind = self.connect_repair.get(v as usize).copied().unwrap_or(0);
                    if kind == 0 {
                        continue;
                    }
                    let lx = (idx & 15) as i32;
                    let lz = ((idx >> 4) & 15) as i32;
                    let ly = ((idx >> 8) & 15) as i32;
                    candidates.push((cp.x * 16 + lx, sy * 16 + ly, cp.z * 16 + lz, kind));
                }
            }
        }
        if candidates.is_empty() {
            return 0;
        }

        // Process top-down by Y so stacked WallBlock `up` checks see updated walls above.
        candidates.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.2.cmp(&b.2))
        });
        let mut world = t.instantiate();
        let mut updates: Vec<(BlockPos, BlockState)> = Vec::new();
        let mut changed = 0usize;
        let mut i = 0usize;
        while i < candidates.len() {
            let y = candidates[i].1;
            let end = candidates[i..]
                .iter()
                .position(|c| c.1 != y)
                .map_or(candidates.len(), |off| i + off);
            updates.clear();
            {
                let ctx = crate::instance::placement::BlockShapeCtx {
                    maps: self,
                    block_at: |p: BlockPos| world.block(p.x, p.y, p.z),
                };
                for &(wx, wy, wz, kind) in &candidates[i..end] {
                    let pos = BlockPos::new(wx, wy, wz);
                    let cur = world.block(wx, wy, wz);
                    let mut st = ctx.st(cur);
                    if kind == 1 {
                        ctx.cross_connections(&mut st, pos);
                    } else {
                        ctx.wall_connections(&mut st, pos);
                    }
                    if let Some(next) = ctx.resolve(&st)
                        && next != cur
                    {
                        updates.push((pos, next));
                    }
                }
            }
            for &(pos, next) in &updates {
                if world.set_block(pos.x, pos.y, pos.z, next, &self.blocks) {
                    changed += 1;
                }
            }
            i = end;
        }
        if changed > 0 {
            t.chunks = Arc::new(world.chunks.into_iter().collect());
        }
        changed
    }

    pub fn load(data_dir: &Path, content_dir: &Path) -> Result<Self, String> {
        let blocks = Arc::new(BlockTable::load(data_dir).map_err(|e| e.to_string())?);
        let light = LightTable::new(&blocks);
        let latest = VersionData::load(data_dir, mc_data::REFERENCE_PROTOCOL).map_err(|e| e.to_string())?;
        let biomes = latest.synced("minecraft:worldgen/biome").ok_or("no biomes")?;
        let biome_ids: HashMap<String, u16> = biomes
            .entries
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (n.clone(), i as u16))
            .collect();
        let void_biome = biome_ids.get("minecraft:the_void").copied().unwrap_or(0);
        // Leaves: block tag minecraft:leaves (block registry ids = BlockTable indices).
        let leaf_blocks: HashSet<i32> = latest
            .tags
            .iter()
            .find(|(r, _)| r == "minecraft:block")
            .and_then(|(_, t)| t.iter().find(|(n, _)| n == "minecraft:leaves"))
            .map(|(_, ids)| ids.iter().copied().collect())
            .unwrap_or_default();
        let leaves: HashSet<u16> = (0..blocks.state_count() as u16)
            .filter(|&s| leaf_blocks.contains(&(blocks.info(BlockState(s)).block as i32)))
            .collect();

        let fluids: Arc<Vec<bool>> = Arc::new(
            (0..blocks.state_count())
                .map(|s| blocks.info(BlockState(s as u16)).fluid.is_some())
                .collect(),
        );
        let mut beds: Vec<(u16, u16)> = Vec::new();
        for s in 0..blocks.state_count() as u16 {
            if blocks.block_of(BlockState(s)).name.ends_with("_bed") {
                match beds.last_mut() {
                    Some(last) if last.1 + 1 == s => last.1 = s,
                    _ => beds.push((s, s)),
                }
            }
        }
        let mut tables = HashMap::new();
        for v in ProtocolVersion::ALL {
            let vd = VersionData::load(data_dir, v.number()).map_err(|e| e.to_string())?;
            let (block_remap, state_count) = if v == ProtocolVersion::LATEST {
                (None, blocks.state_count())
            } else {
                let r = blocks
                    .remap_to_with_fallbacks(data_dir, v.number())
                    .map_err(|e| e.to_string())?;
                let total = vd_state_count(data_dir, v.number()).unwrap_or(blocks.state_count());
                (Some(r), total)
            };
            let their = vd.synced("minecraft:worldgen/biome").ok_or("no biomes")?;
            let plains = their.index_of("minecraft:plains").unwrap_or(0) as u16;
            let biome_remap = biomes
                .entries
                .iter()
                .map(|(n, _)| {
                    their
                        .index_of(n)
                        .or_else(|| their.index_of(older_biome(n)))
                        .map_or(plains, |i| i as u16)
                })
                .collect();
            let block_entity_types = vd
                .static_ids
                .get("minecraft:block_entity_type")
                .cloned()
                .unwrap_or_default();
            tables.insert(
                v,
                VersionTables {
                    chunk: ProtocolTables {
                        block_remap,
                        block_global_bits: ceil_log2(state_count),
                        biome_remap,
                        biome_global_bits: ceil_log2(their.entries.len()),
                        no_data_length: v >= ProtocolVersion::V770,
                        fluids: (v >= ProtocolVersion::V775).then(|| fluids.clone()),
                        block_biomes: v >= ProtocolVersion::V778,
                    },
                    block_entity_types,
                },
            );
        }
        let items = mc_data::items::ItemTable::load(data_dir).map_err(|e| e.to_string())?;
        let mining = crate::mining::MiningData::load(data_dir, &items, &blocks)?;
        let state_flags = (0..blocks.state_count())
            .map(|i| {
                let s = mc_data::blocks::BlockState(i as u16);
                let full = blocks.state_name(s);
                let name = &blocks.block_of(s).name;
                let mut f = 0;
                if full.contains("waterlogged=") {
                    f |= flags::WATERLOGGABLE;
                }
                if full.contains("waterlogged=true") {
                    f |= flags::WATERLOGGED;
                }
                if matches!(
                    name.as_str(),
                    "minecraft:kelp"
                        | "minecraft:kelp_plant"
                        | "minecraft:seagrass"
                        | "minecraft:tall_seagrass"
                ) {
                    f |= flags::CLOSED_CONTAINER;
                }
                if name.ends_with("_door")
                    || (name.ends_with("_sign") && !name.ends_with("hanging_sign"))
                    || matches!(
                        name.as_str(),
                        "minecraft:ladder"
                            | "minecraft:sugar_cane"
                            | "minecraft:bubble_column"
                            | "minecraft:nether_portal"
                            | "minecraft:end_portal"
                            | "minecraft:end_gateway"
                            | "minecraft:structure_void"
                    )
                {
                    f |= flags::NO_FLUID;
                }
                f
            })
            .collect();
        let extracted: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(mc_data::reference_dir(data_dir).join("extracted/block_loot.json"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let block_classes: Vec<Vec<String>> = blocks
            .blocks
            .iter()
            .map(|b| {
                extracted["classes"][&b.name]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c.as_str().map(str::to_owned))
                    .collect()
            })
            .collect();
        let block_tags = latest
            .tags
            .iter()
            .find(|(r, _)| r == "minecraft:block")
            .map(|(_, t)| {
                t.iter()
                    .map(|(n, ids)| (n.clone(), ids.iter().map(|i| *i as u16).collect()))
                    .collect()
            })
            .unwrap_or_default();
        let connect_repair = (0..blocks.state_count())
            .map(|i| {
                let s = mc_data::blocks::BlockState(i as u16);
                let b = blocks.info(s).block as usize;
                let classes = &block_classes[b];
                let has_class = |c: &str| classes.iter().any(|x| x == c);
                let full = blocks.state_name(s);
                if (has_class("FenceBlock") || has_class("IronBarsBlock"))
                    && full.contains("north=false")
                    && full.contains("south=false")
                    && full.contains("east=false")
                    && full.contains("west=false")
                {
                    1
                } else if has_class("WallBlock")
                    && full.contains("north=none")
                    && full.contains("south=none")
                    && full.contains("east=none")
                    && full.contains("west=none")
                {
                    2
                } else {
                    0
                }
            })
            .collect();
        Ok(Self {
            mining,
            state_flags,
            block_classes,
            block_tags,
            connect_repair,
            blocks,
            light,
            content_maps: content_dir.join("maps"),
            biome_ids,
            void_biome,
            leaves,
            beds,
            tables,
            templates: Mutex::new(HashMap::new()),
            chunk_cache: Mutex::new(HashMap::new()),
            void_cache: Mutex::new(VoidCache::new()),
        })
    }

    /// Generated maps use the same lighting and stable cache lifetime as file-backed maps.
    pub(crate) fn generated(
        &self,
        id: &str,
        build: impl FnOnce(&mut mc_world::chunk::World),
    ) -> Arc<Template> {
        let key = format!("generated/{id}");
        if let Some(template) = self.templates.lock().get(&key) {
            return template.clone();
        }
        let mut world = mc_world::chunk::World::new(Dimension::OVERWORLD, self.void_biome);
        build(&mut world);
        let mut template = Template {
            name: key.clone(),
            dim: world.dim,
            chunks: Arc::new(world.chunks.into_iter().collect()),
            void_biome: self.void_biome,
            unknown_blocks: 0,
        };
        light_template(&mut template, &self.light);
        self.templates
            .lock()
            .entry(key)
            .or_insert_with(|| Arc::new(template))
            .clone()
    }

    /// The template for `map` (`content/maps/<map>.slime`), loaded and lit on first use.
    pub fn template(&self, map: &str) -> Result<Arc<Template>, String> {
        if let Some(t) = self.templates.lock().get(map) {
            return Ok(t.clone());
        }
        let path = self.map_path(map);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let w = mc_world::slime::read(&bytes).map_err(|e| format!("{map}: {e}"))?;
        let ids = &self.biome_ids;
        let biome = |n: &str| ids.get(n).copied();
        let mut t = Template::from_raw(
            map,
            &w.chunks,
            Dimension::OVERWORLD,
            &self.blocks,
            &biome,
            self.void_biome,
        )
        .map_err(|e| format!("{map}: {e}"))?;
        if t.unknown_blocks > 0 {
            tracing::warn!("{map}: {} unknown block states became air", t.unknown_blocks);
        }
        let repaired = self.repair_connected_blocks(&mut t);
        if repaired > 0 {
            tracing::info!("{map}: repaired {repaired} unconnected pane/fence/wall states");
        }
        light_template(&mut t, &self.light);
        let t = Arc::new(t);
        self.templates.lock().insert(map.to_owned(), t.clone());
        tracing::info!("map {map} loaded ({} chunks)", t.chunks.len());
        Ok(t)
    }

    /// The map's file. Content names a few maps in another case than the file (`yue_1` and
    /// `Yue_1.slime`), which only case-insensitive file systems forgive.
    fn map_path(&self, map: &str) -> std::path::PathBuf {
        let file = format!("{map}.slime");
        let exact = self.content_maps.join(&file);
        if exact.is_file() {
            return exact;
        }
        std::fs::read_dir(&self.content_maps)
            .into_iter()
            .flatten()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&file))
            .map_or(exact, |e| e.path())
    }

    /// Internal id of a biome (`minecraft:plains`).
    pub fn biome_id(&self, name: &str) -> Option<u16> {
        self.biome_ids.get(name).copied()
    }

    /// Biome names indexed by internal biome id (`biome_ids`).
    pub fn biome_names(&self) -> Vec<String> {
        let len = self
            .biome_ids
            .values()
            .copied()
            .max()
            .map_or(0, |m| m as usize + 1);
        let mut names = vec!["minecraft:plains".to_owned(); len.max(1)];
        for (name, &id) in &self.biome_ids {
            if let Some(slot) = names.get_mut(id as usize) {
                *slot = name.clone();
            }
        }
        names
    }

    /// Clears a cached template and encoded chunk cache so an updated `.slime` file reloads.
    pub fn invalidate_template(&self, map: &str) {
        self.templates.lock().remove(map);
        self.chunk_cache.lock().clear();
    }

    /// An empty chunk (outside the stored map): void biome, full sky light.
    pub fn void_chunk(&self, pos: ChunkPos, dim: Dimension) -> Chunk {
        let full: mc_world::chunk::LightArray = Arc::new([0xFF; 2048]);
        Chunk {
            pos,
            sections: (0..dim.sections)
                .map(|_| Arc::new(mc_world::chunk::Section::empty(self.void_biome)))
                .collect(),
            sky_light: vec![Some(full); dim.sections + 2],
            block_light: vec![None; dim.sections + 2],
            block_entities: Vec::new(),
            entities: Vec::new(),
            version: 0,
        }
    }

    /// The body of an empty chunk at `pos` (cached per position, dimension layout and
    /// protocol, in a bounded cache).
    pub fn void_body(&self, pos: ChunkPos, dim: Dimension, v: ProtocolVersion) -> Body {
        let key = (pos.x, pos.z, dim.min_section, dim.sections as i32, v);
        if let Some(b) = self.void_cache.lock().entries.get(&key) {
            return b.clone();
        }
        let c = Arc::new(self.void_chunk(pos, dim));
        let b = self.chunk_body(&c, dim, v, false);
        let mut cache = self.void_cache.lock();
        if let Some(existing) = cache.entries.get(&key) {
            return existing.clone();
        }
        cache.insert(key, b.clone());
        b
    }

    /// The beds of a chunk: packed x and z, and y.
    fn bed_blocks(&self, chunk: &Chunk, dim: Dimension) -> Vec<(u8, i16)> {
        use mc_world::palette::Container;
        let is_bed = |s: u16| self.beds.iter().any(|&(a, b)| (a..=b).contains(&s));
        let mut out = Vec::new();
        for (n, section) in chunk.sections.iter().enumerate() {
            let any = match &section.blocks {
                Container::Single(s) => is_bed(*s),
                Container::Packed { palette, .. } => palette.iter().any(|&s| is_bed(s)),
            };
            if !any {
                continue;
            }
            for i in 0..4096usize {
                if is_bed(section.blocks.get(i)) {
                    let (x, z) = (i & 15, (i >> 4) & 15);
                    let y = dim.min_y() + n as i32 * 16 + (i >> 8) as i32;
                    out.push(((x << 4 | z) as u8, y as i16));
                }
            }
        }
        out
    }

    /// Encodes a chunk packet body for protocol `v`. Template chunks are cached.
    pub fn chunk_body(
        &self,
        chunk: &Arc<Chunk>,
        dim: Dimension,
        v: ProtocolVersion,
        cacheable: bool,
    ) -> Body {
        let key = (Arc::as_ptr(chunk) as usize, v);
        if cacheable && let Some((_, b)) = self.chunk_cache.lock().get(&key) {
            return b.clone();
        }
        let t = &self.tables[&v];
        let leaves = &self.leaves;
        let hm = heightmaps(chunk, dim, &self.blocks, &|s: BlockState| leaves.contains(&s.0));
        let mut heightmaps_nbt = mc_nbt::Compound::new();
        for (ty, longs) in &hm {
            let name = match *ty {
                mc_world::encode::WORLD_SURFACE => "WORLD_SURFACE",
                mc_world::encode::MOTION_BLOCKING => "MOTION_BLOCKING",
                _ => continue,
            };
            heightmaps_nbt.insert(name, mc_nbt::Tag::LongArray(longs.clone()));
        }
        let l = light(chunk);
        let mut block_entities: Vec<_> = chunk
            .block_entities
            .iter()
            .filter_map(|be| {
                let ty = *t.block_entity_types.get(&be.id)?;
                let mut data = be.data.clone();
                for k in ["id", "x", "y", "z", "keepPacked"] {
                    data.remove(k);
                }
                if v >= ProtocolVersion::V777 {
                    pot_sherds(&mut data);
                }
                let xz = (((be.x & 15) << 4) | (be.z & 15)) as u8;
                Some((xz, be.y as i16, ty, Some(mc_nbt::Tag::Compound(data))))
            })
            .collect();
        // Up to 26.1 a bed is drawn by its block entity. Later versions have none, so beds
        // placed here do not store one either.
        if let Some(&ty) = t.block_entity_types.get("minecraft:bed") {
            for (xz, y) in self.bed_blocks(chunk, dim) {
                if !block_entities.iter().any(|be| (be.0, be.1) == (xz, y)) {
                    let data = Some(mc_nbt::Tag::Compound(mc_nbt::Compound::new()));
                    block_entities.push((xz, y, ty, data));
                }
            }
        }
        let packet = LevelChunkWithLight {
            x: chunk.pos.x,
            z: chunk.pos.z,
            heightmaps: if v >= ProtocolVersion::V770 {
                hm
            } else {
                Vec::new()
            },
            heightmaps_nbt,
            sections: encode_sections(chunk, &t.chunk),
            block_entities,
            light: LightData {
                sky_mask: l.sky_mask,
                block_mask: l.block_mask,
                empty_sky_mask: l.empty_sky_mask,
                empty_block_mask: l.empty_block_mask,
                sky: l.sky.iter().map(|a| a[..].into()).collect(),
                block: l.block.iter().map(|a| a[..].into()).collect(),
            },
        };
        let body = Arc::new(meteus_net::CachedBody::new(
            encode_to_vec(&packet, v).expect("chunk encodes"),
        ));
        if cacheable {
            self.chunk_cache
                .lock()
                .insert(key, (Arc::downgrade(chunk), body.clone()));
        }
        body
    }
}

/// Number of block states in a protocol's report (for the global palette width).
fn vd_state_count(data_dir: &Path, protocol: i32) -> Option<usize> {
    let text = std::fs::read_to_string(data_dir.join(format!("versions/{protocol}/blocks.json"))).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let max = v
        .as_object()?
        .values()
        .flat_map(|b| b["states"].as_array().into_iter().flatten())
        .filter_map(|s| s["id"].as_u64())
        .max()?;
    Some(max as usize + 1)
}

/// Decorated pots name each side since 26.3; before, `sherds` was a list in this order.
fn pot_sherds(data: &mut mc_nbt::Compound) {
    let Some(mc_nbt::Tag::List(list)) = data.get("sherds") else {
        return;
    };
    let mut sides = mc_nbt::Compound::new();
    for (n, side) in ["back", "left", "right", "front"].into_iter().enumerate() {
        let item = match list.iter().nth(n) {
            Some(mc_nbt::Tag::String(item)) if item.trim_start_matches("minecraft:") != "air" => {
                item.as_str()
            }
            _ => "minecraft:brick",
        };
        let mut template = mc_nbt::Compound::new();
        template.insert("id", item);
        sides.insert(side, mc_nbt::Tag::Compound(template));
    }
    data.insert("sherds", mc_nbt::Tag::Compound(sides));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_bodies_do_not_outlive_their_chunk() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let maps = MapStore::shared(&root.join("data"), &root.join("content")).unwrap();
        let (dim, v) = (Dimension::OVERWORLD, ProtocolVersion::LATEST);
        // A dropped chunk's address is usually given to the next one of the same size.
        for x in 0..50 {
            let chunk = Arc::new(maps.void_chunk(ChunkPos::new(x, 0), dim));
            let cached = maps.chunk_body(&chunk, dim, v, true);
            assert_eq!(
                cached.body(),
                maps.chunk_body(&chunk, dim, v, false).body(),
                "chunk {x}"
            );
        }
    }

    #[test]
    fn template_load_repairs_unconnected_panes_fences_and_walls() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let maps = MapStore::shared(&root.join("data"), &root.join("content")).unwrap();

        // Synthetic check: disconnected fence, glass pane, and wall next to stone get connected.
        let stone = maps.blocks.state("minecraft:stone", &[]).unwrap();
        let fence_dry = maps.blocks.state("minecraft:oak_fence", &[]).unwrap();
        let pane_dry = maps
            .blocks
            .state("minecraft:white_stained_glass_pane", &[])
            .unwrap();
        let wall_invisible = maps
            .blocks
            .state(
                "minecraft:cobblestone_wall",
                &[
                    ("east".into(), "none".into()),
                    ("north".into(), "none".into()),
                    ("south".into(), "none".into()),
                    ("up".into(), "false".into()),
                    ("west".into(), "none".into()),
                ],
            )
            .unwrap();
        let mut world = mc_world::chunk::World::new(Dimension::OVERWORLD, maps.void_biome);
        world.set_block(0, 64, 0, stone, &maps.blocks);
        world.set_block(1, 64, 0, fence_dry, &maps.blocks);
        world.set_block(2, 64, 0, pane_dry, &maps.blocks);
        world.set_block(3, 64, 0, wall_invisible, &maps.blocks);
        let mut tpl = Template {
            name: "unit-repair".into(),
            dim: world.dim,
            chunks: Arc::new(world.chunks.into_iter().collect()),
            void_biome: maps.void_biome,
            unknown_blocks: 0,
        };
        let repaired = maps.repair_connected_blocks(&mut tpl);
        assert_eq!(repaired, 3);
        let w = tpl.instantiate();
        assert!(maps.blocks.state_name(w.block(1, 64, 0)).contains("west=true"));
        assert!(maps.blocks.state_name(w.block(2, 64, 0)).contains("east=true"));
        assert!(maps.blocks.state_name(w.block(3, 64, 0)).contains("up=true"));
        assert!(maps.blocks.state_name(w.block(3, 64, 0)).contains("west=low"));

        // Real lobby2 map: zero invisible `up=false, all=none` walls remain, panes/fences connect.
        let lobby = maps.template("lobby2").unwrap();
        let mut invisible_walls = 0usize;
        let mut connected_panes = 0usize;
        let mut connected_fences = 0usize;
        for ch in lobby.chunks.values() {
            for sec in &ch.sections {
                for v in sec.blocks.values(4096) {
                    if v == 0 {
                        continue;
                    }
                    let name = maps.blocks.state_name(BlockState(v));
                    if name
                        == "minecraft:cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=false,west=none]"
                    {
                        invisible_walls += 1;
                    } else if name.contains("stained_glass_pane") && name.contains("=true") {
                        connected_panes += 1;
                    } else if name.starts_with("minecraft:oak_fence") && name.contains("=true") {
                        connected_fences += 1;
                    }
                }
            }
        }
        assert_eq!(invisible_walls, 0);
        assert!(connected_panes > 0);
        assert!(connected_fences > 0);
    }

    #[test]
    fn void_body_cache_is_bounded_and_keyed_by_layout() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let maps = MapStore::shared(&root.join("data"), &root.join("content")).unwrap();
        let overworld = Dimension::OVERWORLD;
        let other = Dimension {
            min_section: 0,
            sections: 8,
        };
        let v = ProtocolVersion::LATEST;
        let key_overworld = (9000, 0, overworld.min_section, overworld.sections as i32, v);
        let key_other = (9000, 0, other.min_section, other.sections as i32, v);
        let a = maps.void_body(ChunkPos::new(9000, 0), overworld, v);
        let b = maps.void_body(ChunkPos::new(9000, 0), overworld, v);
        assert!(Arc::ptr_eq(&a, &b), "same key must reuse the cached body");
        let c = maps.void_body(ChunkPos::new(9000, 0), other, v);
        assert!(!Arc::ptr_eq(&a, &c), "dimension layout is part of the key");
        {
            let cache = maps.void_cache.lock();
            assert!(cache.entries.contains_key(&key_overworld));
            assert!(cache.entries.contains_key(&key_other));
        }
        // The cache bound is enforced by FIFO eviction of the oldest keys.
        let mut cache = VoidCache::new();
        for x in 0..(VOID_CACHE_LIMIT as i32 + 8) {
            cache.insert(
                (x, 0, overworld.min_section, overworld.sections as i32, v),
                Arc::new(meteus_net::CachedBody::new(Vec::new())),
            );
        }
        assert_eq!(cache.entries.len(), VOID_CACHE_LIMIT);
        assert_eq!(cache.entries.len(), cache.order.len());
        assert!(
            !cache
                .entries
                .contains_key(&(0, 0, overworld.min_section, overworld.sections as i32, v)),
            "the oldest cached body must be evicted"
        );
    }
}
