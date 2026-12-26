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

use crate::chunk::{Chunk, LightArray, Template};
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

const NO_COLUMN: u32 = u32::MAX;

/// Light of all chunk columns while it is computed: the template's chunks and the ring of
/// virtual void chunks around them, addressed by index so that no step hashes a position.
struct Grid<'a> {
    lt: &'a LightTable,
    /// By state id: `light_block`, plus [`SHAPED`] when the state has occlusion face shapes.
    kinds: Vec<u8>,
    /// Template chunk per column (`None` = virtual void chunk next to the map).
    chunks: Vec<Option<&'a Chunk>>,
    /// Neighbouring columns: north, south, west, east (`DIRS[2..]`).
    around: Vec<[u32; 4]>,
    /// Light sections per column: from `min_section - 1`, count = sections + 2.
    lsec: usize,
    /// Nibbles of column `c`, light section `s` at `c * lsec + s`.
    light: Vec<[u8; 2048]>,
    /// Cells whose level still has to spread, by level.
    queue: [Vec<Cell>; 16],
}

const SHAPED: u8 = 0x80;

/// A block in a [`Grid`]; `y` counts from the lowest light section.
#[derive(Clone, Copy)]
struct Cell {
    col: u32,
    y: u16,
    /// `z << 4 | x`.
    xz: u8,
    /// Directions not to spread to (bit = index in [`DIRS`]).
    skip: u8,
}

fn nib_get(a: &[u8; 2048], i: usize) -> u8 {
    (a[i >> 1] >> ((i & 1) * 4)) & 15
}

fn nib_set(a: &mut [u8; 2048], i: usize, v: u8) {
    let s = (i & 1) * 4;
    a[i >> 1] = (a[i >> 1] & !(15 << s)) | (v << s);
}

impl Grid<'_> {
    fn state(&self, col: u32, y: u16, xz: u8) -> u16 {
        let Some(c) = self.chunks[col as usize] else {
            return 0;
        };
        // Section 0 of the chunk is light section 1.
        match (y as usize >> 4).checked_sub(1).and_then(|s| c.sections.get(s)) {
            Some(s) => s.blocks.get(((y as usize & 15) << 8) | xz as usize),
            None => 0,
        }
    }

    fn slot(&self, col: u32, y: u16, xz: u8) -> (usize, usize) {
        (
            col as usize * self.lsec + (y as usize >> 4),
            ((y as usize & 15) << 8) | xz as usize,
        )
    }

    fn get(&self, col: u32, y: u16, xz: u8) -> u8 {
        let (s, i) = self.slot(col, y, xz);
        nib_get(&self.light[s], i)
    }

    fn set(&mut self, col: u32, y: u16, xz: u8, v: u8) {
        let (s, i) = self.slot(col, y, xz);
        nib_set(&mut self.light[s], i, v);
    }

    /// The cell next to (`col`, `y`, `xz`) in direction `d`, if it is inside the grid.
    fn step(&self, col: u32, y: u16, xz: u8, d: usize) -> Option<(u32, u16, u8)> {
        let side = |edge: bool, inside: u8, across: u8| {
            if !edge {
                return Some((col, y, inside));
            }
            let c = self.around[col as usize][d - 2];
            (c != NO_COLUMN).then_some((c, y, across))
        };
        match d {
            0 => (y > 0).then(|| (col, y - 1, xz)),
            1 => ((y as usize + 1) < self.lsec * 16).then_some((col, y + 1, xz)),
            2 => side(xz < 16, xz.wrapping_sub(16), xz | 0xF0),
            3 => side(xz >= 0xF0, xz.wrapping_add(16), xz & 0x0F),
            4 => side(xz & 15 == 0, xz.wrapping_sub(1), xz | 0x0F),
            _ => side(xz & 15 == 15, xz.wrapping_add(1), xz & 0xF0),
        }
    }

    /// Whether the faces between two states keep light from passing in direction `d`.
    fn sealed(&self, from: u16, to: u16, d: usize) -> bool {
        let shaped = |s: u16| self.kinds[s as usize] & SHAPED != 0;
        let (a, b) = (shaped(from), shaped(to));
        if !a && !b {
            return false;
        }
        let empty = Face::Empty;
        let from_face = a.then(|| self.lt.face(from, d)).flatten().unwrap_or(&empty);
        let to_face = b
            .then(|| self.lt.face(to, opposite(d)))
            .flatten()
            .unwrap_or(&empty);
        (a && occludes(&empty, from_face)) || (b && occludes(from_face, to_face))
    }

    /// Spreads the queued cells. Levels only fall on the way, so going from the brightest
    /// down settles every cell the first time it is taken.
    fn propagate(&mut self) {
        for level in (2..16u8).rev() {
            while let Some(cell) = self.queue[level as usize].pop() {
                let Cell { col, y, xz, skip } = cell;
                if self.get(col, y, xz) != level {
                    continue; // raised after it was queued
                }
                let from = self.state(col, y, xz);
                for d in 0..DIRS.len() {
                    if skip & (1 << d) != 0 {
                        continue;
                    }
                    let Some((ncol, ny, nxz)) = self.step(col, y, xz, d) else {
                        continue;
                    };
                    let cur = self.get(ncol, ny, nxz);
                    if cur >= level - 1 {
                        continue;
                    }
                    let to = self.state(ncol, ny, nxz);
                    let opacity = self.kinds[to as usize] & !SHAPED;
                    let target = level.saturating_sub(opacity.max(1));
                    if target <= cur || self.sealed(from, to, d) {
                        continue;
                    }
                    self.set(ncol, ny, nxz, target);
                    self.queue[target as usize].push(Cell {
                        col: ncol,
                        y: ny,
                        xz: nxz,
                        skip: 1 << opposite(d),
                    });
                }
            }
        }
        self.queue[1].clear();
    }
}

