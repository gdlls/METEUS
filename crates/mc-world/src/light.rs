//! Initial lighting of a template, following Paper's light engine (Moonrise/Starlight)
//! rules exactly:
//!
//! * a level propagates to a neighbour as `level - max(1, light_block)`;
//! * "conditionally full opaque" states (`can_occlude && use_shape_for_light_occlusion`,
//!   e.g. slabs, stairs) block light through a face when the two face occlusion shapes
//!   together cover the whole face (`Shapes.faceShapeOccludes`);
//! * sky light is 15 above the highest non-empty section of each column and travels
//!   straight down without loss through blocks with `light_block == 0`
//!   (`SkyStarLightEngine.tryPropagateSkylight`), then spreads like block light;
//! * block light starts at each state's emission.
//!
//! Chunks next to the map that are not stored are treated as empty void chunks (sky 15),
//! as they are in the Java server.

use crate::chunk::{LightArray, Template};
use crate::palette::Container;
use mc_data::blocks::{BlockState, BlockTable};
use mc_types::ChunkPos;
use std::collections::HashMap;
use std::sync::Arc;

/// Face shape of an occlusion shape in one direction (projected 2D rectangles).
#[derive(Clone, Debug)]
enum Face {
    Empty,
    Full,
    Partial(Vec<[f64; 4]>),
}

/// Direction order matches vanilla `Direction` 3D data values: down, up, north, south, west, east.
const DIRS: [(i32, i32, i32); 6] = [
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
    (-1, 0, 0),
    (1, 0, 0),
];
const fn opposite(d: usize) -> usize {
    d ^ 1
}

fn face_of(boxes: &[[f64; 6]], dir: usize) -> Face {
    const EPS: f64 = 1.0e-7;
    let axis = match dir {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 0,
    };
    let positive = dir % 2 == 1;
    let (u, v) = match axis {
        1 => (0, 2),
        2 => (0, 1),
        _ => (1, 2),
    };
    let mut rects = Vec::new();
    for b in boxes {
        let touches = if positive {
            b[axis + 3] >= 1.0 - EPS
        } else {
            b[axis] <= EPS
        };
        if touches {
            rects.push([b[u], b[v], b[u + 3], b[v + 3]]);
        }
    }
    if rects.is_empty() {
        Face::Empty
    } else if covers(&rects) {
        Face::Full
    } else {
        Face::Partial(rects)
    }
}

/// Whether the union of rectangles covers the unit square.
fn covers(rects: &[[f64; 4]]) -> bool {
    let mut us = vec![0.0, 1.0];
    let mut vs = vec![0.0, 1.0];
    for r in rects {
        us.extend([r[0].clamp(0.0, 1.0), r[2].clamp(0.0, 1.0)]);
        vs.extend([r[1].clamp(0.0, 1.0), r[3].clamp(0.0, 1.0)]);
    }
    us.sort_by(f64::total_cmp);
    us.dedup();
    vs.sort_by(f64::total_cmp);
    vs.dedup();
    for i in 0..us.len() - 1 {
        for j in 0..vs.len() - 1 {
            let (cu, cv) = ((us[i] + us[i + 1]) / 2.0, (vs[j] + vs[j + 1]) / 2.0);
            if !rects
                .iter()
                .any(|r| r[0] <= cu && cu <= r[2] && r[1] <= cv && cv <= r[3])
            {
                return false;
            }
        }
    }
    true
}

/// `Shapes.faceShapeOccludes(a, b)`.
fn occludes(a: &Face, b: &Face) -> bool {
    match (a, b) {
        (Face::Full, _) | (_, Face::Full) => true,
        (Face::Empty, Face::Empty) => false,
        (Face::Empty, Face::Partial(r)) | (Face::Partial(r), Face::Empty) => covers(r),
        (Face::Partial(x), Face::Partial(y)) => {
            let mut all = x.clone();
            all.extend_from_slice(y);
            covers(&all)
        }
    }
}

/// Light-relevant view of every block state.
pub struct LightTable {
    opacity: Vec<u8>,
    emission: Vec<u8>,
    /// For conditionally full opaque states: face shapes per direction.
    faces: HashMap<u16, [Face; 6]>,
}

impl LightTable {
    pub fn new(t: &BlockTable) -> Self {
        let n = t.state_count();
        let mut opacity = Vec::with_capacity(n);
        let mut emission = Vec::with_capacity(n);
        let mut faces = HashMap::new();
        for i in 0..n {
            let info = t.info(BlockState(i as u16));
            opacity.push(info.light_block);
            emission.push(info.light_emission);
            if info.can_occlude && info.use_shape_for_light_occlusion {
                let boxes = &t.shapes[info.occlusion as usize];
                faces.insert(i as u16, std::array::from_fn(|d| face_of(boxes, d)));
            }
        }
        Self {
            opacity,
            emission,
            faces,
        }
    }

