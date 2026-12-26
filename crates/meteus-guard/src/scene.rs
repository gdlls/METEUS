//! The blocks around one move, read from the world once and reused by every candidate the
//! predictor simulates. `overrides` replace single blocks, so the same code can also run
//! against what the client still saw before a block change reached it.

use mc_data::blocks::BlockState;
use mc_types::ChunkPos;
use meteus_sim::guard::MoveContext;
use meteus_sim::physics::Aabb;
use std::cell::Cell as StateCell;

pub type Cell = [i32; 3];

const EPS: f64 = 1.0E-7;
/// Vanilla clamps velocities to 10 blocks per tick; nothing beyond that is read.
const MAX_REACH: f64 = 10.0;

pub struct Scene<'a> {
    pub ctx: MoveContext<'a>,
    overrides: &'a [(Cell, BlockState)],
    /// The client has no chunk here yet (just after a teleport or an instance change).
    unloaded: bool,
    boxes: Vec<(Aabb, Cell)>,
    area: Aabb,
    /// The states around `ctx.from`, read on first use: every candidate asks for the same few
    /// cells again. `u32::MAX` = not read yet.
    near: [StateCell<u32>; NEAR * NEAR * NEAR],
    near_min: Cell,
}

/// Edge of the cube of remembered states.
const NEAR: usize = 6;
const UNREAD: u32 = u32::MAX;

pub fn hull(a: &Aabb, b: &Aabb) -> Aabb {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].min(b[2]),
        a[3].max(b[3]),
        a[4].max(b[4]),
        a[5].max(b[5]),
    ]
}

pub fn moved(b: Aabb, d: [f64; 3]) -> Aabb {
    [
        b[0] + d[0],
        b[1] + d[1],
        b[2] + d[2],
        b[3] + d[0],
        b[4] + d[1],
        b[5] + d[2],
    ]
}

/// `AABB.expandTowards`.
pub fn expand_towards(b: &Aabb, d: [f64; 3]) -> Aabb {
    hull(b, &moved(*b, d))
}

/// `BlockPos.containing`.
pub fn cell(pos: [f64; 3]) -> Cell {
    [
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    ]
}

impl<'a> Scene<'a> {
    /// `buffer` is only reused for its allocation; get it back with [`Scene::into_buffer`].
    pub fn new(
        ctx: MoveContext<'a>,
        overrides: &'a [(Cell, BlockState)],
        unloaded: bool,
        buffer: Vec<(Aabb, Cell)>,
    ) -> Self {
        let at = cell(ctx.from);
        Self {
            ctx,
            overrides,
            unloaded,
            boxes: buffer,
            area: [0.0; 6],
            near: [const { StateCell::new(UNREAD) }; NEAR * NEAR * NEAR],
            // One block and a step below the feet, the head and a jump above them.
            near_min: [
                at[0].wrapping_sub(2),
                at[1].wrapping_sub(2),
                at[2].wrapping_sub(2),
            ],
        }
    }

    pub fn into_buffer(self) -> Vec<(Aabb, Cell)> {
        self.boxes
    }

    pub fn state(&self, c: Cell) -> BlockState {
        let [x, y, z] = [0, 1, 2].map(|k| c[k].wrapping_sub(self.near_min[k]) as u32 as usize);
        if x >= NEAR || y >= NEAR || z >= NEAR {
            return self.read(c);
        }
        let slot = &self.near[(y * NEAR + z) * NEAR + x];
        if slot.get() == UNREAD {
            slot.set(u32::from(self.read(c).0));
        }
        BlockState(slot.get() as _)
    }

    fn read(&self, c: Cell) -> BlockState {
        if self.unloaded {
            return BlockState::AIR;
        }
        if let Some((_, s)) = self.overrides.iter().find(|(p, _)| *p == c) {
            return *s;
        }
        self.ctx.world.block(c[0], c[1], c[2])
    }

