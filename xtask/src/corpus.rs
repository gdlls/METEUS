//! `cargo xtask corpus [<recordings dir>]`
//!
//! Decodes every recorded packet (from `tools/mitm` recordings of the Java network) that
//! `mc-proto` implements, re-encodes it, and requires identical bytes (plan P1 criterion).

use anyhow::{Context, Result, bail};
use mc_proto::ids::{PacketKind, kind_of};
use mc_proto::packets::round_trip;
use mc_proto::{Direction, ProtocolVersion, State};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Stat {
    ok: u64,
    mismatch: u64,
    error: u64,
    first_problem: Option<String>,
}

fn read_u16(b: &[u8], p: &mut usize) -> Result<u16> {
    let v = u16::from_le_bytes(b.get(*p..*p + 2).context("eof")?.try_into()?);
    *p += 2;
    Ok(v)
}

fn read_str(b: &[u8], p: &mut usize) -> Result<String> {
    let n = read_u16(b, p)? as usize;
    let s = String::from_utf8_lossy(b.get(*p..*p + n).context("eof")?).into_owned();
    *p += n;
    Ok(s)
}

fn scan_file(
    path: &Path,
    stats: &mut BTreeMap<(i32, PacketKind), Stat>,
    unimplemented: &mut BTreeMap<PacketKind, u64>,
) -> Result<()> {
    let b = std::fs::read(path)?;
    if !b.starts_with(b"MCREC\0") {
        bail!("{}: not an .mcrec file", path.display());
    }
    let mut p = 6;
    let _version = read_u16(&b, &mut p)?;
    let protocol = i32::from_le_bytes(b[p..p + 4].try_into()?);
    p += 4;
    p += 1 + 8; // intent, start time
    read_str(&b, &mut p)?;
    p += 2;
    read_str(&b, &mut p)?;
    read_str(&b, &mut p)?;
    let Some(v) = ProtocolVersion::from_number(protocol) else {
        return Ok(());
    };
    while p + 20 <= b.len() {
        let (dir, state) = (b[p], b[p + 1]);
        let id = u32::from_le_bytes(b[p + 4..p + 8].try_into()?) as i32;
        let len = u32::from_le_bytes(b[p + 16..p + 20].try_into()?) as usize;
        let body = b.get(p + 20..p + 20 + len).context("truncated frame")?;
        p += 20 + len;
        let state = match state {
            0 => State::Handshake,
            1 => State::Status,
            2 => State::Login,
            3 => State::Configuration,
            4 => State::Play,
            _ => continue,
        };
        let dir = match dir {
            0 => Direction::Serverbound,
            1 => Direction::Clientbound,
            _ => continue,
        };
        let Some(kind) = kind_of(v, state, dir, id) else {
            continue;
        };
        match round_trip(kind, v, body) {
            None => *unimplemented.entry(kind).or_default() += 1,
            Some(res) => {
                let s = stats.entry((protocol, kind)).or_default();
                match res {
                    Ok(true) => s.ok += 1,
                    Ok(false) => {
                        s.mismatch += 1;
                        s.first_problem
                            .get_or_insert_with(|| format!("{} (bytes differ, {len} B)", path.display()));
                    }
                    Err(e) => {
                        s.error += 1;
                        s.first_problem
                            .get_or_insert_with(|| format!("{}: {e}", path.display()));
                    }
                }
            }
        }
    }
    Ok(())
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

/// Newest recordings directory under `%USERPROFILE%/meteus-runtime/recordings`.
fn default_dir() -> Result<PathBuf> {
    let base =
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("meteus-runtime/recordings");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&base)
        .with_context(|| base.display().to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.pop().context("no recordings")
}

pub fn run(args: &[String]) -> Result<()> {
    let dir = match args.first() {
        Some(d) => PathBuf::from(d),
        None => default_dir()?,
    };
    let mut list = Vec::new();
    files(&dir, &mut list)?;
    let mut stats = BTreeMap::new();
    let mut unimplemented = BTreeMap::new();
    for f in &list {
        scan_file(f, &mut stats, &mut unimplemented)?;
    }
    let (mut ok, mut bad) = (0u64, 0u64);
    for ((proto, kind), s) in &stats {
        ok += s.ok;
        bad += s.mismatch + s.error;
        if s.mismatch + s.error > 0 {
            println!(
                "FAIL {proto} {}: {} ok, {} mismatched, {} errors — {}",
                kind.name(),
                s.ok,
                s.mismatch,
                s.error,
                s.first_problem.as_deref().unwrap_or("")
            );
        }
    }
    let kinds = stats
        .keys()
        .map(|(_, k)| *k)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    println!(
        "corpus {}: {} files, {kinds} implemented packet kinds, {ok} packets byte-identical, {bad} problems, {} packets of {} kinds not implemented yet",
        dir.display(),
        list.len(),
        unimplemented.values().sum::<u64>(),
        unimplemented.len()
    );
    if bad > 0 {
        bail!("{bad} recorded packets did not round-trip");
    }
    Ok(())
}
