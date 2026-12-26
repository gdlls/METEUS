use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAGIC: &[u8; 4] = b"MPAK";
const VERSION: u32 = 1;
/// `mc_data::REFERENCE_PROTOCOL`, whose item report the server loads.
const REFERENCE_PROTOCOL: &str = "779";

struct Entry {
    rel_path: String,
    abs_path: PathBuf,
    len: u64,
    mtime_secs: u64,
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Data the server never reads at run time: Via's upgrade tables, the packet reports (compiled
/// into `mc-proto`) and the item reports of client versions other than the reference.
fn build_time_only(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts[..] {
        ["data", "via", "viaversion", name] => name != "LICENSE",
        ["data", "versions", _, "packets.json"] => true,
        ["data", "versions", protocol, "items.json"] => protocol != REFERENCE_PROTOCOL,
        _ => false,
    }
}

fn collect_dir(
    dir: &Path,
    prefix: &str,
    entries: &mut Vec<Entry>,
    dirs: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    dirs.push(dir.to_path_buf());
    for res in fs::read_dir(dir)? {
        let entry = res?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str == "__pycache__" {
            continue;
        }
        let path = entry.path();
        let rel = format!("{prefix}/{name_str}");
        if build_time_only(&rel) {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_dir() {
            collect_dir(&path, &rel, entries, dirs)?;
        } else if meta.is_file() {
            let mtime_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            entries.push(Entry {
                rel_path: rel,
                abs_path: path,
                len: meta.len(),
                mtime_secs,
            });
        }
    }
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf();

    let data_dir = repo_root.join("data");
    let content_dir = repo_root.join("content");
    println!("cargo:rerun-if-changed={}", data_dir.display());
    println!("cargo:rerun-if-changed={}", content_dir.display());

    let mut entries = Vec::new();
    let mut dirs = Vec::new();
    if data_dir.is_dir() {
        collect_dir(&data_dir, "data", &mut entries, &mut dirs).expect("scan data/");
    }
    if content_dir.is_dir() {
        collect_dir(&content_dir, "content", &mut entries, &mut dirs).expect("scan content/");
    }

    dirs.sort();
    for d in &dirs {
        println!("cargo:rerun-if-changed={}", d.display());
    }

    entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let profile = env::var("PROFILE").unwrap_or_default();
    let level: i32 = if profile == "release" { 6 } else { 1 };

    let mut hash: u64 = 0xcbf29ce484222325;
    hash = fnv1a_update(hash, &level.to_le_bytes());
    for e in &entries {
        hash = fnv1a_update(hash, e.rel_path.as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, &e.len.to_le_bytes());
        hash = fnv1a_update(hash, &e.mtime_secs.to_le_bytes());
    }
    let stamp = format!("{hash:016x}");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let bundle_path = out_dir.join("meteus_assets.mpak.zst");
    let stamp_path = out_dir.join("meteus_assets.stamp");

    if bundle_path.is_file()
        && let Ok(prev) = fs::read_to_string(&stamp_path)
        && prev.trim() == stamp
    {
        return;
    }

    let tmp_path = out_dir.join("meteus_assets.mpak.zst.tmp");
    {
        let file = File::create(&tmp_path).expect("create temp bundle");
        let buf = BufWriter::with_capacity(1 << 20, file);
        let mut encoder = zstd::stream::Encoder::new(buf, level).expect("zstd encoder");
        encoder.write_all(MAGIC).expect("write magic");
        encoder.write_all(&VERSION.to_le_bytes()).expect("write version");
        let count: u32 = entries.len().try_into().expect("too many entries for u32 MPAK");
        encoder
            .write_all(&count.to_le_bytes())
            .expect("write entry count");

        for e in &entries {
            let path_bytes = e.rel_path.as_bytes();
            let path_len: u16 = path_bytes.len().try_into().expect("asset path exceeds u16::MAX");
            encoder
                .write_all(&path_len.to_le_bytes())
                .expect("write path len");
            encoder.write_all(path_bytes).expect("write path");
            encoder.write_all(&e.len.to_le_bytes()).expect("write file len");
            let mut src = File::open(&e.abs_path).expect("open asset file");
            let copied = std::io::copy(&mut src, &mut encoder).expect("copy asset bytes");
            assert_eq!(
                copied, e.len,
                "asset size changed during build for {}",
                e.rel_path
            );
        }

        let mut inner = encoder.finish().expect("finish zstd stream");
        inner.flush().expect("flush bundle");
    }

    if bundle_path.exists() {
        let _ = fs::remove_file(&bundle_path);
    }
    fs::rename(&tmp_path, &bundle_path).expect("commit bundle archive");
    fs::write(&stamp_path, format!("{stamp}\n")).expect("write stamp");
}
