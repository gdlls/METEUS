//! Bounded 3D grid A* pathfinding for ground mobs (`PathFinder` / `WalkNodeEvaluator` subset).
//! Caps node expansions (`max_nodes`) so unreachable targets cannot stall an instance tick.

use mc_data::blocks::{BlockState, BlockTable};
use mc_types::BlockPos;
use mc_world::chunk::World;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy, Eq, PartialEq)]
struct Node {
    pos: BlockPos,
    g: i32,
    f: i32,
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| self.g.cmp(&other.g))
            .then_with(|| (self.pos.x, self.pos.y, self.pos.z).cmp(&(other.pos.x, other.pos.y, other.pos.z)))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn passable(world: &World, blocks: &BlockTable, x: i32, y: i32, z: i32) -> bool {
    let s = world.block(x, y, z);
    if s == BlockState::AIR {
        return true;
    }
    let info = blocks.info(s);
    if info.blocks_motion {
        return false;
    }
    if info.fluid.is_some_and(|f| f.lava) {
        return false;
    }
    let name = blocks.block_of(s).name.as_str();
    !matches!(
        name,
        "minecraft:fire" | "minecraft:soul_fire" | "minecraft:cactus"
    )
}

fn solid_floor(world: &World, blocks: &BlockTable, x: i32, y: i32, z: i32) -> bool {
    let s = world.block(x, y, z);
    if s == BlockState::AIR {
        return false;
    }
    let info = blocks.info(s);
    if !info.blocks_motion {
        return false;
    }
    let name = blocks.block_of(s).name.as_str();
    !matches!(name, "minecraft:cactus" | "minecraft:magma_block")
}

/// Whether a mob of integer height `height_blocks` can stand at `pos` (feet block).
pub(super) fn walkable(world: &World, blocks: &BlockTable, pos: BlockPos, height_blocks: i32) -> bool {
    if !solid_floor(world, blocks, pos.x, pos.y - 1, pos.z) {
        return false;
    }
    for dy in 0..height_blocks.max(1) {
        if !passable(world, blocks, pos.x, pos.y + dy, pos.z) {
            return false;
        }
    }
    true
}

fn heuristic(a: BlockPos, b: BlockPos) -> i32 {
    (a.x - b.x).abs() * 10 + (a.y - b.y).abs() * 10 + (a.z - b.z).abs() * 10
}

/// Finds a bounded A* path from `start` to `goal` (or the closest reached node if `goal`
/// is slightly off-ground). Returns waypoints in traversal order (excluding `start`).
pub(super) fn find_path(
    world: &World,
    blocks: &BlockTable,
    start: BlockPos,
    goal: BlockPos,
    height_blocks: i32,
    max_nodes: usize,
) -> Vec<BlockPos> {
    let min_y = world.dim.min_y();
    let max_y = min_y + world.dim.height() - 1;
    let h_blocks = height_blocks.max(1);
    let snap_floor = |mut p: BlockPos| -> BlockPos {
        for _ in 0..4 {
            if p.y <= min_y || walkable(world, blocks, p, h_blocks) {
                break;
            }
            p.y -= 1;
        }
        p
    };
    let start = snap_floor(start);
    let goal = snap_floor(goal);
    if start == goal {
        return Vec::new();
    }

    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<BlockPos, i32> = HashMap::new();
    let mut came_from: HashMap<BlockPos, BlockPos> = HashMap::new();
    open.push(Node {
        pos: start,
        g: 0,
        f: heuristic(start, goal),
    });
    g_score.insert(start, 0);

    let mut best = start;
    let mut best_h = heuristic(start, goal);
    let mut expanded = 0usize;

    const DIRS: [(i32, i32, i32); 8] = [
        (1, 0, 10),
        (-1, 0, 10),
        (0, 1, 10),
        (0, -1, 10),
        (1, 1, 14),
        (1, -1, 14),
        (-1, 1, 14),
        (-1, -1, 14),
    ];

    while let Some(cur) = open.pop() {
        if cur.pos == goal {
            best = cur.pos;
            break;
        }
        if expanded >= max_nodes {
            break;
        }
        if cur.g > *g_score.get(&cur.pos).unwrap_or(&i32::MAX) {
            continue;
        }
        expanded += 1;

        for (dx, dz, step_cost) in DIRS {
            let nx = cur.pos.x + dx;
            let nz = cur.pos.z + dz;
            if dx != 0 && dz != 0 {
                // Prevent corner-cutting through solid diagonal pillars.
                let c1 = (0..h_blocks)
                    .all(|dy| passable(world, blocks, cur.pos.x + dx, cur.pos.y + dy, cur.pos.z));
                let c2 = (0..h_blocks)
                    .all(|dy| passable(world, blocks, cur.pos.x, cur.pos.y + dy, cur.pos.z + dz));
                if !c1 || !c2 {
                    continue;
                }
            }
            for dy in [0, 1, -1, -2, -3] {
                let ny = cur.pos.y + dy;
                if ny < min_y + 1 || ny + h_blocks > max_y {
                    continue;
                }
                if dy == 1 && !passable(world, blocks, cur.pos.x, cur.pos.y + h_blocks, cur.pos.z) {
                    continue;
                }
                if dy < 0 {
                    let drop_clear = (0..h_blocks).all(|h| passable(world, blocks, nx, cur.pos.y + h, nz));
                    if !drop_clear {
                        continue;
                    }
                }
                let next = BlockPos::new(nx, ny, nz);
                if !walkable(world, blocks, next, h_blocks) {
                    continue;
                }
                let tentative_g = cur.g + step_cost + dy.abs() * 2;
                if tentative_g < *g_score.get(&next).unwrap_or(&i32::MAX) {
                    g_score.insert(next, tentative_g);
                    came_from.insert(next, cur.pos);
                    let h = heuristic(next, goal);
                    if h < best_h {
                        best_h = h;
                        best = next;
                    }
                    open.push(Node {
                        pos: next,
                        g: tentative_g,
                        f: tentative_g + h,
                    });
                }
                break;
            }
        }
    }

    let mut path = Vec::new();
    let mut cur = best;
    while cur != start {
        path.push(cur);
        match came_from.get(&cur) {
            Some(&prev) => cur = prev,
            None => break,
        }
    }
    path.reverse();
    path
}
