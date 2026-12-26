//! `cargo xtask map-info <map name | anvil dimension dir> [--full-only]`
//!
//! Loads a map the way the server does (convert + light) and reports chunk counts, timings
//! and approximate memory, e.g. for the UHC world bake.

use anyhow::{Context, Result};
use mc_data::VersionData;
use mc_data::blocks::BlockTable;
use mc_world::chunk::{Dimension, Template};
use mc_world::palette::Container;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let target = args
        .first()
        .context("usage: map-info <map | anvil dir> [--full-only]")?;
    let full_only = args.iter().any(|a| a == "--full-only");
    let data = root.join("data");
    let t0 = Instant::now();
    let table = BlockTable::load(&data)?;
    let vd = VersionData::load(&data, mc_data::REFERENCE_PROTOCOL)?;
    let biomes = vd.synced("minecraft:worldgen/biome").context("biomes")?.clone();
    let biome_of = |n: &str| biomes.index_of(n).map(|i| i as u16);
    let plains = biome_of("minecraft:plains").unwrap_or(0);
    let lt = mc_world::light::LightTable::new(&table);
    println!("tables: {:?}", t0.elapsed());

    let t1 = Instant::now();
    let dir = PathBuf::from(target);
    let raw = if dir.join("region").is_dir() {
        let mut raw = mc_world::anvil::read_dimension(&dir)?;
        if full_only {
            raw.retain(|c| c.status.as_deref() == Some("minecraft:full"));
        }
        raw
    } else {
        mc_world::slime::read(&std::fs::read(
            root.join("content/maps").join(format!("{target}.slime")),
        )?)?
        .chunks
    };
    println!("read {} chunks: {:?}", raw.len(), t1.elapsed());
    let t2 = Instant::now();
    let mut t = Template::from_raw(target, &raw, Dimension::OVERWORLD, &table, &biome_of, plains)?;
    drop(raw);
    println!(
        "convert: {:?} ({} unknown states)",
        t2.elapsed(),
        t.unknown_blocks
    );
    let t3 = Instant::now();
    mc_world::light::light_template(&mut t, &lt);
    println!("light: {:?}", t3.elapsed());

    let mut bytes = 0usize;
    let mut sections = 0usize;
    let mut seen = std::collections::HashSet::new();
    for c in t.chunks.values() {
        for s in &c.sections {
            sections += 1;
            bytes += 64;
            if let Container::Packed { palette, data, .. } = &s.blocks {
                bytes += palette.len() * 2 + data.len() * 8;
            }
            if let Container::Packed { palette, data, .. } = &s.biomes {
                bytes += palette.len() * 2 + data.len() * 8;
            }
        }
        for a in c.sky_light.iter().chain(c.block_light.iter()).flatten() {
            if seen.insert(std::sync::Arc::as_ptr(a) as usize) {
                bytes += 2048;
            }
        }
    }
    println!(
        "{} chunks, {sections} sections, about {:.1} MB in memory (blocks+biomes+light)",
        t.chunks.len(),
        bytes as f64 / 1e6
    );
    Ok(())
}

/// What the map bakes share: the block table and the biomes of the reference version.
struct Bake {
    table: BlockTable,
    biomes: mc_data::SyncedRegistry,
    names: Vec<String>,
    plains: u16,
}

impl Bake {
    fn load(root: &Path) -> Result<Self> {
        let data = root.join("data");
        let vd = VersionData::load(&data, mc_data::REFERENCE_PROTOCOL)?;
        let biomes = vd.synced("minecraft:worldgen/biome").context("biomes")?.clone();
        Ok(Self {
            table: BlockTable::load(&data)?,
            names: biomes.entries.iter().map(|(name, _)| name.clone()).collect(),
            plains: biomes.index_of("minecraft:plains").context("plains")? as u16,
            biomes,
        })
    }

