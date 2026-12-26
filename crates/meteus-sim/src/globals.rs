//! Process-wide data shared by all instances (read-only after start, plus id counters).

use mc_data::VersionData;
use mc_data::items::ItemTable;
use mc_proto::ProtocolVersion;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

/// Registry ids an instance needs for one protocol.
#[derive(Clone, Debug)]
pub struct VersionIds {
    pub overworld_type: i32,
    pub plains: i32,
    pub player_entity: i32,
    pub item_entity: i32,
    pub blocks: HashMap<&'static str, i32>,
    pub arg_types: crate::commands::ArgTypeIds,
    pub items: crate::item::ItemProtocol,
    /// `minecraft:damage_type` name -> id in this protocol.
    pub damage_types: HashMap<String, i32>,
    /// `minecraft:sound_event` name -> id.
    pub sounds: HashMap<String, i32>,
    /// Server attribute -> (id, name) in this protocol (1.20.3/4 send names).
    pub attributes: Vec<Option<(i32, String)>>,
    /// Server effect index -> `minecraft:mob_effect` id (-1 = missing).
    pub effects: Vec<i32>,
    /// `minecraft:entity_type` name -> id.
    pub entity_types: HashMap<String, i32>,
    /// `minecraft:particle_type` name -> id.
    pub particles: HashMap<String, i32>,
    /// Options of the item particle that stands in for `item_snowball`, gone in 26.4.
    pub snowball_particle: Vec<u8>,
    /// `minecraft:block` name -> id (block events).
    pub block_ids: HashMap<String, i32>,
    /// `minecraft:menu` name -> id.
    pub menus: HashMap<String, i32>,
}

/// First id handed out by [`Globals::allocate_entity_ids`]. Lower ones belong to the
/// packet-only entities the lobbies number themselves (holograms from 100000, NPCs from
/// 200000, leaderboards from 210000); counting from 1 reached those after some hours of
/// drops and arrows, and clients then replaced one entity by the other.
pub const FIRST_DYNAMIC_ENTITY: i32 = 1_000_000;

pub struct Globals {
    pub ids: HashMap<ProtocolVersion, VersionIds>,
    pub items: ItemTable,
    pub combat: vanilla_combat::CombatData,
    pub attrs: crate::living::Attrs,
    pub effects: crate::effects::EffectTable,
    pub daylight: crate::daylight::Daylight,
    pub uses: crate::consume::UseTable,
    pub loot: vanilla_loot::LootTables,
    pub recipes: std::sync::Arc<crate::recipes::Recipes>,
    pub enchanting: crate::enchanting::Enchanting,
    /// Block id -> (ignite odds, burn odds) of `FireBlock`.
    pub flammable: HashMap<String, (i32, i32)>,
    next_entity: AtomicI32,
}

/// Blocks the P1 worlds use.
const BLOCKS: [&str; 3] = [
    "minecraft:stone",
    "minecraft:grass_block",
    "minecraft:quartz_block",
];

