//! Vanilla data for each supported protocol (layer L1).
//!
//! Interim form: loaded at startup from `data/versions/<protocol>/` (extracted from the
//! official server jars, see `data/README.md`). Later phases move hot tables into generated,
//! committed Rust code; the API here stays the same.

pub mod blocks;
pub mod datapack;
pub mod items;
pub mod via;

use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// Protocol of the server's own ids (26.4.1). Every block state, item, entity and registry id
/// inside the server is an id of this version.
/// `meteus-server/build.rs` repeats this number.
pub const REFERENCE_PROTOCOL: i32 = 779;

/// Folder of the data that exists for the reference version only (`vanilla-26.4.1`).
pub fn reference_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("vanilla-26.4.1")
}

/// A report file (`blocks.json`, `items.json`, `registries.json`) of the reference version.
pub fn reference_report(data_dir: &Path, file: &str) -> PathBuf {
    data_dir
        .join("versions")
        .join(REFERENCE_PROTOCOL.to_string())
        .join(file)
}

#[derive(Debug)]
pub struct DataError(pub String);

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "data error: {}", self.0)
    }
}

impl std::error::Error for DataError {}

pub(crate) fn read_json(path: &Path) -> Result<Value, DataError> {
    let text = std::fs::read_to_string(path).map_err(|e| DataError(format!("{}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| DataError(format!("{}: {e}", path.display())))
}

/// A data-driven registry the server synchronizes to clients in the configuration phase.
#[derive(Clone, Debug)]
pub struct SyncedRegistry {
    pub id: String,
    /// Entries in network order (their index is their registry id).
    pub entries: Vec<(String, Value)>,
}

impl SyncedRegistry {
    pub fn index_of(&self, entry: &str) -> Option<i32> {
        self.entries
            .iter()
            .position(|(n, _)| n == entry)
            .map(|i| i as i32)
    }
}

/// Tags as sent to clients: registry -> [(tag, [registry ids])].
pub type NetworkTags = Vec<(String, Vec<(String, Vec<i32>)>)>;

/// Everything the configuration phase needs for one protocol.
#[derive(Clone, Debug)]
pub struct VersionData {
    pub protocol: i32,
    pub minecraft_version: String,
    /// Static (built-in) registries: registry -> entry -> protocol id.
    pub static_ids: HashMap<String, HashMap<String, i32>>,
    pub synced: Vec<SyncedRegistry>,
    /// Network tags: registry -> [(tag, [ids])], fully resolved.
    pub tags: NetworkTags,
    /// Block name -> default block state id.
    pub default_states: HashMap<String, i32>,
}

impl VersionData {
    pub fn load(data_dir: &Path, protocol: i32) -> Result<Self, DataError> {
        let dir = data_dir.join("versions").join(protocol.to_string());
        let version = read_json(&dir.join("version.json"))?;
        let minecraft_version = version["minecraft_version"].as_str().unwrap_or("").to_owned();

        let mut static_ids: HashMap<String, HashMap<String, i32>> = HashMap::new();
        if let Some(obj) = read_json(&dir.join("registries.json"))?.as_object() {
            for (reg, v) in obj {
                let mut m = HashMap::new();
                if let Some(entries) = v["entries"].as_object() {
                    for (name, e) in entries {
                        if let Some(id) = e["protocol_id"].as_i64() {
                            m.insert(name.clone(), id as i32);
                        }
                    }
                }
                static_ids.insert(reg.clone(), m);
            }
        }

        let mut synced = Vec::new();
        if let Some(obj) = read_json(&dir.join("synced_registries.json"))?.as_object() {
            for (reg, entries) in obj {
                let entries = entries
                    .as_object()
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default();
                synced.push(SyncedRegistry {
                    id: reg.clone(),
                    entries,
                });
            }
        }

        let raw_tags = read_json(&dir.join("tags.json"))?;
        let mut tags = Vec::new();
        if let Some(obj) = raw_tags.as_object() {
            for (reg, reg_tags) in obj {
                // Only registries the client knows: static ones and synchronized ones.
                let ids: HashMap<String, i32> = if let Some(m) = static_ids.get(reg) {
                    m.clone()
                } else if let Some(s) = synced.iter().find(|s| &s.id == reg) {
                    s.entries
                        .iter()
                        .enumerate()
                        .map(|(i, (n, _))| (n.clone(), i as i32))
                        .collect()
                } else {
                    continue;
                };
                let Some(reg_tags) = reg_tags.as_object() else {
                    continue;
                };
                let mut resolved: Vec<(String, Vec<i32>)> = Vec::new();
                for name in reg_tags.keys() {
                    let mut out = Vec::new();
                    let mut seen = Vec::new();
                    resolve(reg_tags, name, &ids, &mut out, &mut seen)?;
                    resolved.push((name.clone(), out));
                }
                tags.push((reg.clone(), resolved));
            }
        }
        let mut default_states = HashMap::new();
        if let Some(obj) = read_json(&dir.join("blocks.json"))?.as_object() {
            for (name, b) in obj {
                let def = b["states"]
                    .as_array()
                    .and_then(|a| a.iter().find(|s| s["default"].as_bool() == Some(true)))
                    .and_then(|s| s["id"].as_i64());
                if let Some(id) = def {
                    default_states.insert(name.clone(), id as i32);
                }
            }
        }
        Ok(Self {
            protocol,
            minecraft_version,
            static_ids,
            synced,
            tags,
            default_states,
        })
    }

    pub fn static_id(&self, registry: &str, entry: &str) -> Option<i32> {
        self.static_ids.get(registry)?.get(entry).copied()
    }

    pub fn default_state(&self, block: &str) -> Option<i32> {
        self.default_states.get(block).copied()
    }

    pub fn synced(&self, registry: &str) -> Option<&SyncedRegistry> {
        self.synced.iter().find(|s| s.id == registry)
    }
}

/// Flattens one tag: entries become ids, `#tag` references expand (cycles are an error).
fn resolve(
    tags: &serde_json::Map<String, Value>,
    name: &str,
    ids: &HashMap<String, i32>,
    out: &mut Vec<i32>,
    stack: &mut Vec<String>,
) -> Result<(), DataError> {
    if stack.iter().any(|s| s == name) {
        return Err(DataError(format!("tag cycle through {name}")));
    }
    stack.push(name.to_owned());
    let values = tags
        .get(name)
        .and_then(|t| t["values"].as_array())
        .cloned()
        .unwrap_or_default();
    for v in values {
        let Some(s) = v.as_str() else { continue };
        if let Some(r) = s.strip_prefix('#') {
            resolve(tags, r, ids, out, stack)?;
        } else if let Some(&id) = ids.get(s)
            && !out.contains(&id)
        {
            out.push(id);
        }
        // Unknown entries are optional references in vanilla data; skip like the loader does.
    }
    stack.pop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn block_table() {
        use crate::blocks::{BlockState, BlockTable};
        let t = BlockTable::load(&data_dir()).unwrap();
        assert_eq!(t.state("minecraft:stone", &[]), Some(BlockState(1)));
        let slab = t.state(
            "minecraft:oak_slab",
            &[
                ("type".into(), "top".into()),
                ("waterlogged".into(), "true".into()),
            ],
        );
        assert_eq!(slab, Some(BlockState(16002)));
        // Missing properties take default values (waterlogged=false).
        assert_eq!(
            t.state("minecraft:oak_slab", &[("type".into(), "top".into())]),
            Some(BlockState(16003))
        );
        let info = t.info(BlockState(16002));
        assert!(info.use_shape_for_light_occlusion && info.fluid.is_some());
        assert_eq!(t.info(BlockState(1)).light_block, 15);
        // Remap to 1.20.4: stone keeps id 1; blocks added later have no id there.
        let r = t.remap_to(&data_dir(), 765).unwrap();
        assert_eq!(r[1], Some(1));
        let pale = t.state("minecraft:pale_oak_planks", &[]).unwrap();
        assert_eq!(r[pale.0 as usize], None);
    }

    /// Blocks newer than the extracted 1.21.11 values take them from a sibling.
    #[test]
    fn derived_blocks() {
        let t = crate::blocks::BlockTable::load(&data_dir()).unwrap();
        let get = |n: &str| {
            let s = t.state(n, &[]).unwrap();
            (t.info(s), t.block_of(s))
        };
        let (slab, block) = get("minecraft:red_wool_slab");
        assert_eq!((block.destroy_time, slab.ignited_by_lava), (0.8, true));
        assert_eq!(
            t.shapes[slab.collision as usize],
            [[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]]
        );
        let (sulfur, block) = get("minecraft:sulfur");
        assert!(sulfur.requires_correct_tool && sulfur.collision_full_block);
        assert_eq!((block.destroy_time, block.explosion_resistance), (1.5, 6.0));
        assert_eq!(
            t.sound_types[sulfur.sound as usize].place,
            "minecraft:block.sulfur.place"
        );
        assert_eq!(get("minecraft:brittle_ice").1.friction, 0.98);
        assert_eq!(get("minecraft:packed_ice_bricks").1.friction, 0.6);
        assert_eq!(get("minecraft:ice_crystal").0.light_emission, 4);
        assert!(!get("minecraft:ice_crystal").0.blocks_motion);
    }

    /// Block tags the engine asks for by name (renamed in 26.x).
    #[test]
    fn placement_tags_exist() {
        let d = VersionData::load(&data_dir(), REFERENCE_PROTOCOL).unwrap();
        let blocks = &d.tags.iter().find(|(r, _)| r == "minecraft:block").unwrap().1;
        for tag in [
            "minecraft:substrate_overworld",
            "minecraft:supports_small_dripleaf",
            "minecraft:supports_dry_vegetation",
            "minecraft:overrides_mushroom_light_requirement",
            "minecraft:wall_post_override",
        ] {
            let ids = &blocks.iter().find(|(t, _)| t == tag).expect(tag).1;
            assert!(!ids.is_empty(), "{tag}");
        }
    }

    #[test]
    fn loads_latest() {
        let d = VersionData::load(&data_dir(), REFERENCE_PROTOCOL).unwrap();
        assert_eq!(d.minecraft_version, "26.4.1");
        assert_eq!(d.static_id("minecraft:block", "minecraft:air"), Some(0));
        assert_eq!(d.default_state("minecraft:stone"), Some(1));
        let dims = d.synced("minecraft:dimension_type").unwrap();
        assert!(dims.index_of("minecraft:overworld").is_some());
        // Tags resolve nested references: #minecraft:logs includes acacia logs via #acacia_logs.
        let blocks = &d.tags.iter().find(|(r, _)| r == "minecraft:block").unwrap().1;
        let logs = &blocks.iter().find(|(t, _)| t == "minecraft:logs").unwrap().1;
        let acacia = d.static_id("minecraft:block", "minecraft:acacia_log").unwrap();
        assert!(logs.contains(&acacia));
        // Non-synchronized data registries are not sent.
        assert!(!d.tags.iter().any(|(r, _)| r == "minecraft:worldgen/structure"));
    }
}
