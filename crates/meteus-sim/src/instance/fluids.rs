//! Water and lava (`FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock`): scheduled
//! flow ticks, slope search, source creation, waterlogging, lava meeting water (obsidian,
//! cobblestone, stone, basalt), and the neighbour updates that wake fluids up.
//! Overworld values: lava is slow (drop-off 2, slope 2, 30 ticks).

use super::Instance;
use super::ticks::Scheduled;
use crate::maps::flags;
use mc_data::blocks::BlockState;
use mc_types::BlockPos;

/// A fluid type (`Fluids.WATER`, `FLOWING_WATER`, `LAVA`, `FLOWING_LAVA`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FluidKind {
    pub lava: bool,
    pub source: bool,
}

/// A fluid state (`FluidState`): amount 8 for sources, 1-8 for flowing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fl {
    pub(super) lava: bool,
    pub(super) source: bool,
    pub(super) amount: i32,
    pub(super) falling: bool,
}

impl Fl {
    fn kind(self) -> FluidKind {
        FluidKind {
            lava: self.lava,
            source: self.source,
        }
    }
    fn flowing(lava: bool, amount: i32, falling: bool) -> Fl {
        Fl {
            lava,
            source: false,
            amount,
            falling,
        }
    }
    fn source(lava: bool) -> Fl {
        Fl {
            lava,
            source: true,
            amount: 8,
            falling: false,
        }
    }
}

/// `Direction.Plane.HORIZONTAL` order: north, east, south, west.
const HORIZONTAL: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
const DOWN: [i32; 3] = [0, -1, 0];
const UP: [i32; 3] = [0, 1, 0];
pub(super) const SIDES: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

fn off(p: BlockPos, d: [i32; 3]) -> BlockPos {
    BlockPos::new(p.x + d[0], p.y + d[1], p.z + d[2])
}

fn opposite(d: [i32; 3]) -> [i32; 3] {
    [-d[0], -d[1], -d[2]]
}

