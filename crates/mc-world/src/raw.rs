//! Format-neutral chunk data as stored on disk (vanilla 1.18+ section layout).

use mc_nbt::{Compound, NbtError, Tag};
use std::fmt;

/// A block state by name, e.g. `minecraft:oak_stairs[facing=north,half=bottom]`.
/// Properties are kept in the order stored (vanilla writes them sorted by name).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockStateName {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

impl BlockStateName {
    pub fn air() -> Self {
        Self {
            name: "minecraft:air".into(),
            properties: Vec::new(),
        }
    }

    /// Parses a palette entry `{Name: "...", Properties: {k: "v"}}`.
    pub fn from_palette_entry(c: &Compound) -> Result<Self, WorldError> {
        let name = c
            .get_str("Name")
            .ok_or_else(|| WorldError::Format("palette entry without Name".into()))?;
        let mut properties: Vec<(String, String)> = c
            .get_compound("Properties")
            .map(|p| {
                p.iter()
                    .filter_map(|(k, v)| Some((k.to_owned(), v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        properties.sort();
        Ok(Self {
            name: normalize_name(name),
            properties,
        })
    }

    /// Parses the string form used by Sponge schematics and commands.
    pub fn parse(text: &str) -> Result<Self, WorldError> {
        let (name, props) = match text.split_once('[') {
            Some((n, rest)) => {
                let body = rest
                    .strip_suffix(']')
                    .ok_or_else(|| WorldError::Format(format!("bad block state {text:?}")))?;
                (n, body)
            }
            None => (text, ""),
        };
        let mut properties = Vec::new();
        for kv in props.split(',').filter(|s| !s.is_empty()) {
            let (k, v) = kv
                .split_once('=')
                .ok_or_else(|| WorldError::Format(format!("bad block state {text:?}")))?;
            properties.push((k.trim().to_owned(), v.trim().to_owned()));
        }
        properties.sort();
        Ok(Self {
            name: normalize_name(name.trim()),
            properties,
        })
    }
}

fn normalize_name(n: &str) -> String {
    if n.contains(':') {
        n.to_owned()
    } else {
        format!("minecraft:{n}")
    }
}

impl fmt::Display for BlockStateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)?;
        if !self.properties.is_empty() {
            f.write_str("[")?;
            for (i, (k, v)) in self.properties.iter().enumerate() {
                if i > 0 {
                    f.write_str(",")?;
                }
                write!(f, "{k}={v}")?;
            }
            f.write_str("]")?;
        }
        Ok(())
    }
}

/// One 16×16×16 section as stored: palette plus packed indices (vanilla "block_states").
#[derive(Clone, Debug, Default)]
pub struct RawSection {
    /// Section Y index (`y >> 4`), when the format records it.
    pub y: Option<i32>,
    pub block_palette: Vec<BlockStateName>,
    /// Packed palette indices; empty when the palette has one entry.
    pub block_data: Vec<i64>,
    pub biome_palette: Vec<String>,
    pub biome_data: Vec<i64>,
    pub block_light: Option<Box<[u8]>>,
    pub sky_light: Option<Box<[u8]>>,
}

impl RawSection {
    /// Bits per entry used by vanilla for a block palette of `n` entries (minimum 4,
    /// direct global ids above 8 bits are not used on disk).
    pub fn block_bits(n: usize) -> u32 {
        if n <= 1 {
            0
        } else {
            (usize::BITS - (n - 1).leading_zeros()).max(4)
        }
    }

    /// Palette index of each of the 4096 blocks (YZX order). Errors on inconsistent data.
    pub fn block_indices(&self) -> Result<Vec<u16>, WorldError> {
        let n = self.block_palette.len();
        if n <= 1 {
            return Ok(vec![0; 4096]);
        }
        let bits = Self::block_bits(n);
        unpack(&self.block_data, bits, 4096, n)
    }

    /// Number of blocks for each palette entry.
    pub fn block_counts(&self) -> Result<Vec<u32>, WorldError> {
        let mut counts = vec![0u32; self.block_palette.len().max(1)];
        for i in self.block_indices()? {
            counts[i as usize] += 1;
        }
        Ok(counts)
    }
}

/// Unpacks `count` entries of `bits` each from vanilla's padded long array (entries never
/// straddle two longs since 1.16).
pub fn unpack(data: &[i64], bits: u32, count: usize, palette_len: usize) -> Result<Vec<u16>, WorldError> {
    let per_long = (64 / bits) as usize;
    let need = count.div_ceil(per_long);
    if data.len() < need {
        return Err(WorldError::Format(format!(
            "packed data too short: {} longs, need {need}",
            data.len()
        )));
    }
    let mask = (1u64 << bits) - 1;
    let mut out = Vec::with_capacity(count);
    'outer: for &l in data {
        let l = l as u64;
        for j in 0..per_long {
            if out.len() == count {
                break 'outer;
            }
            let v = ((l >> (j as u32 * bits)) & mask) as usize;
            if v >= palette_len {
                return Err(WorldError::Format(format!(
                    "palette index {v} out of range {palette_len}"
                )));
            }
            out.push(v as u16);
        }
    }
    Ok(out)
}

/// One chunk column as stored on disk.
#[derive(Clone, Debug, Default)]
pub struct RawChunk {
    pub x: i32,
    pub z: i32,
    /// Sections from the lowest stored section upwards.
    pub sections: Vec<RawSection>,
    pub heightmaps: Compound,
    pub block_entities: Vec<Compound>,
    pub entities: Vec<Compound>,
    /// Anvil chunk status (`minecraft:full`, ...) when present.
    pub status: Option<String>,
}

#[derive(Debug)]
pub enum WorldError {
    Io(std::io::Error),
    Nbt(NbtError),
    Format(String),
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorldError::Io(e) => write!(f, "I/O error: {e}"),
            WorldError::Nbt(e) => write!(f, "NBT error: {e}"),
            WorldError::Format(m) => write!(f, "format error: {m}"),
        }
    }
}

