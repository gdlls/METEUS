//! Lists the files of `content/lang` for `lang::BUILTIN`, so that a content directory from an
//! older version cannot lack a text the program uses.

use std::fmt::Write;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dir = manifest.join("../../content/lang");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("content/lang")
        .map(|entry| entry.expect("content/lang entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();
    let mut list = String::from("[\n");
    for path in &files {
        let path = path.canonicalize().expect("language file");
        let stem = path.file_stem().and_then(|s| s.to_str()).expect("file name");
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            list,
            "({stem:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .expect("string");
    }
    list.push(']');
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("lang_builtin.rs"), list).expect("write list");
}