    fn face(&self, s: u16, dir: usize) -> Option<&Face> {
        self.faces.get(&s).map(|f| &f[dir])
    }

    /// Vanilla `LightEngine.getLightBlockInto`: conditional shapes may fully seal a face.
    /// Direction uses vanilla's down/up/north/south/west/east ordering.
    pub fn light_block_into(&self, from: BlockState, to: BlockState, dir: usize) -> u8 {
        let empty = Face::Empty;
        let a = self.face(from.0, dir).unwrap_or(&empty);
        let b = self.face(to.0, opposite(dir)).unwrap_or(&empty);
        if occludes(a, b) {
            16
        } else {
            self.opacity[to.0 as usize]
        }
    }
}

/// Dense per-chunk light storage during computation.
struct Col {
    sky: Vec<[u8; 2048]>,
    block: Vec<[u8; 2048]>,
    /// Template chunk (`None` = virtual void chunk next to the map).
    present: bool,
}

struct Grid<'a> {
    t: &'a Template,
    lt: &'a LightTable,
    cols: HashMap<ChunkPos, Col>,
    /// Light sections: from min_section - 1, count = sections + 2.
    lsec: usize,
    min_light_y: i32,
}

fn nib_get(a: &[u8; 2048], i: usize) -> u8 {
    (a[i >> 1] >> ((i & 1) * 4)) & 15
}

fn nib_set(a: &mut [u8; 2048], i: usize, v: u8) {
    let s = (i & 1) * 4;
    a[i >> 1] = (a[i >> 1] & !(15 << s)) | (v << s);
}

