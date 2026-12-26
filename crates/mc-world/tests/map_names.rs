//! The stored maps use 1.21.11 names; the block table and the biome registry are 26.4.1's.

use mc_data::blocks::BlockTable;
use mc_data::{REFERENCE_PROTOCOL, VersionData};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Every block state and biome of every map file must still exist (a missing one would load
/// as air or plains).
#[test]
fn every_state_and_biome_of_the_maps_is_known() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let table = BlockTable::load(&root.join("data")).unwrap();
    let version = VersionData::load(&root.join("data"), REFERENCE_PROTOCOL).unwrap();
    let biomes = version.synced("minecraft:worldgen/biome").unwrap();
    let mut missing = BTreeSet::new();
    let mut files = 0;
    for f in std::fs::read_dir(root.join("content/maps")).unwrap().flatten() {
        let path = f.path();
        if path.extension().is_none_or(|e| e != "slime") {
            continue;
        }
        files += 1;
        let world = mc_world::slime::read(&std::fs::read(&path).unwrap()).unwrap();
        for s in world.chunks.iter().flat_map(|c| &c.sections) {
            for b in &s.block_palette {
                if table.state(&b.name, &b.properties).is_none() {
                    missing.insert(format!("{} {:?}", b.name, b.properties));
                }
            }
            for b in &s.biome_palette {
                if biomes.index_of(b).is_none() {
                    missing.insert(b.clone());
                }
            }
        }
    }
    assert!(files > 200, "{files} maps");
    assert!(missing.is_empty(), "{missing:?}");
}