/// Whether two face projections cover the whole unit square.
fn covers(rects: &[[f64; 4]]) -> bool {
    let mut us = vec![0.0, 1.0];
    let mut vs = vec![0.0, 1.0];
    for r in rects {
        us.extend([r[0].clamp(0.0, 1.0), r[2].clamp(0.0, 1.0)]);
        vs.extend([r[1].clamp(0.0, 1.0), r[3].clamp(0.0, 1.0)]);
    }
    us.sort_by(f64::total_cmp);
    vs.sort_by(f64::total_cmp);
    us.dedup();
    vs.dedup();
    for u in us.windows(2) {
        for v in vs.windows(2) {
            let (mu, mv) = ((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0);
            if u[1] - u[0] < 1.0E-9 || v[1] - v[0] < 1.0E-9 {
                continue;
            }
            if !rects
                .iter()
                .any(|r| mu >= r[0] && mu <= r[2] && mv >= r[1] && mv <= r[3])
            {
                return false;
            }
        }
    }
    true
}

impl Instance {
    pub(super) fn fluid_of(&self, s: BlockState) -> Option<Fl> {
        self.maps.blocks.info(s).fluid.map(|f| Fl {
            lava: f.lava,
            source: f.source,
            amount: if f.source { 8 } else { f.amount as i32 },
            falling: f.falling,
        })
    }

    fn fluid_at(&self, p: BlockPos) -> Option<Fl> {
        self.fluid_of(self.block_at(p))
    }

    fn block_name(&self, s: BlockState) -> &str {
        &self.maps.blocks.block_of(s).name
    }

    /// `FluidState.createLegacyBlock`: a water or lava block with the legacy level.
    pub(super) fn legacy_block(&self, f: Option<Fl>) -> BlockState {
        let Some(f) = f else { return BlockState::AIR };
        let level = if f.source {
            0
        } else {
            8 - f.amount.min(8) + if f.falling { 8 } else { 0 }
        };
        let name = if f.lava {
            "minecraft:lava"
        } else {
            "minecraft:water"
        };
        self.maps
            .blocks
            .state(name, &[("level".into(), level.to_string())])
            .unwrap_or(BlockState::AIR)
    }

    pub(super) fn with_prop(&self, s: BlockState, key: &str, value: &str) -> Option<BlockState> {
        let name = self.block_name(s).to_owned();
        let mut props = self.state_props(s);
        props.iter_mut().find(|(k, _)| k == key)?.1 = value.to_owned();
        self.maps.blocks.state(&name, &props)
    }

    fn flags(&self, s: BlockState) -> u8 {
        self.maps.state_flags.get(s.0 as usize).copied().unwrap_or(0)
    }

    /// `LiquidBlockContainer`: waterloggable blocks, and kelp/seagrass (which take nothing).
    fn is_container(&self, s: BlockState) -> bool {
        self.flags(s) & (flags::WATERLOGGABLE | flags::CLOSED_CONTAINER) != 0
    }

    /// `canPlaceLiquid`: only a water source, only into a dry waterloggable block.
    fn can_place_liquid(&self, s: BlockState, f: Option<FluidKind>) -> bool {
        self.flags(s) & (flags::WATERLOGGABLE | flags::WATERLOGGED) == flags::WATERLOGGABLE
            && f == Some(FluidKind {
                lava: false,
                source: true,
            })
    }

    fn can_hold_any_fluid(&self, s: BlockState) -> bool {
        self.is_container(s)
            || (!self.maps.blocks.info(s).blocks_motion && self.flags(s) & flags::NO_FLUID == 0)
    }

    fn can_hold_specific(&self, s: BlockState, f: Option<FluidKind>) -> bool {
        !self.is_container(s) || self.can_place_liquid(s, f)
    }

    /// `canPassThroughWall`: the collision faces between two blocks leave a gap.
    fn can_pass_through_wall(&self, dir: [i32; 3], from: BlockState, to: BlockState) -> bool {
        let t = &self.maps.blocks;
        let a = &t.shapes[t.info(from).collision as usize];
        let b = &t.shapes[t.info(to).collision as usize];
        if a.is_empty() && b.is_empty() {
            return true;
        }
        let full = |s: &Vec<[f64; 6]>| s.len() == 1 && s[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        if full(a) || full(b) {
            return false;
        }
        let axis = dir.iter().position(|c| *c != 0).unwrap_or(1);
        let positive = dir[axis] > 0;
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let mut rects = Vec::new();
        for bx in a {
            let touches = if positive {
                bx[axis + 3] >= 1.0 - 1.0E-7
            } else {
                bx[axis] <= 1.0E-7
            };
            if touches {
                rects.push([bx[u], bx[v], bx[u + 3], bx[v + 3]]);
            }
        }
        for bx in b {
            let touches = if positive {
                bx[axis] <= 1.0E-7
            } else {
                bx[axis + 3] >= 1.0 - 1.0E-7
            };
            if touches {
                rects.push([bx[u], bx[v], bx[u + 3], bx[v + 3]]);
            }
        }
        !covers(&rects)
    }

    fn drop_off(lava: bool) -> i32 {
        if lava { 2 } else { 1 }
    }

    fn tick_delay(lava: bool) -> u64 {
        if lava { 30 } else { 5 }
    }

    fn same_type(a: Option<Fl>, lava: bool) -> bool {
        a.is_some_and(|f| f.lava == lava)
    }

    fn is_source_of(f: Option<Fl>, lava: bool) -> bool {
        f.is_some_and(|f| f.lava == lava && f.source)
    }

    fn fluid_height(&self, f: Fl, p: BlockPos) -> f32 {
        if Self::same_type(self.fluid_at(off(p, UP)), f.lava) {
            1.0
        } else {
            f.amount as f32 / 9.0
        }
    }

    /// `FluidState.canBeReplacedWith`.
    fn can_be_replaced_with(
        &self,
        here: Option<Fl>,
        p: BlockPos,
        by: Option<FluidKind>,
        dir: [i32; 3],
    ) -> bool {
        match here {
            None => true,
            Some(f) if !f.lava => dir == DOWN && by.is_none_or(|k| k.lava),
            Some(f) => self.fluid_height(f, p) >= 0.444_444_45 && by.is_some_and(|k| !k.lava),
        }
    }

    /// `getNewLiquid`: what flows into `p` from its neighbours.
    fn new_liquid(&self, lava: bool, p: BlockPos, state: BlockState) -> Option<Fl> {
        let (mut max, mut sources) = (0, 0);
        for d in HORIZONTAL {
            let n = off(p, d);
            let ns = self.block_at(n);
            let nf = self.fluid_of(ns);
            if Self::same_type(nf, lava) && self.can_pass_through_wall(d, state, ns) {
                let nf = nf.unwrap_or(Fl::source(lava));
                if nf.source {
                    sources += 1;
                }
                max = max.max(nf.amount);
            }
        }
        if sources >= 2 && !lava && self.profile.rules.water_source_conversion {
            let below = self.block_at(off(p, DOWN));
            if self.maps.blocks.info(below).blocks_motion || Self::is_source_of(self.fluid_of(below), lava) {
                return Some(Fl::source(lava));
            }
        }
        let above = self.block_at(off(p, UP));
        if Self::same_type(self.fluid_of(above), lava) && self.can_pass_through_wall(UP, state, above) {
            return Some(Fl::flowing(lava, 8, true));
        }
        let i = max - Self::drop_off(lava);
        (i > 0).then(|| Fl::flowing(lava, i, false))
    }

    fn can_maybe_pass_through(&self, from: BlockState, dir: [i32; 3], to: BlockState, lava: bool) -> bool {
        !Self::is_source_of(self.fluid_of(to), lava)
            && self.can_hold_any_fluid(to)
            && self.can_pass_through_wall(dir, from, to)
    }

    fn is_water_hole(&self, lava: bool, p: BlockPos, state: BlockState) -> bool {
        let below = self.block_at(off(p, DOWN));
        let flowing = Some(FluidKind { lava, source: false });
        self.can_pass_through_wall(DOWN, state, below)
            && (Self::same_type(self.fluid_of(below), lava)
                || (self.can_hold_any_fluid(below) && self.can_hold_specific(below, flowing)))
    }

    fn slope_distance(&self, lava: bool, p: BlockPos, depth: i32, from: [i32; 3], state: BlockState) -> i32 {
        let mut best = 1000;
        let limit = if lava { 2 } else { 4 };
        let flowing = Some(FluidKind { lava, source: false });
        for d in HORIZONTAL {
            if d == from {
                continue;
            }
            let n = off(p, d);
            let ns = self.block_at(n);
            if self.can_maybe_pass_through(state, d, ns, lava) && self.can_hold_specific(ns, flowing) {
                if self.is_water_hole(lava, n, ns) {
                    return depth;
                }
                if depth < limit {
                    best = best.min(self.slope_distance(lava, n, depth + 1, opposite(d), ns));
                }
            }
        }
        best
    }

    /// `getSpread`: the sides that lead fastest down, in `EnumMap` order.
    fn get_spread(&self, lava: bool, p: BlockPos, state: BlockState) -> Vec<([i32; 3], Option<Fl>)> {
        let mut best = 1000;
        let mut out: Vec<([i32; 3], Option<Fl>)> = Vec::new();
        for d in HORIZONTAL {
            let n = off(p, d);
            let ns = self.block_at(n);
            if !self.can_maybe_pass_through(state, d, ns, lava) {
                continue;
            }
            let nl = self.new_liquid(lava, n, ns);
            if !self.can_hold_specific(ns, nl.map(Fl::kind)) {
                continue;
            }
            let dist = if self.is_water_hole(lava, n, ns) {
                0
            } else {
                self.slope_distance(lava, n, 1, opposite(d), ns)
            };
            if dist < best {
                out.clear();
            }
            if dist <= best {
                if self.can_be_replaced_with(self.fluid_of(ns), n, nl.map(Fl::kind), d) {
                    out.push((d, nl));
                }
                best = dist;
            }
        }
        // `EnumMap` iterates by `Direction` ordinal: north, south, west, east.
        let rank = |d: &[i32; 3]| match d {
            [0, 0, -1] => 0,
            [0, 0, 1] => 1,
            [-1, 0, 0] => 2,
            _ => 3,
        };
        out.sort_by_key(|(d, _)| rank(d));
        out
    }

    fn fizz(&self, p: BlockPos) {
        use mc_proto::packets::play::LevelEvent;
        let ev = LevelEvent {
            event: 1501,
            pos: p,
            data: 0,
            global: false,
        };
        for o in &self.players {
            let d2: f64 = (0..3)
                .map(|k| (o.pos[k] - [p.x, p.y, p.z][k] as f64).powi(2))
                .sum();
            if d2 < 64.0 * 64.0 {
                o.send(&ev);
            }
        }
    }

    /// `spreadTo`: waterlog a container, turn water under lava into stone, or replace the
    /// block (dropping it, or fizzing for lava).
    fn spread_to(&mut self, lava: bool, p: BlockPos, state: BlockState, dir: [i32; 3], f: Option<Fl>) {
        if lava && dir == DOWN && Self::same_type(self.fluid_of(state), false) {
            if self.block_name(state) == "minecraft:water"
                && let Some(stone) = self.maps.blocks.state("minecraft:stone", &[])
            {
                self.set_block(p, stone);
            }
            self.fizz(p);
            return;
        }
        if self.is_container(state) {
            if self.can_place_liquid(state, f.map(Fl::kind))
                && let Some(w) = self.with_prop(state, "waterlogged", "true")
            {
                self.set_block(p, w);
            }
            return;
        }
        if !self.maps.blocks.info(state).is_air {
            if lava {
                self.fizz(p);
            } else {
                for s in self.block_drops(p, state, None, false, None) {
                    self.pop_resource(p, s);
                }
            }
        }
        let b = self.legacy_block(f);
        self.set_block(p, b);
    }

    fn spread_to_sides(&mut self, p: BlockPos, f: Fl, state: BlockState) {
        let i = if f.falling {
            7
        } else {
            f.amount - Self::drop_off(f.lava)
        };
        if i <= 0 {
            return;
        }
        for (d, nf) in self.get_spread(f.lava, p, state) {
            let n = off(p, d);
            let ns = self.block_at(n);
            self.spread_to(f.lava, n, ns, d, nf);
        }
    }

    /// `FlowingFluid.spread`.
    fn spread(&mut self, p: BlockPos, state: BlockState, f: Fl) {
        let b = off(p, DOWN);
        let bs = self.block_at(b);
        if self.can_maybe_pass_through(state, DOWN, bs, f.lava) {
            let nl = self.new_liquid(f.lava, b, bs);
            let kind = nl.map(Fl::kind);
            if self.can_be_replaced_with(self.fluid_of(bs), b, kind, DOWN) && self.can_hold_specific(bs, kind)
            {
                self.spread_to(f.lava, b, bs, DOWN, nl);
                let sources = HORIZONTAL
                    .iter()
                    .filter(|d| Self::is_source_of(self.fluid_at(off(p, **d)), f.lava))
                    .count();
                if sources >= 3 {
                    self.spread_to_sides(p, f, state);
                }
                return;
            }
        }
        if f.source || !self.is_water_hole(f.lava, p, state) {
            self.spread_to_sides(p, f, state);
        }
    }

    /// `FlowingFluid.tick` for the fluid scheduled at `p`.
    pub(super) fn tick_fluid(&mut self, p: BlockPos, kind: FluidKind) {
        let mut state = self.block_at(p);
        let block_name = self.block_name(state);
        // Waterlogged blocks contain fluid but are not liquid blocks and never flow.
        if block_name != "minecraft:water" && block_name != "minecraft:lava" {
            return;
        }
        let Some(mut f) = self.fluid_of(state) else { return };
        if f.kind() != kind {
            return;
        }
        if !f.source {
            let nl = self.new_liquid(f.lava, p, state);
            match nl {
                None => {
                    self.set_block(p, BlockState::AIR);
                    return;
                }
                Some(n) if n != f => {
                    let mut delay = Self::tick_delay(f.lava);
                    if f.lava && !f.falling && !n.falling {
                        // `LavaFluid.getSpreadDelay`: rising lava waits 4x (3 in 4 times).
                        let h = |x: Fl| if x.amount == 0 { 0.0 } else { x.amount as f32 / 9.0 };
                        if h(n) > h(f) && self.rng.next_int(4) != 0 {
                            delay *= 4;
                        }
                    }
                    f = n;
                    state = self.legacy_block(Some(n));
                    self.set_block(p, state);
                    self.schedule(p, Scheduled::Fluid(n.kind()), delay);
                }
                _ => {}
            }
        }
        self.spread(p, state, f);
    }

    /// `LiquidBlock.shouldSpreadLiquid`: lava next to water hardens instead of flowing.
    fn should_spread_liquid(&mut self, p: BlockPos, state: BlockState) -> bool {
        let Some(f) = self.fluid_of(state) else {
            return false;
        };
        if !f.lava {
            return true;
        }
        let soul_soil = self.block_name(self.block_at(off(p, DOWN))) == "minecraft:soul_soil";
        // `POSSIBLE_FLOW_DIRECTIONS` (down, south, north, east, west), checked on the
        // opposite side: up, north, south, west, east.
        for d in [UP, [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]] {
            let n = off(p, d);
            let ns = self.block_at(n);
            if Self::same_type(self.fluid_of(ns), false) {
                let name = if f.source {
                    "minecraft:obsidian"
                } else {
                    "minecraft:cobblestone"
                };
                if let Some(s) = self.maps.blocks.state(name, &[]) {
                    self.set_block(p, s);
                }
                self.fizz(p);
                return false;
            }
            if soul_soil && self.block_name(ns) == "minecraft:blue_ice" {
                if let Some(s) = self.maps.blocks.state("minecraft:basalt", &[]) {
                    self.set_block(p, s);
                }
                self.fizz(p);
                return false;
            }
        }
        true
    }

    /// A block changed: `onPlace` of a new liquid, `neighborChanged`/`updateShape` of the
    /// six neighbours (liquids and waterlogged blocks schedule their flow tick).
    pub(super) fn fluid_neighbours(&mut self, p: BlockPos, old: BlockState, new: BlockState) {
        let name = self.block_name(new).to_owned();
        if (name == "minecraft:water" || name == "minecraft:lava")
            && self.block_name(old) != name
            && self.should_spread_liquid(p, new)
            && let Some(f) = self.fluid_of(new)
        {
            self.schedule(p, Scheduled::Fluid(f.kind()), Self::tick_delay(f.lava));
        }
        for d in SIDES {
            let n = off(p, d);
            let ns = self.block_at(n);
            let nname = self.block_name(ns);
            if nname != "minecraft:water" && nname != "minecraft:lava" {
                continue;
            }
            let Some(f) = self.fluid_of(ns) else { continue };
            if !self.should_spread_liquid(n, ns) {
                continue;
            }
            self.schedule(n, Scheduled::Fluid(f.kind()), Self::tick_delay(f.lava));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_coverage() {
        assert!(covers(&[[0.0, 0.0, 1.0, 1.0]]));
        assert!(covers(&[[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 1.0]]));
        assert!(!covers(&[[0.0, 0.0, 1.0, 0.5]]));
        assert!(!covers(&[]));
    }

    #[test]
    fn waterlogged_blocks_neither_schedule_nor_spread_fluid_ticks() {
        let mut inst = crate::instance::containers::test_support::instance();
        let pos = BlockPos::new(0, 70, 0);
        let slab = inst
            .maps
            .blocks
            .state(
                "minecraft:oak_slab",
                &[
                    ("type".into(), "bottom".into()),
                    ("waterlogged".into(), "true".into()),
                ],
            )
            .unwrap();
        assert!(inst.set_block(pos, slab));
        assert!(
            inst.world_ticks.is_empty(),
            "waterlogging a block must not schedule a fluid tick"
        );
        // A fluid tick arriving for a waterlogged (non-liquid) block is a no-op.
        inst.tick_fluid(
            pos,
            FluidKind {
                lava: false,
                source: true,
            },
        );
        assert_eq!(inst.block_at(pos), slab);
        let below = off(pos, DOWN);
        assert!(inst.maps.blocks.info(inst.block_at(below)).is_air);
        assert!(inst.world_ticks.is_empty());
    }
}