impl Globals {
    /// Returns a cached process-wide `Arc<Globals>` for `data_dir`, loading it on first use.
    pub fn shared(data_dir: &Path) -> Result<Arc<Self>, String> {
        static CACHE: OnceLock<parking_lot::Mutex<HashMap<PathBuf, Arc<Globals>>>> = OnceLock::new();
        let key = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        let cache = CACHE.get_or_init(|| parking_lot::Mutex::new(HashMap::new()));
        let mut guard = cache.lock();
        if let Some(existing) = guard.get(&key) {
            return Ok(Arc::clone(existing));
        }
        let loaded = Arc::new(Self::load(data_dir)?);
        guard.insert(key, Arc::clone(&loaded));
        Ok(loaded)
    }

    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let items = ItemTable::load(data_dir).map_err(|e| e.to_string())?;
        let combat = vanilla_combat::CombatData::load(data_dir, &items).map_err(|e| e.to_string())?;
        let attrs = crate::living::Attrs::new(&combat);
        let effects = crate::effects::EffectTable::load(data_dir, &combat)?;
        let daylight = crate::daylight::Daylight::load(data_dir)?;
        let uses = crate::consume::UseTable::load(data_dir, &items, &effects)?;
        let loot = vanilla_loot::LootTables::load(data_dir).map_err(|e| e.to_string())?;
        let recipes = std::sync::Arc::new(crate::recipes::Recipes::load(data_dir, &items)?);
        let enchanting = crate::enchanting::Enchanting::load(data_dir, &items)?;
        let flammable = crate::instance::load_flammable(data_dir)?;
        let latest = VersionData::load(data_dir, mc_data::REFERENCE_PROTOCOL).map_err(|e| e.to_string())?;
        let mut ids = HashMap::new();
        for v in ProtocolVersion::ALL {
            let d = if v == ProtocolVersion::LATEST {
                latest.clone()
            } else {
                VersionData::load(data_dir, v.number()).map_err(|e| e.to_string())?
            };
            let via = if v == ProtocolVersion::LATEST {
                None
            } else {
                Some(mc_data::via::ViaBackwards::load(data_dir, v.number()).map_err(|e| e.to_string())?)
            };
            let fill_missing = |base: &HashMap<String, i32>,
                                reg_name: &str,
                                fb: Option<&Vec<i32>>|
             -> HashMap<String, i32> {
                let mut out = base.clone();
                if let (Some(fb), Some(latest_reg)) = (fb, latest.static_ids.get(reg_name)) {
                    for (name, &lid) in latest_reg {
                        if !out.contains_key(name)
                            && let Some(&mapped) = fb.get(lid as usize)
                            && mapped >= 0
                        {
                            out.insert(name.clone(), mapped);
                        }
                    }
                }
                out
            };
            let get =
                |r: Option<i32>, what: &str| r.ok_or_else(|| format!("{what} missing for {}", v.number()));
            let mut blocks = HashMap::new();
            for b in BLOCKS {
                blocks.insert(b, get(d.default_state(b), b)?);
            }
            let sounds = fill_missing(
                d.static_ids
                    .get("minecraft:sound_event")
                    .unwrap_or(&HashMap::new()),
                "minecraft:sound_event",
                via.as_ref().map(|x| &x.sounds),
            );
            let entity_types = fill_missing(
                d.static_ids
                    .get("minecraft:entity_type")
                    .unwrap_or(&HashMap::new()),
                "minecraft:entity_type",
                via.as_ref().map(|x| &x.entities),
            );
            let mut particles = fill_missing(
                d.static_ids
                    .get("minecraft:particle_type")
                    .unwrap_or(&HashMap::new()),
                "minecraft:particle_type",
                via.as_ref().map(|x| &x.particles),
            );
            let mut snowball_particle = Vec::new();
            if v >= ProtocolVersion::V778 {
                let snowball = mc_proto::packets::inventory::WireStack {
                    id: get(d.static_id("minecraft:item", "minecraft:snowball"), "snowball")?,
                    count: 1,
                    data: Vec::new(),
                };
                mc_proto::packets::inventory::put_template(&mut snowball_particle, &snowball, v);
                let item = get(
                    d.static_id("minecraft:particle_type", "minecraft:item"),
                    "item particle",
                )?;
                particles.insert("minecraft:item_snowball".to_owned(), item);
            }
            ids.insert(
                v,
                VersionIds {
                    overworld_type: get(
                        d.synced("minecraft:dimension_type")
                            .and_then(|r| r.index_of("minecraft:overworld")),
                        "overworld",
                    )?,
                    plains: get(
                        d.synced("minecraft:worldgen/biome")
                            .and_then(|r| r.index_of("minecraft:plains")),
                        "plains",
                    )?,
                    player_entity: get(d.static_id("minecraft:entity_type", "minecraft:player"), "player")?,
                    item_entity: get(d.static_id("minecraft:entity_type", "minecraft:item"), "item")?,
                    blocks,
                    items: crate::item::ItemProtocol::new_with_via(&items, &d, v, data_dir)?,
                    damage_types: d
                        .synced("minecraft:damage_type")
                        .map(|r| {
                            r.entries
                                .iter()
                                .enumerate()
                                .map(|(i, (n, _))| (n.clone(), i as i32))
                                .collect()
                        })
                        .unwrap_or_default(),
                    sounds,
                    entity_types,
                    particles,
                    snowball_particle,
                    block_ids: d.static_ids.get("minecraft:block").cloned().unwrap_or_default(),
                    menus: d.static_ids.get("minecraft:menu").cloned().unwrap_or_default(),
                    effects: effects
                        .defs
                        .iter()
                        .map(|e| d.static_id("minecraft:mob_effect", &e.name).unwrap_or(-1))
                        .collect(),
                    attributes: combat
                        .attrs
                        .defs
                        .iter()
                        .map(|a| {
                            let short = a.name.trim_start_matches("minecraft:");
                            [
                                a.name.clone(),
                                format!("minecraft:generic.{short}"),
                                format!("minecraft:player.{short}"),
                            ]
                            .into_iter()
                            .find_map(|n| d.static_id("minecraft:attribute", &n).map(|id| (id, n)))
                        })
                        .collect(),
                    arg_types: crate::commands::ArgTypeIds::load(&d)?,
                },
            );
        }
        // Players keep their id for the whole session.
        Ok(Self {
            ids,
            items,
            combat,
            attrs,
            effects,
            daylight,
            uses,
            loot,
            recipes,
            enchanting,
            flammable,
            next_entity: AtomicI32::new(FIRST_DYNAMIC_ENTITY),
        })
    }

    /// Allocates `n` consecutive entity ids (the ender dragon needs 9).
    pub fn allocate_entity_ids(&self, n: i32) -> i32 {
        self.next_entity.fetch_add(n, Ordering::Relaxed)
    }
}
