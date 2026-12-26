//! Sponge schematic (`.schem`) versions 1–3, gzip-compressed NBT.

use crate::raw::{BlockStateName, WorldError};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use mc_nbt::{Compound, Limits, List, Tag, read_named, write_named};
use std::io::{Read, Write};

/// A decoded schematic: dimensions, palette and one palette index per block (YZX order:
/// index = (y * length + z) * width + x).
#[derive(Clone, Debug)]
pub struct Schematic {
    pub version: i32,
    pub width: u16,
    pub height: u16,
    pub length: u16,
    pub offset: [i32; 3],
    pub palette: Vec<BlockStateName>,
    pub blocks: Vec<u32>,
    /// Block entity compounds (with `Pos` [x,y,z] relative to the schematic origin).
    pub block_entities: Vec<Compound>,
    pub entities: Vec<Compound>,
}

/// Decodes a `.schem` file (gzip or already-decompressed NBT).
pub fn read(bytes: &[u8]) -> Result<Schematic, WorldError> {
    let raw = if bytes.starts_with(&[0x1F, 0x8B]) {
        let mut out = Vec::new();
        GzDecoder::new(bytes).read_to_end(&mut out)?;
        out
    } else {
        bytes.to_vec()
    };
    let root = match read_named(&raw, Limits::DISK)?.1 {
        Tag::Compound(c) => c,
        _ => return Err(WorldError::Format("schematic root is not a compound".into())),
    };
    // v3 wraps everything in "Schematic".
    let s = root.get_compound("Schematic").unwrap_or(&root);
    let version = s.get_i32("Version").unwrap_or(1);
    let dim = |k: &str| -> Result<u16, WorldError> {
        let v = s
            .get_i64(k)
            .ok_or_else(|| WorldError::Format(format!("schematic without {k}")))?;
        u16::try_from(v).map_err(|_| WorldError::Format(format!("invalid schematic {k}: {v}")))
    };
    let (width, height, length) = (dim("Width")?, dim("Height")?, dim("Length")?);
    let offset = match s.get_int_array("Offset") {
        Some([x, y, z]) => [*x, *y, *z],
        _ => [0, 0, 0],
    };

    let (palette_c, data, be_list) = if version >= 3 {
        let blocks = s
            .get_compound("Blocks")
            .ok_or_else(|| WorldError::Format("v3 schematic without Blocks".into()))?;
        (
            blocks.get_compound("Palette"),
            blocks.get_byte_array("Data"),
            blocks.get_list("BlockEntities"),
        )
    } else {
        let be = s.get_list("BlockEntities").or_else(|| s.get_list("TileEntities"));
        (s.get_compound("Palette"), s.get_byte_array("BlockData"), be)
    };
    let palette_c = palette_c.ok_or_else(|| WorldError::Format("schematic without Palette".into()))?;
    let mut palette = vec![BlockStateName::air(); palette_c.len()];
    for (name, idx) in palette_c.iter() {
        let i = idx
            .as_i64()
            .ok_or_else(|| WorldError::Format("palette index not a number".into()))? as usize;
        if i >= palette.len() {
            return Err(WorldError::Format(format!("palette index {i} out of range")));
        }
        palette[i] = BlockStateName::parse(name)?;
    }
    let data = data.ok_or_else(|| WorldError::Format("schematic without block data".into()))?;
    let total = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(length as usize))
        .ok_or_else(|| WorldError::Format("schematic dimensions overflow".into()))?;
    if total > data.len() {
        return Err(WorldError::Format("block data ends early".into()));
    }
    let mut blocks = Vec::with_capacity(total);
    let mut i = 0;
    while blocks.len() < total {
        // VarInt.
        let mut v: u32 = 0;
        let mut shift = 0;
        loop {
            let b = *data
                .get(i)
                .ok_or_else(|| WorldError::Format("block data ends early".into()))? as u8;
            i += 1;
            v |= ((b & 0x7F) as u32) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return Err(WorldError::Format("varint too long".into()));
            }
        }
        if v as usize >= palette.len() {
            return Err(WorldError::Format(format!(
                "block palette index {v} out of range"
            )));
        }
        blocks.push(v);
    }
    let block_entities = be_list
        .map(|l| l.compounds().cloned().collect())
        .unwrap_or_default();
    let entities = s
        .get_list("Entities")
        .map(|l| l.compounds().cloned().collect())
        .unwrap_or_default();
    Ok(Schematic {
        version,
        width,
        height,
        length,
        offset,
        palette,
        blocks,
        block_entities,
        entities,
    })
}

