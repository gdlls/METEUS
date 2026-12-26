//! Cuboid selection, cardinal direction resolution, bounded Undo/Redo history, and
//! Clipboard with XZ rotation, axis flipping, and Sponge `.schem` conversion.

use crate::pattern::{flip_state, rotate_state};
use mc_data::blocks::{BlockState, BlockTable};
use mc_types::BlockPos;
use mc_world::raw::BlockStateName;
use mc_world::schem::Schematic;
use meteus_sim::instance::Instance;
use std::collections::HashMap;

pub const MAX_EDIT_BLOCKS: usize = 250_000;
pub const MAX_UNDO_HISTORY: usize = 32;
/// Changed blocks one player's history remembers in all, about 20 MB. 32 steps of the largest
/// edits would be eight times that.
pub const MAX_UNDO_BLOCKS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Direction {
    pub fn delta(self) -> (i32, i32, i32) {
        match self {
            Direction::North => (0, 0, -1),
            Direction::South => (0, 0, 1),
            Direction::East => (1, 0, 0),
            Direction::West => (-1, 0, 0),
            Direction::Up => (0, 1, 0),
            Direction::Down => (0, -1, 0),
        }
    }

    pub fn axis(self) -> char {
        match self {
            Direction::East | Direction::West => 'x',
            Direction::Up | Direction::Down => 'y',
            Direction::North | Direction::South => 'z',
        }
    }

    pub fn from_yaw_pitch(yaw: f32, pitch: f32) -> Self {
        if pitch <= -45.0 {
            return Direction::Up;
        }
        if pitch >= 45.0 {
            return Direction::Down;
        }
        let y = yaw.rem_euclid(360.0);
        if !(45.0..315.0).contains(&y) {
            Direction::South
        } else if y < 135.0 {
            Direction::West
        } else if y < 225.0 {
            Direction::North
        } else {
            Direction::East
        }
    }

    pub fn parse(tok: Option<&str>, yaw: f32, pitch: f32) -> Result<Self, String> {
        let Some(t) = tok else {
            return Ok(Self::from_yaw_pitch(yaw, pitch));
        };
        match t.trim().to_ascii_lowercase().as_str() {
            "n" | "north" => Ok(Direction::North),
            "s" | "south" => Ok(Direction::South),
            "e" | "east" => Ok(Direction::East),
            "w" | "west" => Ok(Direction::West),
            "u" | "up" => Ok(Direction::Up),
            "d" | "down" => Ok(Direction::Down),
            "me" | "forward" => Ok(Self::from_yaw_pitch(yaw, pitch)),
            other => Err(format!("unknown direction `{other}`")),
        }
    }
}

