//! Self-contained asset archive (`MPAK` v1 inside zstd) extractor for standalone `meteus.exe`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: &[u8; 4] = b"MPAK";
pub const VERSION: u32 = 1;
pub const DATA_HASH_FILE: &str = ".meteus-bundle-hash";
/// Exists in `content/` while it is being extracted; still there at startup = interrupted.
pub const CONTENT_PARTIAL_FILE: &str = ".meteus-extracting";

/// The bundle `content/` was last taken from (first line) and what every file of it was when it
/// was written (hash, path): a file that still is as it was written has not been edited.
pub const CONTENT_MANIFEST_FILE: &str = ".meteus-content";
/// Where files go that a new version replaces although nobody knows whether they were edited.
pub const CONTENT_BACKUP_DIR: &str = "content-backup";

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

/// Extracts all entries whose archive path starts with `prefix` into `dest_root`, replacing
/// existing files.
pub fn extract_prefix(compressed: &[u8], dest_root: &Path, prefix: &str) -> io::Result<usize> {
    let mut extracted = 0;
    for_each_file(compressed, prefix, |path, data| {
        write_whole(&dest_root.join(path), data)?;
        extracted += 1;
        Ok(())
    })?;
    Ok(extracted)
}

/// Writes beside the target and renames, so no file is ever half written.
fn write_whole(path: &Path, data: &mut dyn Read) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.to_path_buf().into_os_string();
    tmp.push(".meteus-tmp");
    let mut writer = BufWriter::new(File::create(&tmp)?);
    io::copy(data, &mut writer)?;
    writer.flush()?;
    drop(writer);
    fs::rename(&tmp, path)
}

/// Brings `content/` to the version of the bundle. Files that were edited since they were
/// extracted stay; directories from before there was a manifest cannot tell, so what differs in
/// them is kept in [`CONTENT_BACKUP_DIR`]. While the `first` extraction is still being completed,
/// every file there is new or edited. Returns (written, kept, backed up).
fn update_content(
    compressed: &[u8],
    base: &Path,
    hash: &str,
    first: bool,
) -> io::Result<(usize, usize, usize)> {
    let manifest_path = base.join("content").join(CONTENT_MANIFEST_FILE);
    let known: Option<BTreeMap<String, String>> = fs::read_to_string(&manifest_path).ok().map(|text| {
        let lines = text.lines().skip(1);
        lines
            .filter_map(|line| line.split_once(' '))
            .map(|(hash, path)| (path.to_owned(), hash.to_owned()))
            .collect()
    });
    // Files this version no longer has stay known, in case a later one has them again.
    let mut manifest: BTreeMap<String, String> = known.clone().unwrap_or_default();
    let (mut written, mut kept, mut backed_up) = (0, 0, 0);
    for_each_file(compressed, "content/", |path, data| {
        let mut new = Vec::new();
        data.read_to_end(&mut new)?;
        let new_hash = fnv1a_64_hex(&new);
        manifest.insert(path.to_owned(), new_hash);
        let target = base.join(path);
        if let Ok(old) = fs::read(&target) {
            if old == new {
                return Ok(());
            }
            match known.as_ref().map(|known| known.get(path)) {
                Some(Some(extracted)) if *extracted == fnv1a_64_hex(&old) => {}
                _ if first => return Ok(()),
                Some(_) => {
                    kept += 1;
                    tracing::info!("{path} was edited and stays as it is");
                    return Ok(());
                }
                None => {
                    let saved = base.join(CONTENT_BACKUP_DIR).join(path);
                    if !saved.exists() {
                        write_whole(&saved, &mut old.as_slice())?;
                    }
                    backed_up += 1;
                }
            }
        }
        write_whole(&target, &mut new.as_slice())?;
        written += 1;
        Ok(())
    })?;
    let mut text = format!("{hash}\n");
    for (path, hash) in &manifest {
        text.push_str(&format!("{hash} {path}\n"));
    }
    write_whole(&manifest_path, &mut text.as_bytes())?;
    Ok((written, kept, backed_up))
}