/// Encodes `s` as a gzip-compressed Sponge Schematic v3 NBT file.
pub fn write(s: &Schematic) -> Result<Vec<u8>, WorldError> {
    let mut palette_c = Compound::new();
    for (idx, st) in s.palette.iter().enumerate() {
        palette_c.insert(st.to_string(), Tag::Int(idx as i32));
    }

    let mut data: Vec<i8> = Vec::with_capacity(s.blocks.len());
    for &idx in &s.blocks {
        let mut v = idx;
        loop {
            if v & !0x7F == 0 {
                data.push((v as u8) as i8);
                break;
            }
            data.push((((v & 0x7F) as u8) | 0x80) as i8);
            v >>= 7;
        }
    }

    let mut blocks_c = Compound::new();
    blocks_c.insert("Palette", Tag::Compound(palette_c));
    blocks_c.insert("Data", Tag::ByteArray(data));
    if !s.block_entities.is_empty() {
        let mut list = List::new();
        for be in &s.block_entities {
            list.push(Tag::Compound(be.clone()));
        }
        blocks_c.insert("BlockEntities", Tag::List(list));
    }

    let mut schem_c = Compound::new();
    schem_c.insert("Version", Tag::Int(3));
    schem_c.insert("DataVersion", Tag::Int(4671));
    schem_c.insert("Width", Tag::Short(s.width as i16));
    schem_c.insert("Height", Tag::Short(s.height as i16));
    schem_c.insert("Length", Tag::Short(s.length as i16));
    schem_c.insert("Offset", Tag::IntArray(s.offset.to_vec()));
    schem_c.insert("Blocks", Tag::Compound(blocks_c));
    if !s.entities.is_empty() {
        let mut list = List::new();
        for e in &s.entities {
            list.push(Tag::Compound(e.clone()));
        }
        schem_c.insert("Entities", Tag::List(list));
    }

    let mut root = Compound::new();
    root.insert("Schematic", Tag::Compound(schem_c));
    let mut raw = Vec::new();
    write_named("", &Tag::Compound(root), &mut raw);

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&raw)?;
    Ok(gz.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schem_v3_round_trip() {
        let mut be = Compound::new();
        be.insert("Id", Tag::String("minecraft:sign".into()));
        be.insert("Pos", Tag::IntArray(vec![0, 0, 0]));
        let s = Schematic {
            version: 3,
            width: 2,
            height: 2,
            length: 2,
            offset: [-1, 0, -1],
            palette: vec![
                BlockStateName::air(),
                BlockStateName::parse("oak_stairs[facing=north,half=bottom]").unwrap(),
            ],
            blocks: vec![0, 1, 0, 1, 1, 0, 0, 1],
            block_entities: vec![be.clone()],
            entities: Vec::new(),
        };
        let bytes = write(&s).expect("write schem");
        let back = read(&bytes).expect("read schem");
        assert_eq!(back.version, 3);
        assert_eq!((back.width, back.height, back.length), (2, 2, 2));
        assert_eq!(back.offset, [-1, 0, -1]);
        assert_eq!(back.palette, s.palette);
        assert_eq!(back.blocks, s.blocks);
        assert_eq!(back.block_entities, vec![be]);
    }

    #[test]
    fn schem_rejects_negative_and_oversized_dimensions() {
        let make_raw = |w: i16, h: i16, l: i16| -> Vec<u8> {
            let mut palette = Compound::new();
            palette.insert("minecraft:air", 0i32);
            let mut blocks = Compound::new();
            blocks.insert("Palette", Tag::Compound(palette));
            blocks.insert("Data", Tag::ByteArray(vec![0]));
            let mut schem = Compound::new();
            schem.insert("Version", 3i32);
            schem.insert("Width", w);
            schem.insert("Height", h);
            schem.insert("Length", l);
            schem.insert("Blocks", Tag::Compound(blocks));
            let mut root = Compound::new();
            root.insert("Schematic", Tag::Compound(schem));
            let mut raw = Vec::new();
            write_named("", &Tag::Compound(root), &mut raw);
            raw
        };
        assert!(read(&make_raw(-1, 1, 1)).is_err());
        assert!(read(&make_raw(1000, 1000, 1000)).is_err());
    }
}