pub fn checked_dims(min: BlockPos, max: BlockPos) -> Option<[usize; 3]> {
    let dx = (max.x as i64) - (min.x as i64) + 1;
    let dy = (max.y as i64) - (min.y as i64) + 1;
    let dz = (max.z as i64) - (min.z as i64) + 1;
    if dx <= 0 || dy <= 0 || dz <= 0 {
        return None;
    }
    Some([
        usize::try_from(dx).ok()?,
        usize::try_from(dy).ok()?,
        usize::try_from(dz).ok()?,
    ])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cuboid {
    pub pos1: Option<BlockPos>,
    pub pos2: Option<BlockPos>,
}

impl Cuboid {
    pub fn bounds(&self) -> Option<(BlockPos, BlockPos)> {
        let a = self.pos1?;
        let b = self.pos2?;
        Some((
            BlockPos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            BlockPos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        ))
    }

    pub fn checked_volume(&self) -> Option<usize> {
        let Some((min, max)) = self.bounds() else {
            return Some(0);
        };
        let [w, h, l] = checked_dims(min, max)?;
        w.checked_mul(h)?.checked_mul(l)
    }

    pub fn volume(&self) -> usize {
        self.checked_volume().unwrap_or(usize::MAX)
    }

    pub fn expand(&mut self, amount: i32, dir: Direction) -> Result<(), String> {
        let (mut min, mut max) = self.bounds().ok_or("selection incomplete")?;
        let (dx, dy, dz) = dir.delta();
        let sx = amount.checked_mul(dx).ok_or("coordinate overflow")?;
        let sy = amount.checked_mul(dy).ok_or("coordinate overflow")?;
        let sz = amount.checked_mul(dz).ok_or("coordinate overflow")?;
        if dx > 0 {
            max.x = max.x.checked_add(sx).ok_or("coordinate overflow")?;
        } else if dx < 0 {
            min.x = min.x.checked_add(sx).ok_or("coordinate overflow")?;
        }
        if dy > 0 {
            max.y = max.y.checked_add(sy).ok_or("coordinate overflow")?;
        } else if dy < 0 {
            min.y = min.y.checked_add(sy).ok_or("coordinate overflow")?;
        }
        if dz > 0 {
            max.z = max.z.checked_add(sz).ok_or("coordinate overflow")?;
        } else if dz < 0 {
            min.z = min.z.checked_add(sz).ok_or("coordinate overflow")?;
        }
        self.pos1 = Some(BlockPos::new(
            min.x.min(max.x),
            min.y.min(max.y),
            min.z.min(max.z),
        ));
        self.pos2 = Some(BlockPos::new(
            min.x.max(max.x),
            min.y.max(max.y),
            min.z.max(max.z),
        ));
        Ok(())
    }

    pub fn contract(&mut self, amount: i32, dir: Direction) -> Result<(), String> {
        let (mut min, mut max) = self.bounds().ok_or("selection incomplete")?;
        let (dx, dy, dz) = dir.delta();
        let sx = amount.checked_mul(dx).ok_or("coordinate overflow")?;
        let sy = amount.checked_mul(dy).ok_or("coordinate overflow")?;
        let sz = amount.checked_mul(dz).ok_or("coordinate overflow")?;
        if dx > 0 {
            min.x = min.x.checked_add(sx).ok_or("coordinate overflow")?;
        } else if dx < 0 {
            max.x = max.x.checked_add(sx).ok_or("coordinate overflow")?;
        }
        if dy > 0 {
            min.y = min.y.checked_add(sy).ok_or("coordinate overflow")?;
        } else if dy < 0 {
            max.y = max.y.checked_add(sy).ok_or("coordinate overflow")?;
        }
        if dz > 0 {
            min.z = min.z.checked_add(sz).ok_or("coordinate overflow")?;
        } else if dz < 0 {
            max.z = max.z.checked_add(sz).ok_or("coordinate overflow")?;
        }
        self.pos1 = Some(BlockPos::new(
            min.x.min(max.x),
            min.y.min(max.y),
            min.z.min(max.z),
        ));
        self.pos2 = Some(BlockPos::new(
            min.x.max(max.x),
            min.y.max(max.y),
            min.z.max(max.z),
        ));
        Ok(())
    }

    pub fn shift(&mut self, amount: i32, dir: Direction) -> Result<(), String> {
        let p1 = self.pos1.ok_or("pos1 not set")?;
        let p2 = self.pos2.ok_or("pos2 not set")?;
        let (dx, dy, dz) = dir.delta();
        let sx = dx.checked_mul(amount).ok_or("coordinate overflow")?;
        let sy = dy.checked_mul(amount).ok_or("coordinate overflow")?;
        let sz = dz.checked_mul(amount).ok_or("coordinate overflow")?;
        let off = |p: BlockPos| -> Result<BlockPos, String> {
            Ok(BlockPos::new(
                p.x.checked_add(sx).ok_or("coordinate overflow")?,
                p.y.checked_add(sy).ok_or("coordinate overflow")?,
                p.z.checked_add(sz).ok_or("coordinate overflow")?,
            ))
        };
        self.pos1 = Some(off(p1)?);
        self.pos2 = Some(off(p2)?);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct EditDelta {
    /// `(pos, before, after)`
    pub changes: Vec<(BlockPos, BlockState, BlockState)>,
}

impl EditDelta {
    pub fn apply_undo(&self, inst: &mut Instance) -> usize {
        for &(pos, before, _) in self.changes.iter().rev() {
            inst.place(pos, before);
        }
        self.changes.len()
    }

    pub fn apply_redo(&self, inst: &mut Instance) -> usize {
        for &(pos, _, after) in &self.changes {
            inst.place(pos, after);
        }
        self.changes.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    undo: Vec<EditDelta>,
    redo: Vec<EditDelta>,
}

impl UndoStack {
    pub fn push(&mut self, delta: EditDelta) {
        if delta.changes.is_empty() {
            return;
        }
        self.redo.clear();
        self.undo.push(delta);
        // Forget the oldest steps, but never the edit just made.
        let mut blocks: usize = self.undo.iter().map(|d| d.changes.len()).sum();
        while self.undo.len() > 1 && (self.undo.len() > MAX_UNDO_HISTORY || blocks > MAX_UNDO_BLOCKS) {
            blocks -= self.undo.remove(0).changes.len();
        }
    }

    /// Steps that can be undone.
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    pub fn undo(&mut self, inst: &mut Instance) -> Option<usize> {
        let d = self.undo.pop()?;
        let n = d.apply_undo(inst);
        self.redo.push(d);
        Some(n)
    }

    pub fn redo(&mut self, inst: &mut Instance) -> Option<usize> {
        let d = self.redo.pop()?;
        let n = d.apply_redo(inst);
        self.undo.push(d);
        Some(n)
    }
}

fn flipped_offset(offset: i32, len: usize) -> Result<i32, String> {
    let len_i = i32::try_from(len).map_err(|_| "flip size overflow".to_owned())?;
    offset
        .checked_add(len_i - 1)
        .and_then(|v| v.checked_neg())
        .ok_or_else(|| "flip offset overflow".to_owned())
}

/// Relative YZX-ordered clipboard (`idx = (y * length + z) * width + x`).
#[derive(Clone, Debug)]
pub struct Clipboard {
    pub size: [usize; 3], // [width, height, length]
    /// Offset from player anchor to minimum corner (`min - player_pos`).
    pub offset: [i32; 3],
    pub blocks: Vec<BlockState>,
}

impl Clipboard {
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (y * self.size[2] + z) * self.size[0] + x
    }

    pub fn copy_from(
        inst: &Instance,
        bounds: (BlockPos, BlockPos),
        anchor: BlockPos,
    ) -> Result<Self, String> {
        let (min, max) = bounds;
        let [w, h, l] = checked_dims(min, max).ok_or("region overflow")?;
        let total = w
            .checked_mul(h)
            .and_then(|v| v.checked_mul(l))
            .ok_or("region overflow")?;
        if total > MAX_EDIT_BLOCKS {
            return Err(format!(
                "selection exceeds max {MAX_EDIT_BLOCKS} blocks ({total})"
            ));
        }
        let ox = min.x.checked_sub(anchor.x).ok_or("offset overflow")?;
        let oy = min.y.checked_sub(anchor.y).ok_or("offset overflow")?;
        let oz = min.z.checked_sub(anchor.z).ok_or("offset overflow")?;
        let mut blocks = Vec::with_capacity(total);
        for dy in 0..h {
            for dz in 0..l {
                for dx in 0..w {
                    blocks.push(inst.block(BlockPos::new(
                        min.x + dx as i32,
                        min.y + dy as i32,
                        min.z + dz as i32,
                    )));
                }
            }
        }
        Ok(Self {
            size: [w, h, l],
            offset: [ox, oy, oz],
            blocks,
        })
    }

    /// Rotates around local `(0, 0)` (relative to anchor) in XZ clockwise by `degrees_cw`.
    pub fn rotate(&mut self, blocks: &BlockTable, degrees_cw: i32) -> Result<(), String> {
        let steps = degrees_cw.div_euclid(90).rem_euclid(4);
        for _ in 0..steps {
            let [w, h, l] = self.size;
            let [ox, oy, oz] = self.offset;
            let l_i = i32::try_from(l).map_err(|_| "rotate size overflow".to_owned())?;
            // New bounds for (x, z) -> (-z - 1, x) shifted to positive local coords.
            // Min corner of (x in ox..ox+w, z in oz..oz+l) under (x,z)->(-z, x):
            // new_x in [-(oz + l - 1) .. -oz], new_z in [ox .. ox + w - 1]
            let new_ox = oz
                .checked_add(l_i - 1)
                .and_then(|v| v.checked_neg())
                .ok_or_else(|| "rotate offset overflow".to_owned())?;
            let new_oz = ox;
            let mut next = vec![BlockState::AIR; self.blocks.len()];
            for y in 0..h {
                for z in 0..l {
                    for x in 0..w {
                        let st = rotate_state(blocks, self.blocks[self.idx(x, y, z)], 90);
                        let nx = l - 1 - z;
                        let nz = x;
                        let nidx = (y * w + nz) * l + nx;
                        next[nidx] = st;
                    }
                }
            }
            self.size = [l, h, w];
            self.offset = [new_ox, oy, new_oz];
            self.blocks = next;
        }
        Ok(())
    }

    pub fn flip(&mut self, blocks: &BlockTable, dir: Direction) -> Result<(), String> {
        let [w, h, l] = self.size;
        let axis = dir.axis();
        let mut next = vec![BlockState::AIR; self.blocks.len()];
        for y in 0..h {
            for z in 0..l {
                for x in 0..w {
                    let st = flip_state(blocks, self.blocks[self.idx(x, y, z)], axis);
                    let (nx, ny, nz) = match axis {
                        'x' => (w - 1 - x, y, z),
                        'y' => (x, h - 1 - y, z),
                        'z' => (x, y, l - 1 - z),
                        _ => (x, y, z),
                    };
                    next[self.idx(nx, ny, nz)] = st;
                }
            }
        }
        match axis {
            'x' => self.offset[0] = flipped_offset(self.offset[0], w)?,
            'y' => self.offset[1] = flipped_offset(self.offset[1], h)?,
            'z' => self.offset[2] = flipped_offset(self.offset[2], l)?,
            _ => {}
        }
        self.blocks = next;
        Ok(())
    }

    pub fn paste(&self, inst: &mut Instance, anchor: BlockPos, skip_air: bool) -> Result<EditDelta, String> {
        let [w, h, l] = self.size;
        let w_i = i32::try_from(w).map_err(|_| "paste size overflow".to_owned())?;
        let h_i = i32::try_from(h).map_err(|_| "paste size overflow".to_owned())?;
        let l_i = i32::try_from(l).map_err(|_| "paste size overflow".to_owned())?;
        let base_x = anchor
            .x
            .checked_add(self.offset[0])
            .ok_or_else(|| "paste offset overflow".to_owned())?;
        let base_y = anchor
            .y
            .checked_add(self.offset[1])
            .ok_or_else(|| "paste offset overflow".to_owned())?;
        let base_z = anchor
            .z
            .checked_add(self.offset[2])
            .ok_or_else(|| "paste offset overflow".to_owned())?;
        if w > 0 {
            base_x
                .checked_add(w_i - 1)
                .ok_or_else(|| "paste coordinate overflow".to_owned())?;
        }
        if h > 0 {
            base_y
                .checked_add(h_i - 1)
                .ok_or_else(|| "paste coordinate overflow".to_owned())?;
        }
        if l > 0 {
            base_z
                .checked_add(l_i - 1)
                .ok_or_else(|| "paste coordinate overflow".to_owned())?;
        }
        let mut changes = Vec::new();
        for y in 0..h {
            for z in 0..l {
                for x in 0..w {
                    let st = self.blocks[self.idx(x, y, z)];
                    if skip_air && st == BlockState::AIR {
                        continue;
                    }
                    let pos = BlockPos::new(base_x + x as i32, base_y + y as i32, base_z + z as i32);
                    let old = inst.block(pos);
                    if old != st && inst.place(pos, st) {
                        changes.push((pos, old, st));
                    }
                }
            }
        }
        Ok(EditDelta { changes })
    }

    pub fn to_schematic(&self, blocks: &BlockTable) -> Result<Schematic, String> {
        let width = u16::try_from(self.size[0])
            .map_err(|_| format!("schematic width {} exceeds {}", self.size[0], u16::MAX))?;
        let height = u16::try_from(self.size[1])
            .map_err(|_| format!("schematic height {} exceeds {}", self.size[1], u16::MAX))?;
        let length = u16::try_from(self.size[2])
            .map_err(|_| format!("schematic length {} exceeds {}", self.size[2], u16::MAX))?;
        let mut palette = Vec::new();
        let mut pmap: HashMap<BlockState, u32> = HashMap::new();
        let mut indices = Vec::with_capacity(self.blocks.len());
        for &st in &self.blocks {
            let idx = match pmap.get(&st) {
                Some(&i) => i,
                None => {
                    let i = palette.len() as u32;
                    let bsn = BlockStateName::parse(blocks.state_name(st))
                        .unwrap_or_else(|_| BlockStateName::air());
                    palette.push(bsn);
                    pmap.insert(st, i);
                    i
                }
            };
            indices.push(idx);
        }
        Ok(Schematic {
            version: 3,
            width,
            height,
            length,
            offset: self.offset,
            palette,
            blocks: indices,
            block_entities: Vec::new(),
            entities: Vec::new(),
        })
    }

    pub fn from_schematic(s: &Schematic, blocks: &BlockTable) -> Result<Self, String> {
        let total = (s.width as usize)
            .checked_mul(s.height as usize)
            .and_then(|v| v.checked_mul(s.length as usize))
            .ok_or("schematic dimension overflow")?;
        if total > MAX_EDIT_BLOCKS {
            return Err(format!("schematic exceeds {MAX_EDIT_BLOCKS} blocks"));
        }
        if s.blocks.len() != total {
            return Err(format!(
                "schematic block count {} != expected {total}",
                s.blocks.len()
            ));
        }
        let table: Vec<BlockState> = s
            .palette
            .iter()
            .map(|p| blocks.state(&p.name, &p.properties).unwrap_or(BlockState::AIR))
            .collect();
        let out = s
            .blocks
            .iter()
            .map(|&pi| table.get(pi as usize).copied().unwrap_or(BlockState::AIR))
            .collect();
        Ok(Self {
            size: [s.width as usize, s.height as usize, s.length as usize],
            offset: s.offset,
            blocks: out,
        })
    }
}