impl std::error::Error for WorldError {}

impl From<std::io::Error> for WorldError {
    fn from(e: std::io::Error) -> Self {
        WorldError::Io(e)
    }
}

impl From<NbtError> for WorldError {
    fn from(e: NbtError) -> Self {
        WorldError::Nbt(e)
    }
}

/// Reads the vanilla `block_states` / `biomes` paletted compound of a section.
pub(crate) fn read_paletted_blocks(c: &Compound, s: &mut RawSection) -> Result<(), WorldError> {
    if let Some(p) = c.get_list("palette") {
        for e in p.compounds() {
            s.block_palette.push(BlockStateName::from_palette_entry(e)?);
        }
    }
    if s.block_palette.is_empty() {
        s.block_palette.push(BlockStateName::air());
    }
    s.block_data = c.get_long_array("data").map(<[i64]>::to_vec).unwrap_or_default();
    Ok(())
}

pub(crate) fn read_paletted_biomes(c: &Compound, s: &mut RawSection) {
    if let Some(p) = c.get_list("palette") {
        s.biome_palette = p.strings().map(str::to_owned).collect();
    }
    s.biome_data = c.get_long_array("data").map(<[i64]>::to_vec).unwrap_or_default();
}

pub(crate) fn light_array(t: Option<&Tag>) -> Option<Box<[u8]>> {
    match t? {
        Tag::ByteArray(v) if v.len() == 2048 => Some(v.iter().map(|&b| b as u8).collect()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_and_unpack() {
        assert_eq!(RawSection::block_bits(1), 0);
        assert_eq!(RawSection::block_bits(2), 4);
        assert_eq!(RawSection::block_bits(17), 5);
        // 5 bits: 12 entries per long.
        let mut l: u64 = 0;
        for j in 0..12u64 {
            l |= (j % 17) << (j * 5);
        }
        let v = unpack(&[l as i64], 5, 12, 17).unwrap();
        assert_eq!(v, (0..12).collect::<Vec<u16>>());
    }

    #[test]
    fn parse_state_names() {
        let s = BlockStateName::parse("oak_stairs[half=bottom,facing=north]").unwrap();
        assert_eq!(s.to_string(), "minecraft:oak_stairs[facing=north,half=bottom]");
        assert_eq!(
            BlockStateName::parse("minecraft:stone").unwrap().to_string(),
            "minecraft:stone"
        );
    }
}
