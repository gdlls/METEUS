//! Slime world format v13 (AdvancedSlimePaper), as written by the METEUS ASP fork.
//!
//! Layout (from `v13SlimeWorldDeSerializer`, which differs from the SLIME_FORMAT text in two
//! places: block light comes before sky light, and the chunk blob starts with a chunk count):
//!
//! ```text
//! u16 magic 0xB10B, u8 version 13, i32 data version, u8 flags (bit0 POI, bit1 block ticks,
//! bit2 fluid ticks), i32 compressed len, i32 len, zstd(chunks), i32 compressed len, i32 len,
//! zstd(extra named compound)
//! chunks: i32 count, then per chunk:
//!   i32 x, i32 z, i32 sections, per section: u8 flags (1 block light, 2 sky light),
//!     [2048 block light], [2048 sky light], i32 len + named compound block_states,
//!     i32 len + named compound biomes
//!   i32 len + heightmaps compound, [POI], [block ticks], [fluid ticks], [unknown flags...],
//!   i32 len + compound {tileEntities: [...]}, i32 len + compound {entities: [...]},
//!   i32 len + compound (chunk extra / PDC)
//! ```

use crate::raw::{RawChunk, RawSection, WorldError, read_paletted_biomes, read_paletted_blocks};
use mc_nbt::{Compound, Limits, List, Tag, TagType, read_named, write_named};

pub const MAGIC: u16 = 0xB10B;
pub const VERSION: u8 = 13;

/// A decoded slime world.
#[derive(Clone, Debug)]
pub struct SlimeWorld {
    pub data_version: i32,
    pub flags: u8,
    pub chunks: Vec<RawChunk>,
    /// World-level extra data (`properties`, PDC, ...).
    pub extra: Compound,
}

struct Cur<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WorldError> {
        if self.p + n > self.b.len() {
            return Err(WorldError::Format(format!(
                "slime data ends early at {} (+{n})",
                self.p
            )));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, WorldError> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, WorldError> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn len(&mut self) -> Result<usize, WorldError> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| WorldError::Format(format!("negative length {n}")))
    }
    /// Reads `i32 len` + named compound (empty bytes = empty compound).
    fn compound(&mut self) -> Result<Compound, WorldError> {
        let n = self.len()?;
        let bytes = self.take(n)?;
        compound_from(bytes)
    }
}

fn compound_from(bytes: &[u8]) -> Result<Compound, WorldError> {
    if bytes.is_empty() {
        return Ok(Compound::new());
    }
    match read_named(bytes, Limits::DISK)?.1 {
        Tag::Compound(c) => Ok(c),
        other => Err(WorldError::Format(format!(
            "expected compound, got {:?}",
            other.tag_type()
        ))),
    }
}

fn zstd_block(c: &mut Cur<'_>) -> Result<Vec<u8>, WorldError> {
    let clen = c.len()?;
    let len = c.len()?;
    let comp = c.take(clen)?;
    let out = zstd::bulk::decompress(comp, len).map_err(WorldError::Io)?;
    if out.len() != len {
        return Err(WorldError::Format(format!("zstd size {} != {len}", out.len())));
    }
    Ok(out)
}

/// Decodes a slime v13 file.
pub fn read(bytes: &[u8]) -> Result<SlimeWorld, WorldError> {
    let mut c = Cur { b: bytes, p: 0 };
    let magic = u16::from_be_bytes(c.take(2)?.try_into().unwrap());
    if magic != MAGIC {
        return Err(WorldError::Format(format!(
            "not a slime file (magic {magic:#06x})"
        )));
    }
    let version = c.u8()?;
    if version != VERSION {
        return Err(WorldError::Format(format!(
            "unsupported slime version {version} (only {VERSION})"
        )));
    }
    let data_version = c.i32()?;
    let flags = c.u8()?;
    let chunk_blob = zstd_block(&mut c)?;
    let extra_blob = zstd_block(&mut c)?;
    let extra = compound_from(&extra_blob)?;
    let chunks = read_chunks(&chunk_blob, flags)?;
    Ok(SlimeWorld {
        data_version,
        flags,
        chunks,
        extra,
    })
}

fn read_chunks(blob: &[u8], flags: u8) -> Result<Vec<RawChunk>, WorldError> {
    let mut c = Cur { b: blob, p: 0 };
    let count = c.len()?;
    let mut chunks = Vec::with_capacity(count.min(65536));
    let unknown_flags = (flags & !0b111).count_ones();
    for _ in 0..count {
        let mut ch = RawChunk {
            x: c.i32()?,
            z: c.i32()?,
            ..Default::default()
        };
        let sections = c.len()?;
        for _ in 0..sections {
            let sflags = c.u8()?;
            let mut s = RawSection::default();
            if sflags & 1 != 0 {
                s.block_light = Some(c.take(2048)?.into());
            }
            if sflags & 2 != 0 {
                s.sky_light = Some(c.take(2048)?.into());
            }
            read_paletted_blocks(&c.compound()?, &mut s)?;
            read_paletted_biomes(&c.compound()?, &mut s);
            ch.sections.push(s);
        }
        ch.heightmaps = c.compound()?;
        if flags & 1 != 0 {
            c.compound()?; // POI
        }
        if flags & 2 != 0 {
            c.compound()?; // block ticks
        }
        if flags & 4 != 0 {
            c.compound()?; // fluid ticks
        }
        for _ in 0..unknown_flags {
            let n = c.len()?;
            c.take(n)?;
        }
        let te = c.compound()?;
        if let Some(l) = te.get_list("tileEntities") {
            ch.block_entities = l.compounds().cloned().collect();
        }
        let en = c.compound()?;
        if let Some(l) = en.get_list("entities") {
            ch.entities = l.compounds().cloned().collect();
        }
        c.compound()?; // chunk extra
        chunks.push(ch);
    }
    if c.p != blob.len() {
        return Err(WorldError::Format(format!(
            "{} trailing bytes after chunks",
            blob.len() - c.p
        )));
    }
    Ok(chunks)
}

