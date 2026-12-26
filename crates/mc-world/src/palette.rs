//! Paletted containers (vanilla `PalettedContainer`): 4096 block states or 64 biomes per
//! section, stored as a single value or as palette indices packed into longs (entries never
//! straddle two longs, like vanilla `SimpleBitStorage`).

use crate::raw::{WorldError, unpack};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Container {
    Single(u16),
    Packed {
        palette: Vec<u16>,
        bits: u8,
        data: Vec<u64>,
    },
}

/// Vanilla `Mth.ceillog2` for palette sizes (0 for 1).
pub fn ceil_log2(n: usize) -> u32 {
    if n <= 1 {
        0
    } else {
        usize::BITS - (n - 1).leading_zeros()
    }
}

/// `ceil(2^32 / (64 / bits))` per bit width: turns the division by "entries per long" into a
/// multiplication, exact for every index below 2^16 (vanilla `SimpleBitStorage.MAGIC`).
const RECIPROCAL: [u64; 33] = {
    let mut t = [0u64; 33];
    let mut bits = 1;
    while bits <= 32 {
        t[bits] = (1u64 << 32).div_ceil(64 / bits as u64);
        bits += 1;
    }
    t
};

/// Long index and bit shift of entry `i`.
#[inline(always)]
fn locate(bits: u8, i: usize) -> (usize, usize) {
    let long = ((i as u64 * RECIPROCAL[bits as usize]) >> 32) as usize;
    (long, (i - long * (64 / bits as usize)) * bits as usize)
}

/// The packed palette index of entry `i`.
#[inline(always)]
pub(crate) fn packed_index(bits: u8, data: &[u64], i: usize) -> usize {
    let (long, shift) = locate(bits, i);
    ((data[long] >> shift) & ((1u64 << bits) - 1)) as usize
}

/// First position of `v` (compares 16 entries at a time, which vectorizes).
fn find(palette: &[u16], v: u16) -> Option<usize> {
    palette.chunks(16).enumerate().find_map(|(c, chunk)| {
        chunk
            .iter()
            .fold(false, |hit, &p| hit | (p == v))
            .then(|| c * 16 + chunk.iter().position(|&p| p == v).unwrap_or(0))
    })
}

pub(crate) fn pack_into(values: &[u16], bits: u32) -> Vec<u64> {
    let per = (64 / bits) as usize;
    let mut data = vec![0u64; values.len().div_ceil(per)];
    for (i, &v) in values.iter().enumerate() {
        data[i / per] |= (v as u64) << ((i % per) as u32 * bits);
    }
    data
}

impl Container {
    /// Builds the most compact container for `values` (palette in first-seen order).
    pub fn from_values(values: &[u16], min_bits: u32) -> Self {
        let mut palette: Vec<u16> = Vec::new();
        let mut idx = Vec::with_capacity(values.len());
        let mut last = (0u16, usize::MAX);
        for &v in values {
            if last.0 != v || last.1 == usize::MAX {
                let i = find(&palette, v).unwrap_or_else(|| {
                    palette.push(v);
                    palette.len() - 1
                });
                last = (v, i);
            }
            idx.push(last.1 as u16);
        }
        if palette.len() == 1 {
            return Container::Single(palette[0]);
        }
        let bits = ceil_log2(palette.len()).max(min_bits);
        Container::Packed {
            data: pack_into(&idx, bits),
            palette,
            bits: bits as u8,
        }
    }

    /// Reads a vanilla disk container (palette already mapped to ids, packed palette indices).
    pub fn from_disk(
        palette: Vec<u16>,
        data: &[i64],
        count: usize,
        min_bits: u32,
    ) -> Result<Self, WorldError> {
        if palette.len() <= 1 {
            return Ok(Container::Single(palette.first().copied().unwrap_or(0)));
        }
        let bits = ceil_log2(palette.len()).max(min_bits);
        let idx = unpack(data, bits, count, palette.len())?;
        Ok(Container::Packed {
            data: pack_into(&idx, bits),
            palette,
            bits: bits as u8,
        })
    }

    pub fn get(&self, i: usize) -> u16 {
        match self {
            Container::Single(v) => *v,
            Container::Packed { palette, bits, data } => palette[packed_index(*bits, data, i)],
        }
    }

    /// All values (4096 or 64).
    pub fn values(&self, count: usize) -> Vec<u16> {
        (0..count).map(|i| self.get(i)).collect()
    }

    pub fn set(&mut self, i: usize, v: u16, count: usize, min_bits: u32) {
        if self.get(i) == v {
            return;
        }
        if let Container::Packed { palette, bits, data } = self {
            let pi = match find(palette, v) {
                Some(pi) => Some(pi),
                None if palette.len() < (1usize << *bits) => {
                    palette.push(v);
                    Some(palette.len() - 1)
                }
                None => None,
            };
            if let Some(pi) = pi {
                let (long, shift) = locate(*bits, i);
                let mask = ((1u64 << *bits) - 1) << shift;
                data[long] = (data[long] & !mask) | ((pi as u64) << shift);
                return;
            }
        }
        // Grow (or leave single-value): rebuild with the new value.
        let mut vals = self.values(count);
        vals[i] = v;
        *self = Container::from_values(&vals, min_bits);
    }

    /// Distinct values present.
    pub fn palette_len(&self) -> usize {
        match self {
            Container::Single(_) => 1,
            Container::Packed { palette, .. } => palette.len(),
        }
    }
}
