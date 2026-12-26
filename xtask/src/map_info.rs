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

/// Package terrain only. No account data, dropped entities or mutable runtime files are copied.
pub fn bake_pvp(root: &Path, args: &[String]) -> Result<()> {
    let [schem, dir] = args else {
        anyhow::bail!("usage: cargo xtask bake-pvp <POT.schem> <uhc dir>");
    };
    let data = root.join("data");
    let table = BlockTable::load(&data)?;
    let vd = VersionData::load(&data, mc_data::REFERENCE_PROTOCOL)?;
    let biomes = vd.synced("minecraft:worldgen/biome").context("biomes")?;
    let names: Vec<_> = biomes.entries.iter().map(|(name, _)| name.clone()).collect();
    let biome_of = |name: &str| biomes.index_of(name).map(|i| i as u16);
    let plains = biome_of("minecraft:plains").context("plains")?;
    let save = |template: Template| -> Result<()> {
        anyhow::ensure!(
            template.unknown_blocks == 0,
            "{} unknown blocks",
            template.unknown_blocks
        );
        let mut world = template.instantiate().to_slime(&table, &names, 4671);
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
    };
    let mut sc = mc_world::schem::read(&std::fs::read(schem)?)?;
    // 1.21.9 distinguished iron and copper chains. Preserve axis and waterlogging.
    for state in &mut sc.palette {
        if state.name == "minecraft:chain" {
            state.name = "minecraft:iron_chain".into();
        }
    }
    let origin = [-(sc.width as i32 / 2), 64, -(sc.length as i32 / 2)];
    save(Template::from_schematic(
        "POT",
        &sc,
        origin,
        Dimension::OVERWORLD,
        &table,
        plains,
    ))?;
    let mut raw = mc_world::anvil::read_dimension(Path::new(dir))?;
    raw.retain(|c| c.status.as_deref() == Some("minecraft:full"));
    anyhow::ensure!(!raw.is_empty(), "no full UHC chunks");
    let template = Template::from_raw("uhc_world", &raw, Dimension::OVERWORLD, &table, &biome_of, plains)?;
    drop(raw);
    save(template)
}