fn push_compound(out: &mut Vec<u8>, c: &Compound) {
    if c.is_empty() {
        out.extend_from_slice(&0i32.to_be_bytes());
        return;
    }
    let mut nbt = Vec::new();
    write_named("", &Tag::Compound(c.clone()), &mut nbt);
    out.extend_from_slice(&(nbt.len() as i32).to_be_bytes());
    out.extend_from_slice(&nbt);
}

fn block_states_compound(s: &RawSection) -> Compound {
    let mut palette = List::empty_of(TagType::Compound);
    for st in &s.block_palette {
        let mut entry = Compound::new();
        entry.insert("Name", Tag::String(st.name.clone()));
        if !st.properties.is_empty() {
            let mut props = Compound::new();
            for (k, v) in &st.properties {
                props.insert(k.clone(), Tag::String(v.clone()));
            }
            entry.insert("Properties", Tag::Compound(props));
        }
        palette.push(Tag::Compound(entry));
    }
    let mut c = Compound::new();
    c.insert("palette", Tag::List(palette));
    if !s.block_data.is_empty() {
        c.insert("data", Tag::LongArray(s.block_data.clone()));
    }
    c
}

fn biomes_compound(s: &RawSection) -> Compound {
    let mut palette = List::empty_of(TagType::String);
    for b in &s.biome_palette {
        palette.push(Tag::String(b.clone()));
    }
    let mut c = Compound::new();
    c.insert("palette", Tag::List(palette));
    if !s.biome_data.is_empty() {
        c.insert("data", Tag::LongArray(s.biome_data.clone()));
    }
    c
}

fn write_zstd_block(out: &mut Vec<u8>, raw: &[u8]) -> Result<(), WorldError> {
    let comp = zstd::bulk::compress(raw, 3).map_err(WorldError::Io)?;
    out.extend_from_slice(&(comp.len() as i32).to_be_bytes());
    out.extend_from_slice(&(raw.len() as i32).to_be_bytes());
    out.extend_from_slice(&comp);
    Ok(())
}

/// Encodes `world` as a Slime v13 file readable by [`read`] and ASP.
pub fn write(world: &SlimeWorld) -> Result<Vec<u8>, WorldError> {
    let mut chunk_blob = Vec::new();
    chunk_blob.extend_from_slice(&(world.chunks.len() as i32).to_be_bytes());
    for ch in &world.chunks {
        chunk_blob.extend_from_slice(&ch.x.to_be_bytes());
        chunk_blob.extend_from_slice(&ch.z.to_be_bytes());
        chunk_blob.extend_from_slice(&(ch.sections.len() as i32).to_be_bytes());
        for sec in &ch.sections {
            let mut sflags = 0u8;
            if sec.block_light.as_ref().is_some_and(|b| b.len() == 2048) {
                sflags |= 1;
            }
            if sec.sky_light.as_ref().is_some_and(|b| b.len() == 2048) {
                sflags |= 2;
            }
            chunk_blob.push(sflags);
            if sflags & 1 != 0 {
                chunk_blob.extend_from_slice(sec.block_light.as_ref().unwrap());
            }
            if sflags & 2 != 0 {
                chunk_blob.extend_from_slice(sec.sky_light.as_ref().unwrap());
            }
            push_compound(&mut chunk_blob, &block_states_compound(sec));
            push_compound(&mut chunk_blob, &biomes_compound(sec));
        }
        push_compound(&mut chunk_blob, &ch.heightmaps);

        let mut te = Compound::new();
        if !ch.block_entities.is_empty() {
            let mut list = List::empty_of(TagType::Compound);
            for b in &ch.block_entities {
                list.push(Tag::Compound(b.clone()));
            }
            te.insert("tileEntities", Tag::List(list));
        }
        push_compound(&mut chunk_blob, &te);

        let mut en = Compound::new();
        if !ch.entities.is_empty() {
            let mut list = List::empty_of(TagType::Compound);
            for e in &ch.entities {
                list.push(Tag::Compound(e.clone()));
            }
            en.insert("entities", Tag::List(list));
        }
        push_compound(&mut chunk_blob, &en);

        // Empty chunk extra compound.
        chunk_blob.extend_from_slice(&0i32.to_be_bytes());
    }

    let mut extra_blob = Vec::new();
    if !world.extra.is_empty() {
        write_named("", &Tag::Compound(world.extra.clone()), &mut extra_blob);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC.to_be_bytes());
    out.push(VERSION);
    out.extend_from_slice(&world.data_version.to_be_bytes());
    // Flags: 0 (POI/ticks omitted).
    out.push(0);
    write_zstd_block(&mut out, &chunk_blob)?;
    write_zstd_block(&mut out, &extra_blob)?;
    Ok(out)
}
