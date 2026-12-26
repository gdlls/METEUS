use std::hash::{Hash, Hasher};

/// A block position in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// The chunk column containing this block.
    pub const fn chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.x >> 4,
            z: self.z >> 4,
        }
    }

    /// Packed form used by the network protocol (`BlockPos#asLong`):
    /// 26 bits x, 26 bits z, 12 bits y.
    pub const fn pack(self) -> i64 {
        ((self.x as i64 & 0x3FF_FFFF) << 38) | ((self.z as i64 & 0x3FF_FFFF) << 12) | (self.y as i64 & 0xFFF)
    }

    pub const fn unpack(v: i64) -> Self {
        Self {
            x: (v >> 38) as i32,
            y: ((v << 52) >> 52) as i32,
            z: ((v << 26) >> 38) as i32,
        }
    }
}

/// A chunk column position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// Hashed as one word: chunk maps are looked up for every block access.
impl Hash for ChunkPos {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_i64(self.pack());
    }
}

impl ChunkPos {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// Vanilla `ChunkPos#toLong` (x in the low 32 bits).
    pub const fn pack(self) -> i64 {
        (self.x as u32 as i64) | ((self.z as u32 as i64) << 32)
    }

    pub const fn unpack(v: i64) -> Self {
        Self {
            x: v as i32,
            z: (v >> 32) as i32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_pos_pack_round_trip() {
        for p in [
            BlockPos::new(0, 0, 0),
            BlockPos::new(-1, -64, -1),
            BlockPos::new(33_554_431, 2047, -33_554_432),
            BlockPos::new(-30_000_000, 319, 29_999_999),
        ] {
            assert_eq!(BlockPos::unpack(p.pack()), p);
        }
        // Value computed with vanilla BlockPos.asLong(1, 2, 3).
        assert_eq!(BlockPos::new(1, 2, 3).pack(), 274_877_919_234);
    }

    #[test]
    fn chunk_pos_pack_round_trip() {
        let c = ChunkPos::new(-5, 7);
        assert_eq!(ChunkPos::unpack(c.pack()), c);
        assert_eq!(BlockPos::new(-1, 0, 16).chunk(), ChunkPos::new(-1, 1));
    }
}
