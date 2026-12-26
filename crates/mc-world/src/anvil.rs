//! Anvil region files (`r.X.Z.mca`) with 1.18+ chunk NBT, and 1.17+ entity regions.

use crate::raw::{RawChunk, RawSection, WorldError, light_array, read_paletted_biomes, read_paletted_blocks};
use flate2::read::{GzDecoder, ZlibDecoder};
use mc_nbt::{Compound, Limits, Tag, read_named};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Decompresses one chunk payload (`compression` byte + data) to raw NBT bytes.
fn decompress(kind: u8, data: &[u8], external: Option<&Path>) -> Result<Vec<u8>, WorldError> {
    let owned;
    let data = if kind & 0x80 != 0 {
        // Stored in an external .mcc file.
        let p = external.ok_or_else(|| WorldError::Format("external chunk without path".into()))?;
        owned = std::fs::read(p)?;
        &owned[..]
    } else {
        data
    };
    let mut out = Vec::new();
    match kind & 0x7F {
        1 => {
            GzDecoder::new(data).read_to_end(&mut out)?;
        }
        2 => {
            ZlibDecoder::new(data).read_to_end(&mut out)?;
        }
        3 => out.extend_from_slice(data),
        k => return Err(WorldError::Format(format!("unsupported chunk compression {k}"))),
    }
    Ok(out)
}

/// Reads every chunk NBT compound stored in one region file.
pub fn read_region_compounds(path: &Path) -> Result<Vec<Compound>, WorldError> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 8192 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for i in 0..1024 {
        let e = u32::from_be_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        let (offset, sectors) = ((e >> 8) as usize * 4096, (e & 0xFF) as usize);
        if offset == 0 || sectors == 0 {
            continue;
        }
        if offset + 5 > bytes.len() {
            return Err(WorldError::Format(format!(
                "{}: chunk {i} offset past end",
                path.display()
            )));
        }
        let len = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        if len == 0 {
            continue;
        }
        let kind = bytes[offset + 4];
        let data = bytes
            .get(offset + 5..offset + 4 + len)
            .ok_or_else(|| WorldError::Format(format!("{}: chunk {i} length past end", path.display())))?;
        let ext: Option<PathBuf> = if kind & 0x80 != 0 {
            let (rx, rz) = region_coords(path).unwrap_or((0, 0));
            let (cx, cz) = (rx * 32 + (i % 32) as i32, rz * 32 + (i / 32) as i32);
            Some(path.with_file_name(format!("c.{cx}.{cz}.mcc")))
        } else {
            None
        };
        let raw = decompress(kind, data, ext.as_deref())?;
        match read_named(&raw, Limits::DISK)?.1 {
            Tag::Compound(c) => out.push(c),
            _ => return Err(WorldError::Format("chunk root is not a compound".into())),
        }
    }
    Ok(out)
}

fn region_coords(path: &Path) -> Option<(i32, i32)> {
    let name = path.file_name()?.to_str()?;
    let mut it = name.strip_prefix("r.")?.strip_suffix(".mca")?.split('.');
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// Converts a 1.18+ chunk compound to a [`RawChunk`].
pub fn chunk_from_compound(c: &Compound) -> Result<RawChunk, WorldError> {
    let mut ch = RawChunk {
        x: c.get_i32("xPos").unwrap_or(0),
        z: c.get_i32("zPos").unwrap_or(0),
        status: c.get_str("Status").map(str::to_owned),
        ..Default::default()
    };
    if let Some(sections) = c.get_list("sections") {
        let mut v: Vec<RawSection> = Vec::new();
        for s in sections.compounds() {
            let mut rs = RawSection {
                y: s.get_i32("Y"),
                ..Default::default()
            };
            match s.get_compound("block_states") {
                Some(bs) => read_paletted_blocks(bs, &mut rs)?,
                None => rs.block_palette.push(crate::raw::BlockStateName::air()),
            }
            if let Some(b) = s.get_compound("biomes") {
                read_paletted_biomes(b, &mut rs);
            }
            rs.block_light = light_array(s.get("BlockLight"));
            rs.sky_light = light_array(s.get("SkyLight"));
            v.push(rs);
        }
        v.sort_by_key(|s| s.y.unwrap_or(0));
        ch.sections = v;
    }
    if let Some(h) = c.get_compound("Heightmaps") {
        ch.heightmaps = h.clone();
    }
    if let Some(l) = c.get_list("block_entities") {
        ch.block_entities = l.compounds().cloned().collect();
    }
    Ok(ch)
}

/// Reads a whole Anvil dimension folder: `region/*.mca` and, if present, `entities/*.mca`
/// (1.17+ entity storage, attached to the matching chunk).
pub fn read_dimension(dir: &Path) -> Result<Vec<RawChunk>, WorldError> {
    let mut chunks: Vec<RawChunk> = Vec::new();
    for p in region_files(&dir.join("region"))? {
        for c in read_region_compounds(&p)? {
            chunks.push(chunk_from_compound(&c)?);
        }
    }
    let entities_dir = dir.join("entities");
    if entities_dir.is_dir() {
        let mut index = std::collections::HashMap::new();
        for (i, ch) in chunks.iter().enumerate() {
            index.insert((ch.x, ch.z), i);
        }
        for p in region_files(&entities_dir)? {
            for c in read_region_compounds(&p)? {
                let pos = c
                    .get_int_array("Position")
                    .filter(|a| a.len() == 2)
                    .map(|a| (a[0], a[1]));
                let ents: Vec<Compound> = c
                    .get_list("Entities")
                    .map(|l| l.compounds().cloned().collect())
                    .unwrap_or_default();
                if let Some(&i) = pos.and_then(|p| index.get(&p)) {
                    chunks[i].entities.extend(ents);
                }
            }
        }
    }
    Ok(chunks)
}

fn region_files(dir: &Path) -> Result<Vec<PathBuf>, WorldError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "mca"))
        .collect();
    v.sort();
    Ok(v)
}
