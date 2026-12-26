//! `cargo xtask chunk-oracle [<recordings dir>]`
//!
//! Compares the chunks the Java network sent (recorded `level_chunk_with_light` packets of
//! protocol 774) with the same chunks built by `mc-world` from `content/maps`: block states,
//! biomes and light, section by section. The world of each chunk is taken from the
//! preceding `login` / `respawn` packet (Paper uses the world name as the dimension key).

use anyhow::{Context, Result, bail};
use mc_data::VersionData;
use mc_data::blocks::BlockTable;
use mc_proto::ids::{PacketKind, kind_of};
use mc_proto::packets::Packet;
use mc_proto::packets::play::{LevelChunkWithLight, Login, Respawn};
use mc_proto::{Direction, ProtocolVersion, Reader, State};
use mc_world::chunk::{Dimension, Template};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
struct Tally {
    chunks: u64,
    missing_in_template: u64,
    sections: u64,
    block_mismatch_sections: u64,
    /// Blocks the game placed before sending (SkyWars cages); not conversion errors.
    game_placed_blocks: u64,
    biome_mismatch_sections: u64,
    light_compared: u64,
    light_equal: u64,
    light_java_only: u64,
    block_light_compared: u64,
    block_light_equal: u64,
    first_light_problem: Option<String>,
    first_problem: Option<String>,
}

/// Parses one wire container (1.21.5+ layout) into `count` values.
fn read_container(r: &mut Reader<'_>, count: usize) -> Result<Vec<u16>> {
    let bits = r.u8()? as u32;
    if bits == 0 {
        let v = r.varint()? as u16;
        return Ok(vec![v; count]);
    }
    let global = (count == 4096 && bits > 8) || (count == 64 && bits > 3);
    let palette: Vec<u16> = if global {
        Vec::new()
    } else {
        r.list(4096, |r| Ok(r.varint()? as u16))
            .map_err(|e| anyhow::anyhow!("{e}"))?
    };
    let per = (64 / bits) as usize;
    let longs = count.div_ceil(per);
    let mut out = Vec::with_capacity(count);
    for _ in 0..longs {
        let l = r.i64()? as u64;
        for j in 0..per {
            if out.len() == count {
                break;
            }
            let v = ((l >> (j as u32 * bits)) & ((1u64 << bits) - 1)) as usize;
            out.push(if global {
                v as u16
            } else {
                *palette.get(v).context("palette index")?
            });
        }
    }
    Ok(out)
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            files(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "mcrec") {
            out.push(p);
        }
    }
    Ok(())
}

/// A recorded frame: (direction, state, packet id, body).
type Frame<'a> = (u8, u8, i32, &'a [u8]);

/// Iterates the frames of a recording; returns its protocol.
fn frames(b: &[u8]) -> Result<(i32, Vec<Frame<'_>>)> {
    let mut p = 6 + 2;
    let protocol = i32::from_le_bytes(b[p..p + 4].try_into()?);
    p += 4 + 1 + 8;
    for _ in 0..3 {
        let n = u16::from_le_bytes(b[p..p + 2].try_into()?) as usize;
        p += 2 + n;
        if p > b.len() {
            bail!("bad header");
        }
        if b.len() > p && p == 6 + 2 + 4 + 1 + 8 + 2 + n {
            p += 2; // server port after host
        }
    }
    let mut out = Vec::new();
    while p + 20 <= b.len() {
        let (dir, state) = (b[p], b[p + 1]);
        let id = u32::from_le_bytes(b[p + 4..p + 8].try_into()?) as i32;
        let len = u32::from_le_bytes(b[p + 16..p + 20].try_into()?) as usize;
        out.push((dir, state, id, &b[p + 20..p + 20 + len]));
        p += 20 + len;
    }
    Ok((protocol, out))
}

