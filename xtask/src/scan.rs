//! `cargo xtask scan-maps [--uhc <dimension dir>] [--all]`
//!
//! Inventories what the content maps contain so the rewrite implements exactly the block,
//! block-entity and entity behaviour that is used (plan §5.1). Writes
//! `docs/scope/map-scan.json` and `docs/scope/map-scan.md`.

use anyhow::{Context, Result};
use mc_world::{RawChunk, anvil, schem, slime};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize)]
struct MapReport {
    source: String,
    chunks: usize,
    /// Block name (no properties) -> block count.
    blocks: BTreeMap<String, u64>,
    /// Full state string -> block count.
    states: BTreeMap<String, u64>,
    block_entities: BTreeMap<String, u64>,
    entities: BTreeMap<String, u64>,
    /// Sections carrying stored light / total sections.
    sections_with_light: usize,
    sections: usize,
    errors: Vec<String>,
    notes: Vec<String>,
}

fn id_of(c: &mc_nbt::Compound) -> String {
    c.get_str("id")
        .or_else(|| c.get_str("Id"))
        .unwrap_or("?")
        .to_owned()
}

fn add_chunks(r: &mut MapReport, chunks: &[RawChunk]) {
    r.chunks += chunks.len();
    for ch in chunks {
        for s in &ch.sections {
            r.sections += 1;
            if s.block_light.is_some() || s.sky_light.is_some() {
                r.sections_with_light += 1;
            }
            match s.block_counts() {
                Ok(counts) => {
                    for (i, n) in counts.iter().enumerate() {
                        if *n == 0 {
                            continue;
                        }
                        let st = &s.block_palette[i];
                        *r.blocks.entry(st.name.clone()).or_default() += *n as u64;
                        *r.states.entry(st.to_string()).or_default() += *n as u64;
                    }
                }
                Err(e) => r.errors.push(format!("chunk {},{}: {e}", ch.x, ch.z)),
            }
        }
        for be in &ch.block_entities {
            *r.block_entities.entry(id_of(be)).or_default() += 1;
        }
        for e in &ch.entities {
            *r.entities.entry(id_of(e)).or_default() += 1;
        }
    }
}

fn scan_slime(path: &Path) -> MapReport {
    let mut r = MapReport {
        source: path.display().to_string(),
        ..Default::default()
    };
    match std::fs::read(path)
        .map_err(mc_world::WorldError::from)
        .and_then(|b| slime::read(&b))
    {
        Ok(w) => add_chunks(&mut r, &w.chunks),
        Err(e) => r.errors.push(e.to_string()),
    }
    r
}

fn scan_schem(path: &Path) -> MapReport {
    let mut r = MapReport {
        source: path.display().to_string(),
        ..Default::default()
    };
    match std::fs::read(path)
        .map_err(mc_world::WorldError::from)
        .and_then(|b| schem::read(&b))
    {
        Ok(s) => {
            let mut counts = vec![0u64; s.palette.len()];
            for &b in &s.blocks {
                counts[b as usize] += 1;
            }
            for (i, n) in counts.into_iter().enumerate().filter(|(_, n)| *n > 0) {
                *r.blocks.entry(s.palette[i].name.clone()).or_default() += n;
                *r.states.entry(s.palette[i].to_string()).or_default() += n;
            }
            for be in &s.block_entities {
                *r.block_entities.entry(id_of(be)).or_default() += 1;
            }
            for e in &s.entities {
                *r.entities.entry(id_of(e)).or_default() += 1;
            }
            r.chunks = (s.width as usize).div_ceil(16) * (s.length as usize).div_ceil(16);
        }
        Err(e) => r.errors.push(e.to_string()),
    }
    r
}

fn scan_anvil(dir: &Path) -> MapReport {
    let mut r = MapReport {
        source: dir.display().to_string(),
        ..Default::default()
    };
    match anvil::read_dimension(dir) {
        Ok(chunks) => {
            let full = chunks
                .iter()
                .filter(|c| c.status.as_deref() == Some("minecraft:full"))
                .count();
            // Only FULL chunks are playable content; the rest is the generation halo
            // (terrain without features) outside the border margin.
            r.notes.push(format!(
                "{full} FULL chunks used, {} non-FULL halo chunks ignored",
                chunks.len() - full
            ));
            let full_chunks: Vec<RawChunk> = chunks
                .into_iter()
                .filter(|c| c.status.as_deref() == Some("minecraft:full"))
                .collect();
            add_chunks(&mut r, &full_chunks);
        }
        Err(e) => r.errors.push(e.to_string()),
    }
    r
}

