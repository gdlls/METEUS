//! `cargo xtask <task>` — project automation in Rust.
//!
//! * `check`       fmt check, clippy (warnings are errors), tests, dependency layers
//! * `check-deps`  enforce the crate layer order (lower layers never depend on higher ones)
//! * `scan-maps`   inventory blocks / block entities / entities of the content maps

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

mod chunk_oracle;
mod codegen;
mod corpus;
mod deps;
mod map_info;
mod scan;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn cargo(args: &[&str]) -> Result<()> {
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(args)
        .current_dir(root())
        .status()
        .with_context(|| format!("running cargo {}", args.join(" ")))?;
    if !status.success() {
        bail!("cargo {} failed", args.join(" "));
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let task = args.first().map(String::as_str).unwrap_or("help");
    match task {
        "check" => {
            cargo(&["fmt", "--all", "--", "--check"])?;
            cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])?;
            cargo(&["test", "--workspace", "--quiet"])?;
            deps::check(&root())?;
            println!("xtask check: OK");
        }
        "check-deps" => {
            deps::check(&root())?;
            println!("dependency layers: OK");
        }
        "scan-maps" => scan::run(&root(), &args[1..])?,
        "gen" => codegen::run(&root())?,
        "corpus" => corpus::run(&args[1..])?,
        "bake-pvp" => map_info::bake_pvp(&root(), &args[1..])?,
        "bake-schem" => map_info::bake_schem(&root(), &args[1..])?,
        "map-info" => map_info::run(&root(), &args[1..])?,
        "chunk-oracle" => chunk_oracle::run(&root(), &args[1..])?,
        _ => {
            println!(
                "usage: cargo xtask <check | check-deps | gen | bake-schem <map> <file.schem> [--compare] | bake-pvp <POT.schem> <uhc dir> | corpus [dir] | scan-maps [--uhc <dimension dir>]>"
            );
        }
    }
    Ok(())
}