/// Map file behind a Paper world name: `a<N>_<map>` (core leases), `bw_<map>`,
/// `sw_<map>_<n>`, `tb_<map>_<n>`, `tr_<arena>_<n>`, `bb_<arena>_<n>` (arena json names
/// the world).
fn resolve_map(root: &Path, world: &str) -> String {
    let strip_n = |s: &str| -> String {
        match s.rsplit_once('_') {
            Some((head, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => head.to_owned(),
            _ => s.to_owned(),
        }
    };
    if let Some((pre, rest)) = world.split_once('_') {
        if pre.len() > 1 && pre.starts_with('a') && pre[1..].chars().all(|c| c.is_ascii_digit()) {
            return rest.to_owned();
        }
        match pre {
            "bw" => return rest.to_owned(),
            "sw" | "tb" => return strip_n(rest),
            "tr" | "bb" => {
                let dir = if pre == "tr" { "tntrun" } else { "buildbattle" };
                let id = strip_n(rest);
                let p = root.join(format!("content/{dir}/arenas/{id}.json"));
                let world = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v["world"].as_str().map(str::to_owned));
                if let Some(w) = world {
                    return w;
                }
                return id;
            }
            _ => {}
        }
    }
    world.to_owned()
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let dir = match args.first() {
        Some(d) => PathBuf::from(d),
        None => {
            let base = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
                .join("meteus-runtime/recordings");
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(&base)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs.pop().context("no recordings")?
        }
    };
    let data = root.join("data");
    let table = BlockTable::load(&data)?;
    let vd = VersionData::load(&data, mc_data::REFERENCE_PROTOCOL)?;
    let biome_reg = vd.synced("minecraft:worldgen/biome").context("biomes")?.clone();
    let biome_of = |n: &str| biome_reg.index_of(n).map(|i| i as u16);
    let plains = biome_of("minecraft:plains").unwrap_or(0);
    let void_biome = biome_of("minecraft:the_void").unwrap_or(0);

    let light_table = mc_world::light::LightTable::new(&table);
    let maps_dir = root.join("content/maps");
    let mut templates: HashMap<String, Template> = HashMap::new();
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let mut seen: HashSet<(String, i32, i32)> = HashSet::new();
    let mut unmatched: BTreeMap<String, u64> = BTreeMap::new();
    let v = ProtocolVersion::V774;
    // The recordings hold 1.21.11 ids; the templates hold ids of the reference version.
    let state_from_774: HashMap<u16, u16> = table
        .remap_to(&data, 774)?
        .into_iter()
        .enumerate()
        .filter_map(|(ours, java)| Some((java?, ours as u16)))
        .collect();
    let vd_774 = VersionData::load(&data, 774)?;
    let biome_from_774: Vec<u16> = vd_774
        .synced("minecraft:worldgen/biome")
        .context("biomes")?
        .entries
        .iter()
        .map(|(n, _)| biome_of(n).unwrap_or(plains))
        .collect();

    let mut list = Vec::new();
    files(&dir, &mut list)?;
    list.sort();
    for f in &list {
        let bytes = std::fs::read(f)?;
        let (protocol, fr) = frames(&bytes)?;
        if protocol != 774 {
            continue;
        }
        let mut world = String::new();
        for (dirb, state, id, body) in fr {
            if dirb != 1 || state != 4 {
                continue;
            }
            let Some(kind) = kind_of(v, State::Play, Direction::Clientbound, id) else {
                continue;
            };
            match kind {
                PacketKind::PlayClientboundLogin => {
                    if let Ok(l) = Login::read(&mut Reader::new(body), v) {
                        world = l.spawn.dimension;
                    }
                }
                PacketKind::PlayClientboundRespawn => {
                    if let Ok(r) = Respawn::read(&mut Reader::new(body), v) {
                        world = r.spawn.dimension;
                    }
                }
                PacketKind::PlayClientboundLevelChunkWithLight => {
                    // Paper world keys: minecraft:<world>; leased clones are a<N>_<map>.
                    let wname = world.trim_start_matches("minecraft:").to_owned();
                    let map = resolve_map(root, &wname);
                    let Ok(pkt) = LevelChunkWithLight::read(&mut Reader::new(body), v) else {
                        continue;
                    };
                    if !seen.insert((wname.clone(), pkt.x, pkt.z)) {
                        continue;
                    }
                    if !templates.contains_key(&map) {
                        // PvP worlds built from schematics by LobbyChunkGenerator (origin -w/2, 64, -l/2).
                        let schem = match map.as_str() {
                            "lobby" => Some("lobby.schem"),
                            "POT" => Some("POT.schem"),
                            _ => None,
                        };
                        let built = if let Some(file) = schem {
                            // Prefer the world the Java server generated (exact biomes); fall back
                            // to stamping the schematic.
                            let anvil = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
                                .join("meteus-runtime/network/pvp-1")
                                .join(&map);
                            if anvil.join("region").is_dir() && std::env::var("ORACLE_SCHEM").is_err() {
                                let raw = mc_world::anvil::read_dimension(&anvil)?;
                                Some(Template::from_raw(
                                    &map,
                                    &raw,
                                    Dimension::OVERWORLD,
                                    &table,
                                    &biome_of,
                                    plains,
                                )?)
                            } else {
                                let sp = root.join("platform/pvp/src/main/resources").join(file);
                                let sc = mc_world::schem::read(&std::fs::read(&sp)?)?;
                                let origin = [-(sc.width as i32 / 2), 64, -(sc.length as i32 / 2)];
                                Some(Template::from_schematic(
                                    &map,
                                    &sc,
                                    origin,
                                    Dimension::OVERWORLD,
                                    &table,
                                    void_biome,
                                ))
                            }
                        } else {
                            let path = std::fs::read_dir(&maps_dir)?
                                .filter_map(|e| e.ok().map(|e| e.path()))
                                .find(|p| {
                                    p.file_stem()
                                        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&map))
                                });
                            match path {
                                Some(path) => {
                                    let w = mc_world::slime::read(&std::fs::read(&path)?)?;
                                    Some(Template::from_raw(
                                        &map,
                                        &w.chunks,
                                        Dimension::OVERWORLD,
                                        &table,
                                        &biome_of,
                                        plains,
                                    )?)
                                }
                                None => None,
                            }
                        };
                        let Some(mut t) = built else {
                            *unmatched.entry(wname.clone()).or_default() += 1;
                            continue;
                        };
                        mc_world::light::light_template(&mut t, &light_table);
                        templates.insert(map.clone(), t);
                    }
                    let t = &templates[&map];
                    let tally = tallies.entry(map.clone()).or_default();
                    tally.chunks += 1;
                    let Some(ours) = t.chunks.get(&mc_types::ChunkPos::new(pkt.x, pkt.z)) else {
                        tally.missing_in_template += 1;
                        continue;
                    };
                    let mut r = Reader::new(&pkt.sections);
                    let mut skip_light_chunk = false;
                    for (si, sec) in ours.sections.iter().enumerate() {
                        tally.sections += 1;
                        let _count = r.i16()?;
                        let jb: Vec<u16> = read_container(&mut r, 4096)?
                            .into_iter()
                            .map(|s| state_from_774.get(&s).copied().unwrap_or(0))
                            .collect();
                        let jbio: Vec<u16> = read_container(&mut r, 64)?
                            .into_iter()
                            .map(|b| biome_from_774.get(b as usize).copied().unwrap_or(plains))
                            .collect();
                        let ours_vals = sec.blocks.values(4096);
                        let cage = |i: usize| {
                            let j = table.state_name(mc_data::blocks::BlockState(jb[i]));
                            wname.starts_with("sw_")
                                && ours_vals[i] == 0
                                && (j.contains("glass") || j.contains("wool"))
                        };
                        let diffs: Vec<usize> = (0..4096).filter(|&i| jb[i] != ours_vals[i]).collect();
                        let game = diffs.iter().filter(|&&i| cage(i)).count();
                        tally.game_placed_blocks += game as u64;
                        if game > 0 {
                            skip_light_chunk = true;
                        }
                        if diffs.len() > game {
                            tally.block_mismatch_sections += 1;
                            tally.first_problem.get_or_insert_with(|| {
                                let i = (0..4096).find(|&i| jb[i] != sec.blocks.get(i)).unwrap();
                                format!(
                                    "chunk {},{} section {si} index {i}: java {} ours {}",
                                    pkt.x,
                                    pkt.z,
                                    table.state_name(mc_data::blocks::BlockState(jb[i])),
                                    table.state_name(mc_data::blocks::BlockState(sec.blocks.get(i)))
                                )
                            });
                        }
                        if jbio != sec.biomes.values(64) {
                            tally.biome_mismatch_sections += 1;
                            tally.first_problem.get_or_insert_with(|| {
                                format!(
                                    "biome: java {} ours {}",
                                    biome_reg.entries[jbio[0] as usize].0,
                                    biome_reg.entries[sec.biomes.get(0) as usize].0
                                )
                            });
                        }
                    }
                    // Light: every light section Java sent (data or "empty" = all zero).
                    // Chunks with game-placed blocks are skipped (their light changed too).
                    if skip_light_chunk {
                        continue;
                    }
                    for (sky, mask, empty, arrays, ours_arr) in [
                        (
                            true,
                            &pkt.light.sky_mask,
                            &pkt.light.empty_sky_mask,
                            &pkt.light.sky,
                            &ours.sky_light,
                        ),
                        (
                            false,
                            &pkt.light.block_mask,
                            &pkt.light.empty_block_mask,
                            &pkt.light.block,
                            &ours.block_light,
                        ),
                    ] {
                        let mut k = 0;
                        for i in 0..64usize {
                            let has = mask.first().is_some_and(|w| w >> i & 1 == 1);
                            let is_empty = empty.first().is_some_and(|w| w >> i & 1 == 1);
                            if !has && !is_empty {
                                continue;
                            }
                            let java: Vec<u8> = if has {
                                k += 1;
                                arrays[k - 1].to_vec()
                            } else {
                                vec![0; 2048]
                            };
                            let Some(Some(a)) = ours_arr.get(i) else {
                                tally.light_java_only += 1;
                                continue;
                            };
                            let equal = a[..] == java[..];
                            if sky {
                                tally.light_compared += 1;
                                tally.light_equal += equal as u64;
                            } else {
                                tally.block_light_compared += 1;
                                tally.block_light_equal += equal as u64;
                            }
                            if !equal && tally.first_light_problem.is_none() {
                                let j = (0..4096)
                                    .find(|&j| {
                                        (a[j >> 1] >> ((j & 1) * 4)) & 15
                                            != (java[j >> 1] >> ((j & 1) * 4)) & 15
                                    })
                                    .unwrap();
                                if std::env::var("ORACLE_DEBUG").is_ok() {
                                    let wx = pkt.x * 16 + (j & 15) as i32;
                                    let wz = pkt.z * 16 + ((j >> 4) & 15) as i32;
                                    let wy = (i as i32 - 5) * 16 + (j >> 8) as i32;
                                    let w = t.instantiate();
                                    let lt = |x: i32, y: i32, z: i32| -> i32 {
                                        let Some(c) = t.chunks.get(&mc_types::ChunkPos::new(x >> 4, z >> 4))
                                        else {
                                            return -1;
                                        };
                                        let li = ((y >> 4) + 5) as usize;
                                        let Some(Some(arr)) = c.sky_light.get(li) else {
                                            return -2;
                                        };
                                        let k = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
                                        ((arr[k >> 1] >> ((k & 1) * 4)) & 15) as i32
                                    };
                                    eprintln!("debug at {wx} {wy} {wz}");
                                    for (dx, dy, dz) in [
                                        (0, 0, 0),
                                        (0, 1, 0),
                                        (0, -1, 0),
                                        (1, 0, 0),
                                        (-1, 0, 0),
                                        (0, 0, 1),
                                        (0, 0, -1),
                                    ] {
                                        let (x, y, z) = (wx + dx, wy + dy, wz + dz);
                                        eprintln!(
                                            "  ({dx},{dy},{dz}) {} sky ours {}",
                                            table.state_name(w.block(x, y, z)),
                                            lt(x, y, z)
                                        );
                                    }
                                }
                                tally.first_light_problem = Some(format!(
                                    "{} light chunk {},{} light section {i} at x{} y{} z{}: java {} ours {}",
                                    if sky { "sky" } else { "block" },
                                    pkt.x,
                                    pkt.z,
                                    j & 15,
                                    j >> 8,
                                    (j >> 4) & 15,
                                    (java[j >> 1] >> ((j & 1) * 4)) & 15,
                                    (a[j >> 1] >> ((j & 1) * 4)) & 15
                                ));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for (w, n) in &unmatched {
        println!("skip {w}: {n} chunks (no map file of that name)");
    }
    let mut bad = 0;
    for (map, t) in &tallies {
        // Light may differ in a handful of sections where the Java world holds stale light
        // (e.g. the PvP lobby, 2 of 4,598 sections, one leaves block one level too bright,
        // which increase-only propagation cannot produce). Below 0.1% it is reported, not failed.
        let light_bad = (t.light_compared - t.light_equal) + (t.block_light_compared - t.block_light_equal);
        let light_ok = light_bad * 1000 <= t.light_compared + t.block_light_compared;
        let ok = t.block_mismatch_sections == 0 && t.biome_mismatch_sections == 0 && light_ok;
        if !ok {
            bad += 1;
        }
        println!(
            "{} {map}: {} chunks ({} not in map), {} sections, block mismatches {} (game-placed {}), biome mismatches {}, sky light equal {}/{}, block light equal {}/{} (missing {}){}{}",
            if ok { "OK  " } else { "FAIL" },
            t.chunks,
            t.missing_in_template,
            t.sections,
            t.block_mismatch_sections,
            t.game_placed_blocks,
            t.biome_mismatch_sections,
            t.light_equal,
            t.light_compared,
            t.block_light_equal,
            t.block_light_compared,
            t.light_java_only,
            t.first_problem
                .as_ref()
                .map(|p| format!(" — first: {p}"))
                .unwrap_or_default(),
            t.first_light_problem
                .as_ref()
                .map(|p| format!(" — light: {p}"))
                .unwrap_or_default()
        );
    }
    if bad > 0 {
        bail!("{bad} maps differ from the Java network");
    }
    Ok(())
}
