//! Self-contained asset archive (`MPAK` v1 inside zstd) extractor for standalone `meteus.exe`.

use std::fs::{self, File};
use std::io::{self, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: &[u8; 4] = b"MPAK";
pub const VERSION: u32 = 1;
pub const DATA_HASH_FILE: &str = ".meteus-bundle-hash";

/// Computes a deterministic 16-hex-char FNV-1a 64-bit fingerprint.
pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn validate_entry_path(path: &str) -> io::Result<()> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid embedded asset path: {path:?}"),
        ));
    }
    Ok(())
}

fn read_u16_le<R: Read>(r: &mut R) -> io::Result<u16> {
    let mut buf = [0u8; 2];
    r.read_exact(&mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

fn read_u32_le<R: Read>(r: &mut R) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64_le<R: Read>(r: &mut R) -> io::Result<u64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

/// Extracts all entries whose archive path starts with `prefix` into `dest_root`.
pub fn extract_prefix(compressed: &[u8], dest_root: &Path, prefix: &str) -> io::Result<usize> {
    let mut decoder = zstd::stream::Decoder::new(Cursor::new(compressed))?;

    let mut magic = [0u8; 4];
    decoder.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid embedded asset archive magic",
        ));
    }

    let version = read_u32_le(&mut decoder)?;
    if version != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported embedded asset archive version: {version}"),
        ));
    }

    let entry_count = read_u32_le(&mut decoder)?;
    let mut extracted = 0usize;

    for _ in 0..entry_count {
        let path_len = read_u16_le(&mut decoder)? as usize;
        let mut path_buf = vec![0u8; path_len];
        decoder.read_exact(&mut path_buf)?;
        let rel_path =
            String::from_utf8(path_buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        validate_entry_path(&rel_path)?;

        let data_len = read_u64_le(&mut decoder)?;
        if rel_path.starts_with(prefix) {
            let out_path = dest_root.join(&rel_path);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let out_file = File::create(&out_path)?;
            let mut writer = BufWriter::new(out_file);
            let mut limited = decoder.by_ref().take(data_len);
            let copied = io::copy(&mut limited, &mut writer)?;
            if copied != data_len {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("truncated embedded asset {rel_path}"),
                ));
            }
            writer.flush()?;
            extracted += 1;
        } else {
            let mut limited = decoder.by_ref().take(data_len);
            let copied = io::copy(&mut limited, &mut io::sink())?;
            if copied != data_len {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("truncated embedded asset {rel_path}"),
                ));
            }
        }
    }

    Ok(extracted)
}