    pub fn name(&self, c: Cell) -> &'a str {
        self.ctx.blocks.block_of(self.state(c)).name.as_str()
    }

    /// Reads the collision boxes of `sweep` (and some room around it) unless already read.
    fn ensure(&mut self, sweep: &Aabb) {
        let a = &self.area;
        if a[0] < a[3] && (0..3).all(|k| sweep[k] >= a[k] && sweep[k + 3] <= a[k + 3]) {
            return;
        }
        let mut area = if a[0] < a[3] { hull(a, sweep) } else { *sweep };
        for k in 0..3 {
            area[k] = (area[k] - 0.4).max(self.ctx.from[k] - MAX_REACH - 2.0);
            area[k + 3] = (area[k + 3] + 0.7).min(self.ctx.from[k] + MAX_REACH + 4.0);
        }
        self.area = area;
        self.gather();
    }

    fn gather(&mut self) {
        self.boxes.clear();
        if self.unloaded {
            return;
        }
        let lo = cell([self.area[0], self.area[1], self.area[2]]);
        let hi = cell([self.area[3], self.area[4], self.area[5]]);
        let world = self.ctx.world;
        let blocks = self.ctx.blocks;
        let min_section = world.dim.min_section;
        let mut cached = None;
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let cp = ChunkPos::new(x >> 4, z >> 4);
                let chunk = match cached {
                    Some((p, c)) if p == cp => c,
                    _ => {
                        let c = world.chunks.get(&cp);
                        cached = Some((cp, c));
                        c
                    }
                };
                // One block below for shapes taller than a block (fences, walls).
                for y in lo[1] - 1..=hi[1] {
                    let mut s = BlockState::AIR;
                    if let Some(chunk) = chunk {
                        let si = (y >> 4) - min_section;
                        if si >= 0 && (si as usize) < chunk.sections.len() {
                            let idx = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
                            s = BlockState(chunk.sections[si as usize].blocks.get(idx));
                        }
                    }
                    if !self.overrides.is_empty()
                        && let Some((_, o)) = self.overrides.iter().find(|(p, _)| *p == [x, y, z])
                    {
                        s = *o;
                    }
                    if s == BlockState::AIR {
                        continue;
                    }
                    self.push_shape(s, [x, y, z], blocks);
                }
            }
        }
    }

    fn push_shape(&mut self, s: BlockState, c: Cell, blocks: &'a mc_data::blocks::BlockTable) {
        // `PowderSnowBlock`/`ScaffoldingBlock.getCollisionShape` depend on the moving entity.
        const POWDER_FALLING: &[Aabb] = &[[0.0, 0.0, 0.0, 1.0, 0.9_f32 as f64, 1.0]];
        const FULL: &[Aabb] = &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
        const SCAFFOLDING_BOTTOM: &[Aabb] = &[[0.0, 0.0, 0.0, 1.0, 0.125, 1.0]];
        let info = blocks.info(s);
        let mut boxes: &[Aabb] = &blocks.shapes[info.collision as usize];
        let ctx = &self.ctx;
        // `CollisionContext.isAbove(shape, pos, _)` for a shape ending at `top`.
        let above = |top: f64| ctx.from[1] > top - 1.0e-5_f32 as f64;
        match blocks.block_of(s).name.as_str() {
            "minecraft:powder_snow" => {
                boxes = if ctx.fall_distance > 2.5 {
                    POWDER_FALLING
                } else if ctx.can_walk_on_powder_snow && above(c[1] as f64 + 1.0) && !ctx.sneaking {
                    FULL
                } else {
                    &[]
                };
            }
            "minecraft:scaffolding" if !(above(c[1] as f64 + 1.0) && !ctx.sneaking) => {
                let key = blocks.state_name(s);
                boxes = if key.contains("bottom=true") && !key.contains("distance=0") && above(c[1] as f64) {
                    SCAFFOLDING_BOTTOM
                } else {
                    &[]
                };
            }
            _ => {}
        }
        let shift = blocks.shape_shift(s, c[0], c[2]);
        for b in boxes {
            let o = [c[0] as f64 + shift[0], c[1] as f64, c[2] as f64 + shift[1]];
            let w = [
                o[0] + b[0],
                o[1] + b[1],
                o[2] + b[2],
                o[0] + b[3],
                o[1] + b[4],
                o[2] + b[5],
            ];
            if w[1] <= self.area[4] && w[4] >= self.area[1] {
                self.boxes.push((w, c));
            }
        }
    }

    /// `Entity.collideBoundingBox`: Y first, then the larger horizontal axis.
    pub fn collide(&mut self, bb: Aabb, mv: [f64; 3]) -> [f64; 3] {
        if mv == [0.0; 3] {
            return mv;
        }
        self.ensure(&expand_towards(&bb, mv));
        let order = if mv[0].abs() < mv[2].abs() {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        };
        let mut out = [0.0; 3];
        let mut b = bb;
        for axis in order {
            let d = self.clip(axis, &b, mv[axis]);
            out[axis] = d;
            b[axis] += d;
            b[axis + 3] += d;
        }
        out
    }

    /// `Shapes.collide` for one axis.
    fn clip(&self, axis: usize, b: &Aabb, mut d: f64) -> f64 {
        if d.abs() < EPS {
            return 0.0;
        }
        let (p, q) = [(1, 2), (0, 2), (0, 1)][axis];
        for (s, _) in &self.boxes {
            if !(b[p] < s[p + 3] - EPS
                && b[p + 3] > s[p] + EPS
                && b[q] < s[q + 3] - EPS
                && b[q + 3] > s[q] + EPS)
            {
                continue;
            }
            if d > 0.0 && s[axis] >= b[axis + 3] - EPS {
                d = d.min(s[axis] - b[axis + 3]);
            } else if d < 0.0 && s[axis + 3] <= b[axis] + EPS {
                d = d.max(s[axis + 3] - b[axis]);
            }
        }
        if d.abs() < EPS { 0.0 } else { d }
    }

    /// Whether the box overlaps any collision shape.
    pub fn colliding(&mut self, bb: Aabb) -> bool {
        self.ensure(&bb);
        self.boxes
            .iter()
            .any(|(s, _)| (0..3).all(|k| s[k] < bb[k + 3] - EPS && s[k + 3] > bb[k] + EPS))
    }

    /// The step heights `Entity.collectCandidateStepUpHeights` would try, ascending.
    pub fn step_heights(&mut self, area: &Aabb, bottom: f64, max: f32, skip: f32, out: &mut Vec<f32>) {
        self.ensure(area);
        out.clear();
        for (s, _) in &self.boxes {
            if !(0..3).all(|k| s[k] < area[k + 3] - EPS && s[k + 3] > area[k] + EPS) {
                continue;
            }
            for y in [s[1], s[4]] {
                let h = (y - bottom) as f32;
                if h >= 0.0 && h != skip && h <= max && !out.contains(&h) {
                    out.push(h);
                }
            }
        }
        out.sort_unstable_by(f32::total_cmp);
    }

    /// `Entity.checkSupportingBlock`: the block under the box closest to the entity's centre.
    pub fn supporting(&mut self, pos: [f64; 3]) -> Option<Cell> {
        let half = 0.6_f32 as f64 / 2.0;
        let under = [
            pos[0] - half,
            pos[1] - 1.0E-6,
            pos[2] - half,
            pos[0] + half,
            pos[1],
            pos[2] + half,
        ];
        self.ensure(&under);
        let mut best: Option<(f64, Cell)> = None;
        for (s, c) in &self.boxes {
            if !(0..3).all(|k| s[k] < under[k + 3] && s[k + 3] > under[k]) {
                continue;
            }
            let d: f64 = (0..3).map(|k| (c[k] as f64 + 0.5 - pos[k]).powi(2)).sum();
            if best.is_none_or(|(b, bc)| d < b || (d == b && bc < *c)) {
                best = Some((d, *c));
            }
        }
        best.map(|(_, c)| c)
    }

    /// Whether any shape has its top within `depth` below a box that reached `to`. Vertical
    /// movement collides first, so the ground may lie under the start only.
    pub fn supported(&mut self, from: [f64; 3], to: [f64; 3], depth: f64) -> bool {
        let half = 0.6_f32 as f64 / 2.0 + 0.001;
        self.colliding([
            to[0].min(from[0]) - half,
            to[1] - depth,
            to[2].min(from[2]) - half,
            to[0].max(from[0]) + half,
            to[1] + 0.001,
            to[2].max(from[2]) + half,
        ])
    }

    /// Whether anything lies above a crawling player (poses then have different clearances).
    pub fn low_ceiling(&mut self, pos: [f64; 3], reach: f64) -> bool {
        let half = 0.6_f32 as f64 / 2.0 + reach;
        self.colliding([
            pos[0] - half,
            pos[1] + 0.61,
            pos[2] - half,
            pos[0] + half,
            pos[1] + 1.81 + reach,
            pos[2] + half,
        ])
    }

    /// Visits the block cells inside `b` in vanilla's `betweenClosed` order.
    pub fn cells(b: &Aabb) -> impl Iterator<Item = Cell> + use<> {
        let lo = cell([b[0], b[1], b[2]]);
        let hi = cell([b[3], b[4], b[5]]);
        (lo[2]..=hi[2])
            .flat_map(move |z| (lo[1]..=hi[1]).flat_map(move |y| (lo[0]..=hi[0]).map(move |x| [x, y, z])))
    }
}