    /// The schematic as the PvP lobby and POT generators place it: centred on x/z, from y 64 up.
    fn schematic(&self, name: &str, file: &Path) -> Result<Template> {
        let mut sc = mc_world::schem::read(&std::fs::read(file)?)?;
        // 1.21.9 distinguished iron and copper chains. Preserve axis and waterlogging.
        for state in &mut sc.palette {
            if state.name == "minecraft:chain" {
                state.name = "minecraft:iron_chain".into();
            }
        }
        for state in &sc.palette {
            if self.table.state(&state.name, &state.properties).is_none() {
                println!("unknown state: {state:?}");
            }
        }
        let origin = [-(sc.width as i32 / 2), 64, -(sc.length as i32 / 2)];
        println!(
            "{name} · {}x{}x{} at {origin:?} · {} block entities",
            sc.width,
            sc.height,
            sc.length,
            sc.block_entities.len()
        );
        Ok(Template::from_schematic(
            name,
            &sc,
            origin,
            Dimension::OVERWORLD,
            &self.table,
            self.plains,
        ))
    }

    /// Packages terrain only. No account data, dropped entities or mutable runtime files.
    fn save(&self, root: &Path, template: Template) -> Result<()> {
        anyhow::ensure!(
            template.unknown_blocks == 0,
            "{} unknown blocks",
            template.unknown_blocks
        );
        let mut world = template.instantiate().to_slime(&self.table, &self.names, 4671);
        for chunk in &mut world.chunks {
            chunk.entities.clear();
        }
        let bytes = mc_world::slime::write(&world)?;
        let path = root.join("content/maps").join(format!("{}.slime", template.name));
        println!(
            "{} · {} chunks · {} bytes",
            template.name,
            world.chunks.len(),
            bytes.len()
        );
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

/// `bake-schem <map name> <file.schem> [--compare]`: a schematic as a content map. `--compare`
/// writes nothing and counts the blocks in which the packaged map differs.
pub fn bake_schem(root: &Path, args: &[String]) -> Result<()> {
    let (Some(name), Some(file)) = (args.first(), args.get(1)) else {
        anyhow::bail!("usage: cargo xtask bake-schem <map name> <file.schem> [--compare]");
    };
    let bake = Bake::load(root)?;
    let fresh = bake.schematic(name, Path::new(file))?;
    if !args.iter().any(|a| a == "--compare") {
        return bake.save(root, fresh);
    }
    let raw = mc_world::slime::read(&std::fs::read(
        root.join("content/maps").join(format!("{name}.slime")),
    )?)?;
    let biome_of = |n: &str| bake.biomes.index_of(n).map(|i| i as u16);
    let old = Template::from_raw(
        name,
        &raw.chunks,
        Dimension::OVERWORLD,
        &bake.table,
        &biome_of,
        bake.plains,
    )?
    .instantiate();
    let new = fresh.instantiate();
    let mut chunks: Vec<_> = old.chunks.keys().chain(new.chunks.keys()).copied().collect();
    chunks.sort_by_key(|p| (p.x, p.z));
    chunks.dedup();
    let (mut same, mut differ) = (0u64, 0u64);
    for cp in chunks {
        for y in -64..320 {
            for i in 0..256 {
                let (x, z) = (cp.x * 16 + (i & 15), cp.z * 16 + (i >> 4));
                let (a, b) = (old.block(x, y, z), new.block(x, y, z));
                if a != b {
                    differ += 1;
                    if differ <= 10 {
                        println!(
                            "{x} {y} {z}: {} -> {}",
                            bake.table.state_name(a),
                            bake.table.state_name(b)
                        );
                    }
                } else if a != mc_data::blocks::BlockState::AIR {
                    same += 1;
                }
            }
        }
    }
    println!("{name}: {same} blocks agree, {differ} differ");
    Ok(())
}

pub fn bake_pvp(root: &Path, args: &[String]) -> Result<()> {
    let [schem, dir] = args else {
        anyhow::bail!("usage: cargo xtask bake-pvp <POT.schem> <uhc dir>");
    };
    let bake = Bake::load(root)?;
    bake.save(root, bake.schematic("POT", Path::new(schem))?)?;
    let mut raw = mc_world::anvil::read_dimension(Path::new(dir))?;
    raw.retain(|c| c.status.as_deref() == Some("minecraft:full"));
    anyhow::ensure!(!raw.is_empty(), "no full UHC chunks");
    let biome_of = |n: &str| bake.biomes.index_of(n).map(|i| i as u16);
    let template = Template::from_raw(
        "uhc_world",
        &raw,
        Dimension::OVERWORLD,
        &bake.table,
        &biome_of,
        bake.plains,
    )?;
    drop(raw);
    bake.save(root, template)
}
