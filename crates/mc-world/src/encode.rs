//! Chunk sections, heightmaps and light as sent to clients, per protocol.

use crate::chunk::{Chunk, Dimension, LightArray};
use crate::palette::{Container, ceil_log2, pack_into, packed_index};
use mc_data::blocks::{BlockState, BlockTable};
use std::sync::Arc;

/// Minimal wire writers (kept here so the world layer does not depend on `mc-proto`).
trait Wire {
    fn put_u8(&mut self, v: u8);
    fn put_i16(&mut self, v: i16);
    fn put_i64(&mut self, v: i64);
    fn put_varint(&mut self, v: i32);
}

impl Wire for Vec<u8> {
    fn put_u8(&mut self, v: u8) {
        self.push(v);
    }
    fn put_i16(&mut self, v: i16) {
        self.extend_from_slice(&v.to_be_bytes());
    }
    fn put_i64(&mut self, v: i64) {
        self.extend_from_slice(&v.to_be_bytes());
    }
    fn put_varint(&mut self, v: i32) {
        let mut v = v as u32;
        while v & !0x7F != 0 {
            self.push((v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
        self.push(v as u8);
    }
}

/// Id translation from the server's (26.4.1) ids to one protocol's ids.
pub struct ProtocolTables {
    /// Server block state id -> target id (`None` = identity).
    pub block_remap: Option<Vec<u16>>,
    /// Bits of the target protocol's global block palette.
    pub block_global_bits: u32,
    /// Server biome id -> target biome id.
    pub biome_remap: Vec<u16>,
    pub biome_global_bits: u32,
    /// 1.21.5+: no long-array length prefix in paletted containers.
    pub no_data_length: bool,
    /// 26.1+: sections also count their states with a fluid. Per server state id.
    pub fluids: Option<Arc<Vec<bool>>>,
    /// 26.4+: biomes per block instead of per 4x4x4 cell.
    pub block_biomes: bool,
}

impl ProtocolTables {
    fn block(&self, id: u16) -> u16 {
        match &self.block_remap {
            Some(r) => r.get(id as usize).copied().unwrap_or(0),
            None => id,
        }
    }
    fn biome(&self, id: u16) -> u16 {
        self.biome_remap.get(id as usize).copied().unwrap_or(0)
    }
}

/// Writes one container in the wire format. Block containers use linear palettes up to
/// 4 bits, hash palettes up to 8 bits, then global ids (vanilla `Strategy`); biome
/// containers use linear palettes up to 3 bits (8 with biomes per block), then global ids.
fn write_container(out: &mut Vec<u8>, c: &Container, count: usize, blocks: bool, t: &ProtocolTables) {
    let map = |v: u16| if blocks { t.block(v) } else { t.biome(v) };
    let data_len = |out: &mut Vec<u8>, n: usize| {
        if !t.no_data_length {
            out.put_varint(n as i32);
        }
    };
    match c {
        Container::Single(v) => {
            out.put_u8(0);
            out.put_varint(map(*v) as i32);
            data_len(out, 0);
        }
        Container::Packed { palette, bits, data } => {
            let need = ceil_log2(palette.len());
            let (indirect, wire_bits) = if blocks {
                if need <= 8 {
                    (true, need.max(4))
                } else {
                    (false, t.block_global_bits)
                }
            } else if need <= if t.block_biomes { 8 } else { 3 } {
                (true, need.max(1))
            } else {
                (false, t.biome_global_bits)
            };
            out.put_u8(wire_bits as u8);
            if indirect {
                out.put_varint(palette.len() as i32);
                for &p in palette {
                    out.put_varint(map(p) as i32);
                }
                if *bits as u32 == wire_bits {
                    data_len(out, data.len());
                    for l in data {
                        out.put_i64(*l as i64);
                    }
                } else {
                    let idx: Vec<u16> = (0..count).map(|i| packed_index(*bits, data, i) as u16).collect();
                    let packed = pack_into(&idx, wire_bits);
                    data_len(out, packed.len());
                    packed.iter().for_each(|l| out.put_i64(*l as i64));
                }
            } else {
                let vals: Vec<u16> = (0..count).map(|i| map(c.get(i))).collect();
                let packed = pack_into(&vals, wire_bits);
                data_len(out, packed.len());
                packed.iter().for_each(|l| out.put_i64(*l as i64));
            }
        }
    }
}

/// How many blocks of a section hold a fluid.
fn fluid_count(blocks: &Container, fluids: &[bool]) -> u16 {
    let is_fluid = |v: u16| fluids.get(v as usize).copied().unwrap_or(false);
    match blocks {
        Container::Single(v) => is_fluid(*v) as u16 * 4096,
        Container::Packed { palette, bits, data } => {
            let wet: Vec<bool> = palette.iter().map(|&v| is_fluid(v)).collect();
            if !wet.contains(&true) {
                return 0;
            }
            (0..4096).filter(|&i| wet[packed_index(*bits, data, i)]).count() as u16
        }
    }
}

/// Repeats every biome cell for its 4x4x4 blocks.
fn biomes_per_block(cells: &Container) -> Container {
    let Container::Packed { palette, bits, data } = cells else {
        return cells.clone();
    };
    let of_cell: [u16; 64] = std::array::from_fn(|i| packed_index(*bits, data, i) as u16);
    let of_block: Vec<u16> = (0..4096)
        .map(|i| {
            let (x, z, y) = (i & 15, i >> 4 & 15, i >> 8);
            of_cell[(y >> 2) << 4 | (z >> 2) << 2 | x >> 2]
        })
        .collect();
    let bits = ceil_log2(palette.len()).max(1);
    Container::Packed {
        palette: palette.clone(),
        bits: bits as u8,
        data: pack_into(&of_block, bits),
    }
}

/// The section bytes of a chunk packet.
pub fn encode_sections(chunk: &Chunk, t: &ProtocolTables) -> Vec<u8> {
    let mut out = Vec::with_capacity(chunk.sections.len() * 64);
    for s in &chunk.sections {
        out.put_i16(s.non_air as i16);
        if let Some(fluids) = &t.fluids {
            out.put_i16(fluid_count(&s.blocks, fluids) as i16);
        }
        write_container(&mut out, &s.blocks, 4096, true, t);
        if t.block_biomes {
            write_container(&mut out, &biomes_per_block(&s.biomes), 4096, false, t);
        } else {
            write_container(&mut out, &s.biomes, 64, false, t);
        }
    }
    out
}

/// Heightmap types sent to clients (vanilla `Heightmap.Types` ordinals).
pub const WORLD_SURFACE: i32 = 1;
pub const MOTION_BLOCKING: i32 = 4;
pub const MOTION_BLOCKING_NO_LEAVES: i32 = 5;

/// Client heightmaps: (type, packed 256 heights). `is_leaves` tells leaves blocks apart.
pub fn heightmaps(
    chunk: &Chunk,
    dim: Dimension,
    table: &BlockTable,
    is_leaves: &dyn Fn(BlockState) -> bool,
) -> Vec<(i32, Vec<i64>)> {
    // Bit k of a state's class: it ends the scan of height map k (world surface, motion
    // blocking, motion blocking without leaves).
    let class = |v: u16| -> u8 {
        let st = BlockState(v);
        let info = table.info(st);
        if info.is_air {
            0
        } else if !(info.blocks_motion || info.fluid.is_some()) {
            1
        } else if is_leaves(st) {
            3
        } else {
            7
        }
    };
    let mut maps = [[0u16; 256]; 3];
    // Maps each column still needs.
    let mut missing = [7u8; 256];
    let mut columns = 256;
    let mut classes: Vec<u8> = Vec::new();
    'scan: for (si, s) in chunk.sections.iter().enumerate().rev() {
        if s.non_air == 0 && matches!(s.blocks, Container::Single(_)) {
            continue;
        }
        classes.clear();
        match &s.blocks {
            Container::Single(v) => classes.push(class(*v)),
            Container::Packed { palette, .. } => classes.extend(palette.iter().map(|&v| class(v))),
        }
        for ly in (0..16).rev() {
            let h = (si * 16 + ly + 1) as u16;
            for (xz, need) in missing.iter_mut().enumerate() {
                if *need == 0 {
                    continue;
                }
                let at = match &s.blocks {
                    Container::Single(_) => 0,
                    Container::Packed { bits, data, .. } => packed_index(*bits, data, (ly << 8) | xz),
                };
                let found = classes[at] & *need;
                if found == 0 {
                    continue;
                }
                for (k, map) in maps.iter_mut().enumerate() {
                    if found & (1 << k) != 0 {
                        map[xz] = h;
                    }
                }
                *need &= !found;
                columns -= (*need == 0) as usize;
            }
            if columns == 0 {
                break 'scan;
            }
        }
    }
    let bits = ceil_log2(dim.height() as usize + 1);
    // Index order: x + z * 16, like vanilla Heightmap.
    let pack = |hm: &[u16; 256]| -> Vec<i64> { pack_into(hm, bits).into_iter().map(|l| l as i64).collect() };
    vec![
        (WORLD_SURFACE, pack(&maps[0])),
        (MOTION_BLOCKING, pack(&maps[1])),
        (MOTION_BLOCKING_NO_LEAVES, pack(&maps[2])),
    ]
}

/// Light data of a chunk packet: masks over sections+2 light sections.
pub struct LightOut {
    pub sky_mask: Vec<i64>,
    pub block_mask: Vec<i64>,
    pub empty_sky_mask: Vec<i64>,
    pub empty_block_mask: Vec<i64>,
    pub sky: Vec<LightArray>,
    pub block: Vec<LightArray>,
}

pub fn light(chunk: &Chunk) -> LightOut {
    fn masks(arrays: &[Option<LightArray>]) -> (Vec<i64>, Vec<i64>, Vec<LightArray>) {
        let words = arrays.len().div_ceil(64);
        let mut mask = vec![0i64; words];
        let mut empty = vec![0i64; words];
        let mut data = Vec::new();
        for (i, a) in arrays.iter().enumerate() {
            let word = i / 64;
            let bit = 1i64 << (i % 64);
            match a {
                Some(a) if **a == [0u8; 2048] => empty[word] |= bit,
                Some(a) => {
                    mask[word] |= bit;
                    data.push(a.clone());
                }
                None => {}
            }
        }
        let trim = |mut v: Vec<i64>| -> Vec<i64> {
            while v.last() == Some(&0) {
                v.pop();
            }
            v
        };
        (trim(mask), trim(empty), data)
    }
    let (sky_mask, empty_sky_mask, sky) = masks(&chunk.sky_light);
    let (block_mask, empty_block_mask, block) = masks(&chunk.block_light);
    LightOut {
        sky_mask,
        block_mask,
        empty_sky_mask,
        empty_block_mask,
        sky,
        block,
    }
}