/// Calls `use_file` with every file of the archive below `prefix` and its contents.
fn for_each_file(
    compressed: &[u8],
    prefix: &str,
    mut use_file: impl FnMut(&str, &mut dyn Read) -> io::Result<()>,
) -> io::Result<()> {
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

    for _ in 0..entry_count {
        let path_len = read_u16_le(&mut decoder)? as usize;
        let mut path_buf = vec![0u8; path_len];
        decoder.read_exact(&mut path_buf)?;
        let rel_path =
            String::from_utf8(path_buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        validate_entry_path(&rel_path)?;

        let data_len = read_u64_le(&mut decoder)?;
        let mut data = Whole {
            left: data_len,
            from: &mut decoder,
        };
        if rel_path.starts_with(prefix) {
            use_file(&rel_path, &mut data)?;
        }
        io::copy(&mut data, &mut io::sink())?;
    }

    Ok(())
}

/// The bytes of one file; an archive that ends within it is an error, not a shorter file.
struct Whole<'a> {
    left: u64,
    from: &'a mut dyn Read,
}

impl Read for Whole<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let most = buf.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let n = self.from.read(&mut buf[..most])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated embedded asset",
            ));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Ensures runtime `data/` and `content/` directories exist.
///
/// If both exist in `cwd` and were not extracted by this function (a source checkout), uses
/// them untouched. Otherwise extracts missing assets beside `exe_dir` (falling back to
/// `cwd`), and refreshes managed `data/` and `content/` when the embedded bundle changes,
/// keeping files of `content/` that were edited. An extraction that was interrupted is
/// completed by the next start.
pub fn ensure_runtime_assets(
    compressed: &[u8],
    cwd: &Path,
    exe_dir: Option<&Path>,
) -> io::Result<(PathBuf, PathBuf)> {
    let cwd_data = cwd.join("data");
    let cwd_content = cwd.join("content");
    let managed = cwd_data.join(DATA_HASH_FILE).is_file() || cwd_content.join(CONTENT_PARTIAL_FILE).is_file();
    let complete = cwd_data.join("vanilla-1.21.11").is_dir() && cwd_content.join("lang").is_dir();
    if complete && !managed {
        return Ok((cwd_data, cwd_content));
    }

    // The usual start from the executable's own directory lands here with `cwd == exe_dir`.
    let base = if complete { cwd } else { exe_dir.unwrap_or(cwd) };
    let hash = fnv1a_64_hex(compressed);

    let data_dir = base.join("data");
    let has_data = data_dir.join("vanilla-1.21.11").is_dir();
    let stamp_path = data_dir.join(DATA_HASH_FILE);
    let stale_managed_data = stamp_path.is_file()
        && fs::read_to_string(&stamp_path)
            .map(|s| s.trim() != hash)
            .unwrap_or(true);
    if !has_data || stale_managed_data {
        // A stamp that matches no bundle marks the directory as managed and unfinished.
        fs::create_dir_all(&data_dir)?;
        fs::write(&stamp_path, "extracting\n")?;
        let count = extract_prefix(compressed, base, "data/")?;
        fs::write(&stamp_path, format!("{hash}\n"))?;
        tracing::info!("extracted {count} embedded data files to {}", data_dir.display());
    }

    let content_dir = base.join("content");
    let partial = content_dir.join(CONTENT_PARTIAL_FILE);
    let current = fs::read_to_string(content_dir.join(CONTENT_MANIFEST_FILE))
        .is_ok_and(|manifest| manifest.lines().next() == Some(hash.as_str()));
    if !content_dir.join("lang").is_dir() || partial.is_file() || !current {
        fs::create_dir_all(&content_dir)?;
        // An empty marker is a first extraction, one that says otherwise an update.
        let first = fs::read(&partial).map_or(!content_dir.join("lang").is_dir(), |m| m.is_empty());
        fs::write(&partial, if first { "" } else { "update" })?;
        let (written, kept, backed_up) = update_content(compressed, base, &hash, first)?;
        fs::remove_file(&partial)?;
        tracing::info!(
            "{}: {written} files brought to this version, {kept} edited ones kept",
            content_dir.display()
        );
        if backed_up > 0 {
            tracing::warn!(
                "{backed_up} files of an older version were replaced; they are in {}",
                base.join(CONTENT_BACKUP_DIR).display()
            );
        }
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

        // Files nobody touched follow the bundle, new ones appear.
        let bundle_v3 = encode_test_bundle(&[
            ("content/lang/en.toml", b"hello = \"third\"\n"),
            ("content/lang/new.toml", b"new = \"1\"\n"),
            ("content/maps/lobby2.slime", b"SLIME3"),
        ]);
        ensure_runtime_assets(&bundle_v3, &cwd, Some(&exe_dir)).unwrap();
        let read = |path: &str| fs::read_to_string(content_dir.join(path)).unwrap();
        assert_eq!(read("lang/en.toml"), "hello = \"custom\"\n");
        assert_eq!(
            (read("lang/new.toml"), read("maps/lobby2.slime")),
            ("new = \"1\"\n".into(), "SLIME3".into())
        );
        assert!(!exe_dir.join(CONTENT_BACKUP_DIR).exists());

        // A directory of a version without a manifest: replaced, and what it had is kept aside.
        fs::remove_file(content_dir.join(CONTENT_MANIFEST_FILE)).unwrap();
        fs::write(content_dir.join("lang/new.toml"), b"new = \"0\"\n").unwrap();
        ensure_runtime_assets(&bundle_v3, &cwd, Some(&exe_dir)).unwrap();
        assert_eq!(read("lang/en.toml"), "hello = \"third\"\n");
        let backup = exe_dir.join(CONTENT_BACKUP_DIR).join("content/lang");
        assert_eq!(
            fs::read_to_string(backup.join("en.toml")).unwrap(),
            "hello = \"custom\"\n"
        );
        assert_eq!(fs::read(backup.join("new.toml")).unwrap(), b"new = \"0\"\n");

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
    fn interrupted_extraction_is_completed_by_the_next_start() {
        let full = encode_test_bundle(&[
            ("content/lang/en.toml", b"a = 1\n"),
            ("content/maps/lobby2.slime", b"SLIME"),
            ("data/vanilla-1.21.11/a.json", b"1"),
            ("data/vanilla-1.21.11/b.json", b"2"),
        ]);
        let root = temp_dir("partial");
        // Cut the archive off inside each part in turn; `lang/` and `vanilla-1.21.11/` exist
        // afterwards, which used to pass for a finished extraction.
        let raw = zstd::stream::decode_all(Cursor::new(&full)).unwrap();
        let cut_at = |needle: &[u8]| {
            let at = raw.windows(needle.len()).position(|w| w == needle).unwrap();
            zstd::stream::encode_all(Cursor::new(&raw[..at + needle.len()]), 1).unwrap()
        };
        assert!(ensure_runtime_assets(&cut_at(b"b.json"), &root, Some(&root)).is_err());
        assert!(root.join("data/vanilla-1.21.11/a.json").is_file());
        fs::remove_file(root.join("data").join(DATA_HASH_FILE)).unwrap();
        fs::write(
            root.join("data").join(DATA_HASH_FILE),
            fnv1a_64_hex(&cut_at(b"lobby2.slime")),
        )
        .unwrap();
        assert!(ensure_runtime_assets(&cut_at(b"lobby2.slime"), &root, Some(&root)).is_err());
        assert!(root.join("content/lang/en.toml").is_file());
        assert!(!root.join("content/maps/lobby2.slime").exists());
        fs::write(root.join("content/lang/en.toml"), b"edited").unwrap();

        ensure_runtime_assets(&full, &root, Some(&root)).unwrap();
        assert_eq!(fs::read(root.join("data/vanilla-1.21.11/b.json")).unwrap(), b"2");
        assert_eq!(
            fs::read(root.join("content/maps/lobby2.slime")).unwrap(),
            b"SLIME"
        );
        assert_eq!(fs::read(root.join("content/lang/en.toml")).unwrap(), b"edited");
        assert!(!root.join("content").join(CONTENT_PARTIAL_FILE).exists());

        // Started from the executable's directory, a new version still refreshes `data/`.
        let next = encode_test_bundle(&[("data/vanilla-1.21.11/a.json", b"new")]);
        ensure_runtime_assets(&next, &root, Some(&root)).unwrap();
        assert_eq!(
            fs::read(root.join("data/vanilla-1.21.11/a.json")).unwrap(),
            b"new"
        );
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