impl Grid<'_> {
    fn state(&self, x: i32, y: i32, z: i32) -> u16 {
        let Some(c) = self.t.chunks.get(&ChunkPos::new(x >> 4, z >> 4)) else {
            return 0;
        };
        let si = (y >> 4) - self.t.dim.min_section;
        if si < 0 || si as usize >= c.sections.len() {
            return 0;
        }
        c.sections[si as usize]
            .blocks
            .get((((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize)
    }

    fn slot(&self, x: i32, y: i32, z: i32) -> Option<(ChunkPos, usize, usize)> {
        let ly = y - self.min_light_y;
        if ly < 0 || ly >= self.lsec as i32 * 16 {
            return None;
        }
        let pos = ChunkPos::new(x >> 4, z >> 4);
        if !self.cols.contains_key(&pos) {
            return None;
        }
        Some((
            pos,
            (ly >> 4) as usize,
            (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize,
        ))
    }

    fn get(&self, sky: bool, x: i32, y: i32, z: i32) -> Option<u8> {
        let (p, s, i) = self.slot(x, y, z)?;
        let c = &self.cols[&p];
        Some(nib_get(if sky { &c.sky[s] } else { &c.block[s] }, i))
    }

    fn set(&mut self, sky: bool, x: i32, y: i32, z: i32, v: u8) {
        if let Some((p, s, i)) = self.slot(x, y, z) {
            let c = self.cols.get_mut(&p).unwrap();
            nib_set(if sky { &mut c.sky[s] } else { &mut c.block[s] }, i, v);
        }
    }

    /// Breadth-first increase from queued (x, y, z, level, excluded direction) entries.
    fn propagate(&mut self, sky: bool, mut queue: Vec<(i32, i32, i32, u8, u8)>) {
        let mut head = 0;
        while head < queue.len() {
            let (x, y, z, level, skip) = queue[head];
            head += 1;
            let from_state = self.state(x, y, z);
            for (d, (dx, dy, dz)) in DIRS.iter().enumerate() {
                if skip & (1 << d) != 0 {
                    continue;
                }
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                let Some(cur) = self.get(sky, nx, ny, nz) else {
                    continue;
                };
                if cur as i32 >= level as i32 - 1 {
                    continue;
                }
                let to = self.state(nx, ny, nz);
                let from_face = self.lt.face(from_state, d);
                if let Some(f) = from_face
                    && occludes(&Face::Empty, f)
                {
                    continue;
                }
                if let Some(cull) = self.lt.face(to, opposite(d)) {
                    let empty = Face::Empty;
                    if occludes(from_face.unwrap_or(&empty), cull) {
                        continue;
                    }
                }
                let target = level as i32 - (self.lt.opacity[to as usize] as i32).max(1);
                if target <= cur as i32 {
                    continue;
                }
                self.set(sky, nx, ny, nz, target as u8);
                if target > 1 {
                    queue.push((nx, ny, nz, target as u8, 1 << opposite(d)));
                }
            }
        }
    }
}

/// Computes sky and block light for every chunk of `t` and stores it in the chunks.
pub fn light_template(t: &mut Template, lt: &LightTable) {
    let lsec = t.dim.sections + 2;
    let min_light_y = (t.dim.min_section - 1) * 16;
    let mut cols: HashMap<ChunkPos, Col> = HashMap::new();
    let full = [0xFFu8; 2048];
    for &p in t.chunks.keys() {
        cols.insert(
            p,
            Col {
                sky: vec![[0u8; 2048]; lsec],
                block: vec![[0u8; 2048]; lsec],
                present: true,
            },
        );
    }
    // Virtual void ring.
    let present: Vec<ChunkPos> = t.chunks.keys().copied().collect();
    for p in present {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let q = ChunkPos::new(p.x + dx, p.z + dz);
                cols.entry(q).or_insert_with(|| Col {
                    sky: vec![full; lsec],
                    block: vec![[0u8; 2048]; lsec],
                    present: false,
                });
            }
        }
    }
    let mut g = Grid {
        t,
        lt,
        cols,
        lsec,
        min_light_y,
    };

    // --- Sky light ---
    // First fully lit light section per chunk (everything above the highest non-empty
    // section). Void-ring chunks are lit from the bottom.
    let chunk_list: Vec<ChunkPos> = g.t.chunks.keys().copied().collect();
    let mut first_full: HashMap<ChunkPos, usize> = g.cols.keys().map(|p| (*p, 0usize)).collect();
    let mut highest_of: HashMap<ChunkPos, i32> = HashMap::new();
    for &p in &chunk_list {
        let c = &g.t.chunks[&p];
        let highest = c
            .sections
            .iter()
            .rposition(|s| !(s.non_air == 0 && matches!(s.blocks, Container::Single(_))))
            .map(|i| i as i32 + g.t.dim.min_section);
        let ff = match highest {
            Some(h) => {
                highest_of.insert(p, h);
                (h + 1 - (g.t.dim.min_section - 1)) as usize
            }
            None => 0,
        };
        first_full.insert(p, ff);
        let col = g.cols.get_mut(&p).unwrap();
        for s in ff..lsec {
            col.sky[s] = full;
        }
    }
    let mut queue = Vec::new();
    // Fully lit sections spread sideways into neighbours that are not fully lit there.
    for (&p, &ff) in &first_full {
        for (d, (dx, _, dz)) in DIRS.iter().enumerate().skip(2) {
            let q = ChunkPos::new(p.x + dx, p.z + dz);
            let Some(&qff) = first_full.get(&q) else { continue };
            for s in ff..qff.min(lsec) {
                let y0 = min_light_y + s as i32 * 16;
                for y in y0..y0 + 16 {
                    for i in 0..16 {
                        let (x, z) = match d {
                            2 => (p.x * 16 + i, p.z * 16),
                            3 => (p.x * 16 + i, p.z * 16 + 15),
                            4 => (p.x * 16, p.z * 16 + i),
                            _ => (p.x * 16 + 15, p.z * 16 + i),
                        };
                        queue.push((x, y, z, 15u8, !(1u8 << d) & 0x3F));
                    }
                }
            }
        }
    }
    // Column pass straight down through light_block == 0.
    for (&p, &h) in &highest_of {
        let top_y = h * 16 + 15;
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (p.x * 16 + lx, p.z * 16 + lz);
                let mut above = 0u16; // air above the highest section
                let mut y = top_y;
                while y >= min_light_y {
                    let cur = g.state(x, y, z);
                    let from_face = lt.face(above, 0);
                    if let Some(f) = from_face
                        && occludes(&Face::Empty, f)
                    {
                        break;
                    }
                    if let Some(cull) = lt.face(cur, 1) {
                        let empty = Face::Empty;
                        if occludes(from_face.unwrap_or(&empty), cull) {
                            break;
                        }
                    }
                    let opacity = lt.opacity[cur as usize];
                    if opacity > 0 {
                        // A translucent cap (leaves, water, ice, cobweb) stops the lossless column
                        // but still receives `15 - max(1, opacity)` and spreads from there.
                        let level = 15u8.saturating_sub(opacity.max(1));
                        if level > 0 {
                            g.set(true, x, y, z, level);
                            queue.push((x, y, z, level, 1 << 1));
                        }
                        break;
                    }
                    g.set(true, x, y, z, 15);
                    queue.push((x, y, z, 15, 1 << 1)); // everything but up
                    above = cur;
                    y -= 1;
                }
            }
        }
    }
    g.propagate(true, queue);

    // --- Block light ---
    let mut queue = Vec::new();
    for &p in &chunk_list {
        let c = &g.t.chunks[&p];
        for (si, s) in c.sections.iter().enumerate() {
            let pal: Vec<u16> = match &s.blocks {
                Container::Single(v) => vec![*v],
                Container::Packed { palette, .. } => palette.clone(),
            };
            if !pal.iter().any(|&v| lt.emission[v as usize] > 0) {
                continue;
            }
            let y0 = (g.t.dim.min_section + si as i32) * 16;
            for i in 0..4096 {
                let st = s.blocks.get(i);
                let e = lt.emission[st as usize];
                if e > 0 {
                    let (x, y, z) = (
                        p.x * 16 + (i & 15) as i32,
                        y0 + (i >> 8) as i32,
                        p.z * 16 + ((i >> 4) & 15) as i32,
                    );
                    g.set(false, x, y, z, e);
                    queue.push((x, y, z, e, 0));
                }
            }
        }
    }
    g.propagate(false, queue);

    // Store into the template chunks. All-dark and all-bright sections (most of them) share
    // one array each.
    let zero: LightArray = Arc::new([0u8; 2048]);
    let bright: LightArray = Arc::new([0xFFu8; 2048]);
    let share = |a: [u8; 2048]| -> Option<LightArray> {
        Some(if a.iter().all(|&b| b == 0) {
            zero.clone()
        } else if a.iter().all(|&b| b == 0xFF) {
            bright.clone()
        } else {
            Arc::new(a)
        })
    };
    let cols = std::mem::take(&mut g.cols);
    let chunks = Arc::make_mut(&mut t.chunks);
    for (p, c) in cols {
        if !c.present {
            continue;
        }
        if let Some(ch) = chunks.get_mut(&p) {
            let ch = Arc::make_mut(ch);
            ch.sky_light = c.sky.into_iter().map(share).collect();
            ch.block_light = c.block.into_iter().map(share).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::{Chunk, Dimension, Section};

    #[test]
    fn face_coverage() {
        assert!(covers(&[[0.0, 0.0, 1.0, 1.0]]));
        assert!(!covers(&[[0.0, 0.0, 1.0, 0.5]]));
        assert!(covers(&[[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 1.0]]));
        // Bottom slab: full face down, nothing up.
        let slab = [[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]];
        assert!(matches!(face_of(&slab, 0), Face::Full));
        assert!(matches!(face_of(&slab, 1), Face::Empty));
        assert!(matches!(face_of(&slab, 2), Face::Partial(_)));
    }

    #[test]
    fn translucent_top_layer_keeps_sky_light_below() {
        // State 0 = air (light_block 0), state 1 = leaves (light_block 1).
        let lt = LightTable {
            opacity: vec![0, 1],
            emission: vec![0, 0],
            faces: HashMap::new(),
        };
        let dim = Dimension {
            min_section: 0,
            sections: 1,
        };
        let mut values = vec![0u16; 4096];
        for z in 0..16 {
            for x in 0..16 {
                values[((15 << 8) | (z << 4) | x) as usize] = 1; // y = 15 leaves layer
            }
        }
        let section = Section {
            blocks: Container::from_values(&values, 4),
            biomes: Container::Single(0),
            non_air: 256,
            random_tick_count: 0,
            random_tick_positions: Vec::new(),
        };
        let pos = ChunkPos::new(0, 0);
        let chunk = Chunk {
            pos,
            sections: vec![Arc::new(section)],
            sky_light: vec![None; 3],
            block_light: vec![None; 3],
            block_entities: Vec::new(),
            entities: Vec::new(),
            version: 0,
        };
        let mut t = Template {
            name: "test".into(),
            dim,
            chunks: Arc::new(HashMap::from([(pos, Arc::new(chunk))])),
            void_biome: 0,
            unknown_blocks: 0,
        };
        light_template(&mut t, &lt);
        let ch = &t.chunks[&pos];
        let sky = ch.sky_light[1].as_ref().expect("computed sky light");
        let at = |y: usize| nib_get(sky, ((y & 15) << 8) | (8 << 4) | 8);
        assert_eq!(at(15), 14, "leaf layer sky light");
        assert_eq!(at(14), 13, "air under leaf layer sky light");
    }
}
