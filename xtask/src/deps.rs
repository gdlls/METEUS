//! Crate layer lint. Every workspace crate must be listed here; a crate may depend only on
//! crates of a strictly lower layer (or the same crate group noted below).

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

/// (crate, layer). Order follows the approved plan, section 3.3 (renumbered so the runtime
/// sits below the network layer and the simulation above it).
const LAYERS: &[(&str, u8)] = &[
    ("mc-types", 0),
    ("mc-nbt", 0),
    ("mc-data", 1),
    ("mc-text", 1),
    ("mc-proto", 2),
    ("mc-world", 2),
    ("meteus-runtime", 2),
    ("meteus-net", 3),
    // Pure vanilla rule data and math the simulation calls directly (no simulation types).
    ("vanilla-combat", 3),
    ("vanilla-loot", 3),
    ("meteus-sim", 4),
    ("meteus-guard", 5),
    ("platform-db", 5),
    ("platform-ui", 6),
    ("platform-social", 6),
    ("meteus-hub", 7),
    ("meteus-server", 9),
    // Side crates.
    ("meteus-testkit", 4),
    ("xtask", 10),
];

fn layer(name: &str) -> Option<u8> {
    if let Some(&(_, l)) = LAYERS.iter().find(|(n, _)| *n == name) {
        return Some(l);
    }
    if name.starts_with("vanilla-") {
        return Some(5);
    }
    if name.starts_with("game-") {
        return Some(8);
    }
    None
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: Vec<String>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    dependencies: Vec<Dep>,
}

#[derive(Deserialize)]
struct Dep {
    name: String,
    path: Option<String>,
    kind: Option<String>,
}

pub fn check(root: &Path) -> Result<()> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(root)
        .output()
        .context("cargo metadata")?;
    if !out.status.success() {
        bail!("cargo metadata failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let md: Metadata = serde_json::from_slice(&out.stdout)?;
    let mut errors = Vec::new();
    for p in md
        .packages
        .iter()
        .filter(|p| md.workspace_members.contains(&p.id))
    {
        let Some(pl) = layer(&p.name) else {
            errors.push(format!("crate `{}` has no layer in xtask/src/deps.rs", p.name));
            continue;
        };
        for d in p.dependencies.iter().filter(|d| d.path.is_some()) {
            // Dev-dependencies (tests) may reach sideways, e.g. to the test kit.
            if d.kind.as_deref() == Some("dev") {
                continue;
            }
            match layer(&d.name) {
                None => errors.push(format!("`{}` depends on `{}`, which has no layer", p.name, d.name)),
                Some(dl) if dl >= pl && p.name != "xtask" => errors.push(format!(
                    "`{}` (L{pl}) depends on `{}` (L{dl}); lower layers must not depend on higher or equal ones",
                    p.name, d.name
                )),
                _ => {}
            }
        }
    }
    if !errors.is_empty() {
        bail!("dependency layer violations:\n  {}", errors.join("\n  "));
    }
    Ok(())
}