/// Ensures runtime `data/` and `content/` directories exist.
///
/// If both exist in `cwd`, uses them untouched. Otherwise extracts missing assets beside
/// `exe_dir` (falling back to `cwd`), keeping any user-modified `content/` intact while
/// refreshing managed `data/` when the embedded bundle hash changes.
pub fn ensure_runtime_assets(
    compressed: &[u8],
    cwd: &Path,
    exe_dir: Option<&Path>,
) -> io::Result<(PathBuf, PathBuf)> {
    let cwd_data = cwd.join("data");
    let cwd_content = cwd.join("content");
    if cwd_data.join("vanilla-1.21.11").is_dir() && cwd_content.join("lang").is_dir() {
        return Ok((cwd_data, cwd_content));
    }

    let base = exe_dir.unwrap_or(cwd);
    let hash = fnv1a_64_hex(compressed);

    let data_dir = base.join("data");
    let has_data = data_dir.join("vanilla-1.21.11").is_dir();
    let stamp_path = data_dir.join(DATA_HASH_FILE);
    let stale_managed_data = stamp_path.is_file()
        && fs::read_to_string(&stamp_path)
            .map(|s| s.trim() != hash)
            .unwrap_or(true);
    if !has_data || stale_managed_data {
        let count = extract_prefix(compressed, base, "data/")?;
        fs::create_dir_all(&data_dir)?;
        fs::write(&stamp_path, format!("{hash}\n"))?;
        tracing::info!("extracted {count} embedded data files to {}", data_dir.display());
    }

    let content_dir = base.join("content");
    if !content_dir.join("lang").is_dir() {
        let count = extract_prefix(compressed, base, "content/")?;
        tracing::info!(
            "extracted {count} embedded content files to {}",
            content_dir.display()
        );
    }

    Ok((data_dir, content_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn encode_test_bundle(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut raw = Vec::new();
        let mut encoder = zstd::stream::Encoder::new(&mut raw, 1).unwrap();
        encoder.write_all(MAGIC).unwrap();
        encoder.write_all(&VERSION.to_le_bytes()).unwrap();
        encoder.write_all(&(entries.len() as u32).to_le_bytes()).unwrap();
        for (path, data) in entries {
            let p = path.as_bytes();
            encoder.write_all(&(p.len() as u16).to_le_bytes()).unwrap();
            encoder.write_all(p).unwrap();
            encoder.write_all(&(data.len() as u64).to_le_bytes()).unwrap();
            encoder.write_all(data).unwrap();
        }
        encoder.finish().unwrap();
        raw
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "meteus_bundle_test_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn selective_prefix_extraction_and_hash_refresh() {
        let bundle_v1 = encode_test_bundle(&[
            ("data/vanilla-1.21.11/items.json", b"{ \"v\": 1 }"),
            ("content/lang/en.toml", b"hello = \"world\"\n"),
            ("content/maps/lobby2.slime", b"SLIME1"),
        ]);
        let bundle_v2 = encode_test_bundle(&[
            ("data/vanilla-1.21.11/items.json", b"{ \"v\": 2 }"),
            ("content/lang/en.toml", b"hello = \"updated\"\n"),
        ]);

        let root = temp_dir("extract");
        let cwd = root.join("cwd");
        let exe_dir = root.join("bin");
        fs::create_dir_all(&cwd).unwrap();
        fs::create_dir_all(&exe_dir).unwrap();

        let (data_dir, content_dir) = ensure_runtime_assets(&bundle_v1, &cwd, Some(&exe_dir)).unwrap();
        assert_eq!(data_dir, exe_dir.join("data"));
        assert_eq!(content_dir, exe_dir.join("content"));
        assert_eq!(
            fs::read_to_string(data_dir.join("vanilla-1.21.11/items.json")).unwrap(),
            "{ \"v\": 1 }"
        );
        assert_eq!(
            fs::read_to_string(content_dir.join("lang/en.toml")).unwrap(),
            "hello = \"world\"\n"
        );
        assert_eq!(
            fs::read(content_dir.join("maps/lobby2.slime")).unwrap(),
            b"SLIME1"
        );

        // User modifies content/lang/en.toml; updating bundle refreshes managed data/ only.
        fs::write(content_dir.join("lang/en.toml"), b"hello = \"custom\"\n").unwrap();
        ensure_runtime_assets(&bundle_v2, &cwd, Some(&exe_dir)).unwrap();
        assert_eq!(
            fs::read_to_string(data_dir.join("vanilla-1.21.11/items.json")).unwrap(),
            "{ \"v\": 2 }"
        );
        assert_eq!(
            fs::read_to_string(content_dir.join("lang/en.toml")).unwrap(),
            "hello = \"custom\"\n"
        );

        // If cwd already has both data and content, ensure_runtime_assets leaves them alone.
        fs::create_dir_all(cwd.join("data/vanilla-1.21.11")).unwrap();
        fs::create_dir_all(cwd.join("content/lang")).unwrap();
        let (cwd_data, cwd_content) = ensure_runtime_assets(&bundle_v1, &cwd, Some(&exe_dir)).unwrap();
        assert_eq!(cwd_data, cwd.join("data"));
        assert_eq!(cwd_content, cwd.join("content"));
        assert!(!cwd.join("data").join(DATA_HASH_FILE).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_path_traversal_entries() {
        let bad = encode_test_bundle(&[("data/../escape.txt", b"nope")]);
        let root = temp_dir("traversal");
        let err = extract_prefix(&bad, &root, "data/").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        let _ = fs::remove_dir_all(&root);
    }
}