fn is_constant(s: &str) -> bool {
    s.len() > 1 && s.bytes().any(|b| b.is_ascii_uppercase()) && !s.bytes().any(|b| b.is_ascii_lowercase())
}

/// Map names referenced by content files: JSON string values, YAML values and file stems.
fn referenced_names(content: &Path) -> Result<BTreeSet<String>> {
    fn walk(dir: &Path, top_maps: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            if p.is_dir() {
                // The map files themselves, arenas parked as unfinished, and message bundles
                // (display names) are not references.
                if p == top_maps
                    || p.file_name()
                        .is_some_and(|n| n == "unfinished-arenas" || n == "Languages")
                {
                    continue;
                }
                walk(&p, top_maps, out)?;
            } else if p.file_name().is_some_and(|n| n != "inventory.json") {
                // inventory.json is the import tool's listing of every source map.
                out.push(p);
            }
        }
        Ok(())
    }
    fn json_strings(v: &serde_json::Value, out: &mut BTreeSet<String>) {
        match v {
            // ALL-CAPS strings are enum constants (biomes, materials), not map names.
            serde_json::Value::String(s) if !is_constant(s) => {
                out.insert(s.to_lowercase());
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| json_strings(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| json_strings(x, out)),
            _ => {}
        }
    }
    let mut files = Vec::new();
    walk(content, &content.join("maps"), &mut files)?;
    let mut names = BTreeSet::new();
    for f in files {
        if let Some(stem) = f.file_stem().and_then(|s| s.to_str()) {
            names.insert(stem.to_lowercase());
        }
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ext {
            "json" => {
                let text = std::fs::read_to_string(&f).with_context(|| f.display().to_string())?;
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    json_strings(&v, &mut names);
                }
            }
            "yml" | "yaml" => {
                let text = std::fs::read_to_string(&f).with_context(|| f.display().to_string())?;
                for line in text.lines() {
                    let t = line.trim();
                    let v = t
                        .strip_prefix("- ")
                        .or_else(|| t.split_once(": ").map(|(_, v)| v));
                    if let Some(v) = v.filter(|v| !is_constant(v.trim())) {
                        names.insert(v.trim().trim_matches(|c| c == '"' || c == '\'').to_lowercase());
                    }
                }
            }
            _ => {}
        }
    }
    Ok(names)
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let mut uhc: Option<PathBuf> = None;
    let mut all = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--uhc" => uhc = it.next().map(PathBuf::from),
            "--all" => all = true,
            other => anyhow::bail!("unknown argument {other}"),
        }
    }
    let content = root.join("content");
    let referenced = referenced_names(&content)?;
    let mut maps: Vec<PathBuf> = std::fs::read_dir(content.join("maps"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "slime"))
        .collect();
    maps.sort();

    let mut reports: BTreeMap<String, MapReport> = BTreeMap::new();
    let mut unreferenced = Vec::new();
    for p in &maps {
        let stem = p.file_stem().unwrap().to_string_lossy().to_string();
        if !all && !referenced.contains(&stem.to_lowercase()) {
            unreferenced.push(stem);
            continue;
        }
        reports.insert(stem, scan_slime(p));
    }
    for s in ["lobby.schem", "POT.schem"] {
        let p = root.join("platform/pvp/src/main/resources").join(s);
        if p.exists() {
            reports.insert(format!("schem:{s}"), scan_schem(&p));
        }
    }
    if let Some(dir) = uhc {
        reports.insert("anvil:uhc_world".into(), scan_anvil(&dir));
    }

    let out_dir = root.join("docs/scope");
    std::fs::create_dir_all(&out_dir)?;
    std::fs::write(
        out_dir.join("map-scan.json"),
        serde_json::to_string_pretty(&reports)?,
    )?;
    std::fs::write(out_dir.join("map-scan.md"), summary(&reports, &unreferenced))?;
    let errors: usize = reports.values().map(|r| r.errors.len()).sum();
    println!(
        "scanned {} sources ({} slime maps referenced, {} unreferenced skipped), {} errors -> docs/scope/",
        reports.len(),
        reports.keys().filter(|k| !k.contains(':')).count(),
        unreferenced.len(),
        errors
    );
    Ok(())
}