/// Computes sky and block light for every chunk of `t` and stores it in the chunks.
pub fn light_template(t: &mut Template, lt: &LightTable) {
    let lsec = t.dim.sections + 2;
    let mut positions: Vec<ChunkPos> = t.chunks.keys().copied().collect();
    let present = positions.len();
    let mut index: HashMap<ChunkPos, u32> = positions.iter().copied().zip(0..).collect();
    // Virtual void ring.
    for i in 0..present {
        let p = positions[i];
        for dx in -1..=1 {
            for dz in -1..=1 {
                let q = ChunkPos::new(p.x + dx, p.z + dz);
                index.entry(q).or_insert_with(|| {
                    positions.push(q);
                    positions.len() as u32 - 1
                });
            }
        }
    }
    let mut g = Grid {
        lt,
        kinds: (0..lt.opacity.len())
            .map(|s| {
                let shaped = lt.faces.contains_key(&(s as u16));
                lt.opacity[s].min(15) | if shaped { SHAPED } else { 0 }
            })
            .collect(),
        chunks: positions.iter().map(|p| t.chunks.get(p).map(|c| &**c)).collect(),
        around: positions
            .iter()
            .map(|p| {
                std::array::from_fn(|k| {
                    let (dx, _, dz) = DIRS[k + 2];
                    let q = ChunkPos::new(p.x.wrapping_add(dx), p.z.wrapping_add(dz));
                    index.get(&q).copied().unwrap_or(NO_COLUMN)
                })
            })
            .collect(),
        lsec,
        light: vec![[0u8; 2048]; positions.len() * lsec],
        queue: Default::default(),
    };

    // --- Sky light ---
    // Straight down through light_block == 0, starting with full sections above the highest
    // non-empty one. `lit_to` is the lowest y of each block column that this reached; void
    // chunks are lit to the bottom.
    let full = [0xFFu8; 2048];
    let mut lit_to = vec![0u16; positions.len() * 256];
    for col in 0..positions.len() {
        let highest = g.chunks[col].and_then(|c| {
            c.sections
                .iter()
                .rposition(|s| !(s.non_air == 0 && matches!(s.blocks, Container::Single(_))))
        });
        // Section `h` of the chunk is light section `h + 1`.
        let first_full = highest.map_or(0, |h| h + 2);
        g.light[col * lsec + first_full..(col + 1) * lsec].fill(full);
        for xz in 0..=255u8 {
            let mut above = 0u16; // air above the highest section
            let mut y = first_full as u16 * 16;
            while y > 0 {
                let cur = g.state(col as u32, y - 1, xz);
                if g.sealed(above, cur, 0) {
                    break;
                }
                let opacity = g.kinds[cur as usize] & !SHAPED;
                if opacity > 0 {
                    // A translucent cap (leaves, water, ice, cobweb) stops the lossless column
                    // but still receives `15 - max(1, opacity)` and spreads from there.
                    let level = 15 - opacity;
                    if level > 0 {
                        g.set(col as u32, y - 1, xz, level);
                        g.queue[level as usize].push(Cell {
                            col: col as u32,
                            y: y - 1,
                            xz,
                            skip: 1 << 1,
                        });
                    }
                    break;
                }
                y -= 1;
                g.set(col as u32, y, xz, 15);
                above = cur;
            }
            lit_to[col * 256 + xz as usize] = y;
        }
    }
    // A lit cell can only brighten a neighbouring column below the point that column is lit to.
    for col in 0..positions.len() as u32 {
        for xz in 0..=255u8 {
            let from = lit_to[col as usize * 256 + xz as usize];
            for d in 2..DIRS.len() {
                let Some((ncol, _, nxz)) = g.step(col, 0, xz, d) else {
                    continue;
                };
                for y in from..lit_to[ncol as usize * 256 + nxz as usize] {
                    g.queue[15].push(Cell {
                        col,
                        y,
                        xz,
                        skip: !(1u8 << d),
                    });
                }
            }
        }
    }
    g.propagate();
    let sky = std::mem::replace(&mut g.light, vec![[0u8; 2048]; positions.len() * lsec]);

    // --- Block light ---
    for col in 0..present {
        let Some(c) = g.chunks[col] else { continue };
        for (si, s) in c.sections.iter().enumerate() {
            let glows = |v: u16| lt.emission[v as usize] > 0;
            let any = match &s.blocks {
                Container::Single(v) => glows(*v),
                Container::Packed { palette, .. } => palette.iter().any(|&v| glows(v)),
            };
            if !any {
                continue;
            }
            for i in 0..4096usize {
                let e = lt.emission[s.blocks.get(i) as usize];
                if e > 0 {
                    let y = ((si + 1) * 16 + (i >> 8)) as u16;
                    g.set(col as u32, y, i as u8, e);
                    g.queue[e as usize].push(Cell {
                        col: col as u32,
                        y,
                        xz: i as u8,
                        skip: 0,
                    });
                }
            }
        }
    }
    g.propagate();
    let block = g.light;

    // Store into the template chunks. All-dark and all-bright sections (most of them) share
    // one array each.
    let zero: LightArray = Arc::new([0u8; 2048]);
    let bright: LightArray = Arc::new(full);
    let share = |a: &[u8; 2048]| -> Option<LightArray> {
        Some(if *a == [0u8; 2048] {
            zero.clone()
        } else if *a == full {
            bright.clone()
        } else {
            Arc::new(*a)
        })
    };
    let chunks = Arc::make_mut(&mut t.chunks);
    for (col, p) in positions[..present].iter().enumerate() {
        if let Some(ch) = chunks.get_mut(p) {
            let ch = Arc::make_mut(ch);
            let sections = col * lsec..(col + 1) * lsec;
            ch.sky_light = sky[sections.clone()].iter().map(share).collect();
            ch.block_light = block[sections].iter().map(share).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::{Dimension, Section};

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