/// Blocks whose behaviour needs real simulation (ticks, power, flow) — reported per map.
const DYNAMIC: &[&str] = &[
    "water",
    "lava",
    "redstone_wire",
    "repeater",
    "comparator",
    "redstone_torch",
    "redstone_wall_torch",
    "lever",
    "piston",
    "sticky_piston",
    "observer",
    "dispenser",
    "dropper",
    "hopper",
    "tnt",
    "tripwire",
    "tripwire_hook",
    "daylight_detector",
    "target",
    "note_block",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "sculk_shrieker",
    "spawner",
    "trial_spawner",
    "vault",
    "furnace",
    "blast_furnace",
    "smoker",
    "brewing_stand",
    "fire",
    "soul_fire",
    "sand",
    "red_sand",
    "gravel",
    "anvil",
    "chipped_anvil",
    "damaged_anvil",
    "pointed_dripstone",
    "powder_snow",
    "scaffolding",
    "bubble_column",
    "kelp",
    "sugar_cane",
    "cactus",
    "bamboo",
    "wheat",
    "carrots",
    "potatoes",
    "beetroots",
    "farmland",
    "crafter",
    "copper_bulb",
    "lightning_rod",
    "bell",
];

fn summary(reports: &BTreeMap<String, MapReport>, unreferenced: &[String]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let mut blocks: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    let mut bes: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    let mut ents: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    for r in reports.values() {
        for (k, v) in &r.blocks {
            let e = blocks.entry(k).or_default();
            e.0 += v;
            e.1 += 1;
        }
        for (k, v) in &r.block_entities {
            let e = bes.entry(k).or_default();
            e.0 += v;
            e.1 += 1;
        }
        for (k, v) in &r.entities {
            let e = ents.entry(k).or_default();
            e.0 += v;
            e.1 += 1;
        }
    }
    let _ = writeln!(s, "# 맵 스캔 결과 (`cargo xtask scan-maps`)\n");
    let _ = writeln!(s, "자동 생성 파일. 원본 데이터: `docs/scope/map-scan.json`.\n");
    let _ = writeln!(
        s,
        "- 스캔한 소스: {}개, 참조되지 않아 건너뛴 슬라임 맵: {}개",
        reports.len(),
        unreferenced.len()
    );
    let _ = writeln!(
        s,
        "- 서로 다른 블록 종류: {}개, 블록 엔티티 종류: {}개, 엔티티 종류: {}개\n",
        blocks.len(),
        bes.len(),
        ents.len()
    );

    let _ = writeln!(s, "## 동작이 필요한 블록이 있는 맵\n");
    let _ = writeln!(s, "| 맵 | 블록(개수) |\n|---|---|");
    for (name, r) in reports {
        let found: Vec<String> = DYNAMIC
            .iter()
            .filter_map(|b| {
                r.blocks
                    .get(&format!("minecraft:{b}"))
                    .map(|n| format!("{b}({n})"))
            })
            .collect();
        if !found.is_empty() {
            let _ = writeln!(s, "| {name} | {} |", found.join(", "));
        }
    }
    let _ = writeln!(
        s,
        "\n## 블록 엔티티 (전체 합계 / 맵 수)\n\n| id | 개수 | 맵 |\n|---|---|---|"
    );
    for (k, (n, m)) in &bes {
        let _ = writeln!(s, "| {k} | {n} | {m} |");
    }
    let _ = writeln!(
        s,
        "\n## 엔티티 (전체 합계 / 맵 수)\n\n| id | 개수 | 맵 |\n|---|---|---|"
    );
    for (k, (n, m)) in &ents {
        let _ = writeln!(s, "| {k} | {n} | {m} |");
    }
    let _ = writeln!(
        s,
        "\n## 블록 종류 (전체 합계 / 맵 수)\n\n| 블록 | 개수 | 맵 |\n|---|---|---|"
    );
    for (k, (n, m)) in &blocks {
        let _ = writeln!(s, "| {k} | {n} | {m} |");
    }
    let errs: Vec<String> = reports
        .iter()
        .flat_map(|(k, r)| r.errors.iter().map(move |e| format!("- {k}: {e}")))
        .collect();
    let notes: Vec<String> = reports
        .iter()
        .flat_map(|(k, r)| r.notes.iter().map(move |e| format!("- {k}: {e}")))
        .collect();
    if !notes.is_empty() {
        let _ = writeln!(
            s,
            "
## 참고

{}",
            notes.join(
                "
"
            )
        );
    }
    if !errs.is_empty() {
        let _ = writeln!(s, "\n## 읽기 오류\n\n{}", errs.join("\n"));
    }
    let _ = writeln!(
        s,
        "\n## 참조되지 않은 맵 ({}개)\n\n{}",
        unreferenced.len(),
        unreferenced.join(", ")
    );
    s
}
